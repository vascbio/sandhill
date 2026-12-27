//! One window's state and what it does: its connection to sandhilld, the
//! open project and its file tree, the open notebook and its cells' runs.
//! Ported from `app/src/workbench.rs`, `app/src/workbench/tabs.rs` and
//! `app/src/workbench/runs.rs`, keeping their calls and their order.
//!
//! Everything here runs on nsh's engine thread; daemon calls are awaited
//! there as tokio join handles, and the event stream as a tokio channel.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_daemon::line_ends::{kept, shown};
use sandhill_proto::{
    BLOB_KEY, Blob, Call, CellRef, ChunkPart, DirEntry, EntryKind, FileOutputs, KernelspecInfo,
    ProjectInfo, RunStarted, SessionInfo, Subscribed,
};
use serde_json::Value;

use crate::daemon::{Arrived, Daemon};
use crate::notebook::{self, Notebook};
use crate::quarto_page::kept::Kept;
use crate::quarto_page::stored::{Stored, Written};

/// Names the file tree never shows (`app/src/panes/tree.rs`).
pub const HIDDEN: [&str; 4] = [".git", ".DS_Store", ".ipynb_checkpoints", ".Rproj.user"];

#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    Connecting,
    Ready,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Folder {
    Loading,
    Ready(Vec<DirEntry>),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Session {
    None,
    Starting,
    Ready(String),
    Failed(String),
}

mod kept;
mod page_results;
mod restored;

/// A kernel of the project that runs.
struct ProjectKernel {
    id: String,
    /// The Guide or the explored table started it for itself.
    own: bool,
    /// You or an agent ran something in it.
    used: bool,
}

impl ProjectKernel {
    /// Closing the project ends the Guide's own, unless it was used
    /// (Juanjose, 2026-12-23, Q1802 B).
    fn stays(&self) -> bool {
        !self.own || self.used
    }
}

/// A picture or PDF open as a preview.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaDoc {
    /// Its path in the project.
    pub rel: String,
    pub pdf: bool,
    pub state: MediaState,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MediaState {
    Loading,
    /// The cached copy's path.
    Ready(String),
    Failed(String),
}

/// A preview's toolbar (`app/src/editor/media.rs`): the zoom asked for
/// (`None` fits), the page, the hand tool, and what the view reports.
#[derive(Clone, Copy)]
pub struct Preview {
    pub zoom: Signal<Option<f64>>,
    pub page: Signal<usize>,
    pub hand: Signal<bool>,
    pub shown: Signal<crate::media::native::State>,
}

impl Default for Preview {
    fn default() -> Self {
        Preview {
            zoom: signal(None),
            page: signal(0),
            hand: signal(false),
            shown: signal(crate::media::native::State::default()),
        }
    }
}

impl Preview {
    fn reset(&self) {
        batch(|| {
            self.zoom.set(None);
            self.page.set(0);
            self.hand.set(false);
            self.shown.set(crate::media::native::State::default());
        });
    }
}

/// The answers to "Save changes to …?".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveAnswer {
    Save,
    Discard,
    Cancel,
}

/// How a save ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    Written,
    /// Not written: refused, failed, or not started.
    Failed,
    /// Not written, and the person was asked: the linked file's card
    /// (`crate::linked_save`) was cancelled, or Save Original was refused
    /// (the original or the link changed; a notice says so). The edit
    /// stays unsaved, and what waited on the save stops.
    Kept,
}

/// The open document as one save writes it.
struct Edit {
    path: String,
    text: String,
    /// The cells' text it was rendered from.
    sources: Vec<String>,
    mtime_ms: i64,
    nb: Notebook,
    /// A Quarto page's chunks in that text.
    page: Option<Written>,
    /// What the agent changed in it, for a Quarto document.
    ai: Option<Kept>,
}

/// What a cell's latest run shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RunView {
    pub outputs: Vec<Value>,
    pub finished: bool,
    pub status: Option<String>,
    pub execution_count: Option<u64>,
    pub started_ms: Option<i64>,
    pub finished_ms: Option<i64>,
    /// The code that made these outputs, when known ("edited since run").
    pub code: Option<String>,
    /// The lines of a Quarto chunk that ran, when not all of it.
    pub part: Option<ChunkPart>,
    /// The session it ran in (the missing-packages check asks it).
    pub session: String,
    /// The daemon's name for the run; empty until it answers.
    pub run: String,
}

impl RunView {
    /// The whole code of its cell when it ran, when known.
    pub fn cell_code(&self) -> Option<&String> {
        self.part
            .as_ref()
            .map(|part| &part.code)
            .or(self.code.as_ref())
    }
}

/// A cell sent to run while its kernel was starting.
#[derive(Clone, Debug, PartialEq)]
pub struct Queued {
    pub cell: String,
    /// The statement of a Quarto chunk that ⌘↵ sent, as it was then: a
    /// second one can wait behind it.
    lines: Option<ChunkLines>,
    /// Another cell of the same press goes before it.
    behind: bool,
    /// Its kernel had stopped before it, and was started again for it.
    again: bool,
}

impl Queued {
    fn new(cell: String) -> Self {
        Queued {
            cell,
            lines: None,
            behind: false,
            again: false,
        }
    }
}

/// Some lines of a Quarto chunk, to run under it.
#[derive(Clone, Debug, PartialEq)]
pub struct ChunkLines {
    pub code: String,
    /// The first and last of them in the chunk's code, and that code.
    pub part: ChunkPart,
    /// The document then, with the chunk's id in it.
    pub document: String,
    pub id: String,
}

/// A run sent that the daemon has not answered yet.
struct Sent {
    /// The document's path.
    file: String,
    /// The cell's id then, and now.
    cell: String,
    now: String,
}

/// What a run sends of a cell's document.
struct Sending {
    code: String,
    part: Option<ChunkPart>,
    /// The Quarto document the result is kept with.
    document: Option<String>,
}

impl Sending {
    /// `lines`, or the whole code of `cell`, in the document as it is now.
    fn new(
        nb: &Notebook,
        sources: &HashMap<String, String>,
        cell: &str,
        lines: Option<ChunkLines>,
    ) -> Sending {
        let now = quarto_run_text(nb, sources);
        let Some(lines) = lines else {
            return Sending {
                code: (sources.get(cell)).map_or_else(String::new, |code| shown(code).into_owned()),
                part: None,
                document: now,
            };
        };
        let same = |text: &String| {
            let chunks = crate::quarto_page::chunks::read(text);
            let chunk = chunks.iter().find(|chunk| chunk.cell_id == cell);
            chunk.is_some_and(|chunk| crate::quarto_page::chunks::code_of(chunk) == lines.part.code)
        };
        let document = match lines.id == cell {
            true => Some(lines.document),
            // Its chunk moved while the kernel started.
            false => now.filter(same),
        };
        Sending {
            code: lines.code,
            part: Some(lines.part),
            document,
        }
    }

    fn view(&self, session: &str) -> RunView {
        RunView {
            code: Some(self.code.clone()),
            part: self.part.clone(),
            session: session.to_string(),
            ..RunView::default()
        }
    }
}

/// An image fetched for the screen: a `data:` URL, or why it failed.
#[derive(Clone, Debug, PartialEq)]
pub enum Picture {
    Loading,
    /// A `data:` URL (or a page's HTML), and an image's intrinsic size.
    Ready(String, Option<Size<Points>>),
    Failed(String),
}

/// Events of one run, by sequence number, until its outputs are built.
#[derive(Default)]
struct RunEvents {
    events: BTreeMap<i64, (String, Value)>,
    /// Outputs came that `view` hasn't yet, and whether pictures did
    /// ([`build_outputs`]).
    unbuilt: Option<bool>,
    cell: Option<String>,
    view: RunView,
}

/// The time from an event reaching a tokio thread to the screen's signal
/// being set, for the phase 1 stop point.
#[derive(Default)]
pub struct Latency {
    pub samples_us: Vec<u64>,
}

impl Latency {
    pub fn summary(&self) -> Option<String> {
        if self.samples_us.is_empty() {
            return None;
        }
        let mut s = self.samples_us.clone();
        s.sort_unstable();
        let at = |q: f64| s[((s.len() - 1) as f64 * q).round() as usize] as f64 / 1000.0;
        Some(format!(
            "{} events: median {:.2} ms, 95% {:.2} ms, worst {:.2} ms",
            s.len(),
            at(0.5),
            at(0.95),
            at(1.0)
        ))
    }
}

/// One window's workbench. Cheap to copy around: signals are handles and the
/// rest is shared.
#[derive(Clone)]
pub struct Workbench {
    pub host: String,
    pub bottom: crate::panes::bottom::Bottom,
    pub agents: crate::agents::Agents,
    pub side: crate::panes::side::Side,
    /// The plot window, over the window while a plot is open in it.
    pub plot_window: crate::plot_window::PlotWindow,
    /// The code editor or chat box that has the keyboard, for the Edit
    /// menu's Cut, Copy and Select All (`editor/edit_menu.rs`).
    pub code_editors: crate::editor::edit_menu::CodeEditors,
    /// The Files pane's actions, the Viewer, Git and Packages
    /// (`panes/files.rs`, `viewer.rs`, `git.rs`, `packages.rs`).
    pub files: crate::panes::files::Files,
    pub viewer: crate::panes::viewer::Viewer,
    pub git: crate::panes::git::Git,
    /// The Signal tab of a Bulk ATAC-seq analysis (`panes/signal`).
    pub signal: crate::panes::signal::SignalTab,
    /// The full pipeline's metro map in its own tab (`panes/pipeline_map`).
    pub pipeline_map: crate::panes::pipeline_map::MapTab,
    pub packages: crate::panes::packages::Packages,
    /// The missing-packages bar, installs under errors and the lock's note
    /// (`missing_packages.rs`, `locked.rs`).
    pub missing: crate::missing_packages::Missing,
    /// The CSV question and the import card (`panes/import`).
    pub imports: crate::panes::import::Imports,
    pub(crate) project_chooser: Signal<Option<crate::welcome::folder_dialog::FolderDialog>>,
    /// The device's running kernels (the device menu's Kernels) and the
    /// document's kernel list (`panes/kernels`).
    pub kernels_pane: crate::panes::kernels::Kernels,
    /// The device menu's daemon details, usage and log (`device_menu.rs`).
    pub device: crate::device_menu::Device,
    /// The project's settings as last read or saved: the kernels it runs R
    /// and Python in, and where documents run.
    pub setup: Signal<Option<sandhill_proto::ProjectSetup>>,
    /// The open document's kernel when a running one was taken back for it
    /// (a live session wins over every other choice).
    pub live_kernel: Signal<Option<String>>,
    pub link: Signal<Link>,
    /// The system the device's daemon reports ("macos", "linux"), for the
    /// device capsule's logo (Juanjose, 2026-11-23); empty until it answers.
    pub system: Signal<String>,
    pub project: Signal<Option<ProjectInfo>>,
    pub kernels: Signal<Vec<KernelspecInfo>>,
    pub folders: Signal<HashMap<String, Folder>>,
    pub open_folders: Signal<HashSet<String>>,
    /// The shown document's path relative to the project (the tree's key).
    pub open_file: Signal<Option<String>>,
    /// The project's open documents, in their title bar order (today's
    /// `tabs`); the shown one is `open_file`, the others are parked.
    pub tabs: Signal<Vec<String>>,
    /// The parked tabs with unsaved changes (their tabs' dots).
    pub parked_dirty: Signal<HashSet<String>>,
    /// The open document has changes not yet saved.
    pub dirty: Signal<bool>,
    /// A document to open once the save question about the open one is
    /// answered.
    pub asking_save: Signal<Option<String>>,
    /// A save is under way.
    pub saving: Signal<bool>,
    /// What the line over the open document says about the file
    /// on disk, for the document shown when it was said (its
    /// `document_load`): `crate::on_disk`.
    pub on_disk: Signal<Option<(u64, crate::on_disk::OnDisk)>>,
    /// The question before an edit to a linked data file is saved to its
    /// original (`crate::linked_save`).
    pub linked: crate::linked_save::LinkedSave,
    /// The picture or PDF open as a preview, instead of a notebook.
    pub media: Signal<Option<MediaDoc>>,
    /// The preview's toolbar: what was asked, and what the view reports.
    pub preview: Preview,
    /// Pictures in rendered Markdown, fetched through the daemon.
    pub md_images: crate::md_images::MdImages,
    /// The open `.h5ad` file's summary.
    pub h5ad: Signal<Option<crate::h5ad::H5adDoc>>,
    /// The image tabs: microscope files and analysis fields
    /// (`crate::images`).
    pub images: crate::images::Images,
    /// Markdown shows rendered rather than as source.
    pub markdown_rendered: Signal<bool>,
    /// Another project shows in front of this one in its window.
    pub behind: Signal<bool>,
    /// Bumped when the Wrap button changes a file type's choice, so open
    /// editors read it again.
    pub wrap_changes: Signal<u64>,
    pub notebook: Signal<Option<Notebook>>,
    pub doc_error: Signal<Option<String>>,
    pub session: Signal<Session>,
    /// The latest run of each cell, by cell id.
    pub cell_runs: Signal<HashMap<String, RunView>>,
    pub stored: Signal<Stored>,
    /// Cells sent to run whose run hasn't started yet.
    pub waiting: Signal<Vec<Queued>>,
    pub pictures: Signal<HashMap<String, Picture>>,
    pub pages: Signal<HashMap<String, Picture>>,
    /// A trust question for the open folder.
    pub asking_trust: Signal<bool>,
    /// Trusting the folder is under way, or failed.
    pub trust_saving: Signal<bool>,
    pub trust_error: Signal<Option<String>>,
    /// Where the panes sit (`layout.rs`).
    pub layout: crate::layout::Layout,
    /// The title bar's menu is open.
    pub main_menu: Signal<bool>,
    /// The title bar's tabs of this project: folded or not (`title_tabs`).
    pub title_tabs: crate::title_tabs::TitleTabs,
    /// Problems, notices and compress or extract progress (`notices.rs`).
    pub notice: crate::notices::Notices,
    /// The cell whose editor last took the keyboard focus.
    pub focused_cell: Signal<Option<String>>,
    /// The cell last clicked (its code or its output): both its frames
    /// are drawn stronger (Juanjose, 2026-11-16).
    pub selected_cell: Signal<Option<String>>,
    /// Counts the times a cell's editor took the focus.
    pub focuses: Signal<u64>,
    /// Find and replace in the open document.
    pub find: crate::editor::find::Find,
    /// A Quarto document shown as one page: its chunks and their blocks
    /// (`crate::quarto_page`).
    pub page: crate::quarto_page::Page,
    /// Completion and the language servers.
    pub language: crate::editor::language::Language,
    /// The outline of the open document.
    pub outline: crate::editor::outline::Outline,
    /// A file's history, shown in the editor pane while open.
    pub history: crate::editor::history::History,
    /// The cells' scroll view.
    pub cells_scroll: ElementRef,
    /// How far it, or a rendered Markdown page, is scrolled.
    pub page_scroll: crate::editor::page_scroll::PageScroll,
    /// Each code cell's view, by cell id, for following the AI's edits.
    pub cell_refs: Rc<RefCell<HashMap<String, ElementRef>>>,
    /// The cell an agent just added or changed, lit up for a moment.
    pub lit_cell: Signal<Option<String>>,
    /// The window it is in.
    pub window: Rc<RefCell<Option<nsh_core::element::desktop::WindowRef>>>,
    /// The project's Explore a Table session or guided analysis, when it
    /// has a Guide (`crate::quick`). Every write notifies: the session is
    /// large and changes as a whole.
    pub quick: Signal<Option<crate::quick::Quick>>,
    /// The Guide tab, the guided layout and the guided analyses' state
    /// (`guide`).
    pub guide: crate::guide::Guide,
    inner: Rc<Inner>,
}

struct Inner {
    /// The window's owner: work started from a button lives as long as the
    /// window, not as long as the button (nsh ends a task with its owner,
    /// and a button redrawn as its label changes is a new owner).
    owner: Owner,
    daemon: RefCell<Option<Rc<Daemon>>>,
    /// The open project's tabs were put back as its state saved them
    /// (question 446): only then are changes to them saved, so the
    /// emptying as a project opens or the window is emptied is never saved.
    tabs_restored: std::cell::Cell<bool>,
    /// The tabs as last saved in the project's state (`state["editor"]`):
    /// kept here rather than in `project`, whose watchers would otherwise
    /// run again at every tab change, and put into every save of the
    /// state ([`Workbench::state_to_save`]).
    editor: RefCell<Value>,
    /// A folder chosen before the daemon was reached.
    pending_folder: RefCell<Option<String>>,
    /// Each cell's current text, as its editor last reported it.
    sources: RefCell<HashMap<String, String>>,
    /// The cells' text as last read or saved, in order.
    saved: RefCell<Vec<String>>,
    /// The open preview's cached copy, kept while it shows.
    media_file: RefCell<Option<crate::media::cache::MediaFile>>,
    /// The file's modification time as last read or saved: a save fails if
    /// it changed on disk since.
    mtime_ms: std::cell::Cell<i64>,
    runs: RefCell<HashMap<String, RunEvents>>,
    /// The runs sent that the daemon has not answered yet.
    sent: RefCell<HashMap<u64, Sent>>,
    next_sent: std::cell::Cell<u64>,
    latency: RefCell<Latency>,
    /// The next of a script's run slots (`console-N`), as today's app
    /// journals a script's runs.
    next_slot: std::cell::Cell<usize>,
    /// Counts the connections made: an older one's work stops touching
    /// the window once a newer one (Reconnect) or none (Disconnect) took
    /// its place.
    generation: std::cell::Cell<u64>,
    /// Changes when the editor is cleared, even if the same file opens again.
    document_load: std::cell::Cell<u64>,
    /// The open documents not shown now, by path relative to the project:
    /// what each holds (its text with unsaved edits, its kernel, its
    /// outputs) until its tab is picked again.
    parked: RefCell<HashMap<String, Parked>>,
    /// A notebook's restored versions, for ⌘Z and ⇧⌘Z (today's
    /// `NotebookHistoryEdits`): what each restore replaced.
    restore_undo: RefCell<Vec<Shape>>,
    restore_redo: RefCell<Vec<Shape>>,
    /// The editors of the open Quarto document's other shape (one page, or
    /// cells), when it was shown so before.
    other_shape: RefCell<Option<kept::OtherShape>>,
    /// The last event seen of each kernel, to follow it from there again.
    seen: RefCell<HashMap<String, i64>>,
    /// Whether anything in the window has the keyboard.
    keyboard: std::cell::Cell<Option<Signal<bool>>>,
    /// What the close card's ticks stop, once the file has closed.
    on_closed: RefCell<Option<Box<dyn FnOnce()>>>,
}

/// A notebook as it was around a restore: its cells (with their text), its
/// outputs and whether it was unsaved, and the cells' text that must be
/// showing for it to be swapped back (nothing typed since).
pub struct Shape {
    notebook: Notebook,
    /// Those its cells get back with it.
    results: restored::Results,
    dirty: bool,
    expected: Vec<String>,
    /// What its editors held beside their text, by their order.
    editors: HashMap<usize, nsh_base::editor::EditorKept>,
}

/// A document open in a tab while another shows. Its kernel keeps
/// running; its outputs are read again from the daemon when it shows. Each
/// is moved out of the window and back, so it is held once however often
/// tabs change, and goes with its tab.
struct Parked {
    /// `None` for a preview or a summary: it is opened again.
    notebook: Option<Notebook>,
    sources: HashMap<String, String>,
    saved: Vec<String>,
    mtime_ms: i64,
    dirty: bool,
    session: Session,
    live_kernel: Option<String>,
    cell_runs: HashMap<String, RunView>,
    stored: Stored,
    runs: HashMap<String, RunEvents>,
    markdown_rendered: bool,
    /// Cells sent to run while its kernel was starting.
    waiting: Vec<Queued>,
    /// What its editors held beside their text (undo, selections, folds,
    /// scroll), by their order; how far the page around them was scrolled;
    /// a Quarto page's chunks (Juanjose, 2026-12-23).
    editors: HashMap<usize, nsh_base::editor::EditorKept>,
    page_scroll: f32,
    place: Option<crate::quarto_page::Place>,
    selected_cell: Option<String>,
    /// What ⌘Z and ⇧⌘Z take back of the versions restored in a notebook.
    restore_undo: Vec<Shape>,
    restore_redo: Vec<Shape>,
    other_shape: Option<kept::OtherShape>,
}

impl Parked {
    /// Each cell's text as its tab holds it, in the notebook's order (the
    /// shown document's [`Workbench::current_sources`]).
    fn current_sources(&self) -> Vec<String> {
        self.notebook
            .as_ref()
            .map(|nb| {
                nb.cells
                    .iter()
                    .map(|c| {
                        self.sources
                            .get(&c.id)
                            .cloned()
                            .unwrap_or_else(|| c.source.clone())
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl Workbench {
    pub fn new(host: String) -> Self {
        let layout = crate::layout::Layout::new();
        Workbench {
            host,
            bottom: crate::panes::bottom::Bottom::new(layout.console_tab),
            agents: crate::agents::Agents::default(),
            side: crate::panes::side::Side::default(),
            plot_window: Default::default(),
            code_editors: Default::default(),
            files: crate::panes::files::Files::new(),
            viewer: crate::panes::viewer::Viewer::new(),
            git: crate::panes::git::Git::new(),
            signal: crate::panes::signal::SignalTab::new(),
            pipeline_map: crate::panes::pipeline_map::MapTab::new(),
            packages: crate::panes::packages::Packages::new(),
            missing: crate::missing_packages::Missing::new(),
            imports: crate::panes::import::Imports::new(),
            project_chooser: signal(None),
            kernels_pane: crate::panes::kernels::Kernels::new(),
            device: crate::device_menu::Device::new(),
            setup: signal(None),
            live_kernel: signal(None),
            link: signal(Link::Connecting),
            system: signal(String::new()),
            project: signal(None),
            kernels: signal(Vec::new()),
            folders: signal(HashMap::new()),
            open_folders: signal(HashSet::new()),
            open_file: signal(None),
            tabs: signal(Vec::new()),
            parked_dirty: signal(HashSet::new()),
            dirty: signal(false),
            asking_save: signal(None),
            saving: signal(false),
            on_disk: signal(None),
            linked: crate::linked_save::LinkedSave::new(),
            media: signal(None),
            preview: Preview::default(),
            md_images: Default::default(),
            h5ad: signal(None),
            images: crate::images::Images::new(),
            markdown_rendered: signal(false),
            behind: signal(false),
            wrap_changes: signal(0),
            notebook: signal(None),
            doc_error: signal(None),
            session: signal(Session::None),
            cell_runs: signal(HashMap::new()),
            stored: signal(Stored::default()),
            waiting: signal(Vec::new()),
            pictures: signal(HashMap::new()),
            pages: signal(HashMap::new()),
            asking_trust: signal(false),
            trust_saving: signal(false),
            trust_error: signal(None),
            layout,
            main_menu: signal(false),
            title_tabs: crate::title_tabs::TitleTabs::new(),
            notice: crate::notices::Notices::new(),
            focused_cell: signal(None),
            selected_cell: signal(None),
            focuses: signal(0),
            find: crate::editor::find::Find::new(),
            page: crate::quarto_page::Page::new(),
            language: crate::editor::language::Language::default(),
            outline: crate::editor::outline::Outline::default(),
            history: crate::editor::history::History::default(),
            cells_scroll: element_ref(),
            page_scroll: crate::editor::page_scroll::PageScroll::default(),
            cell_refs: Rc::default(),
            lit_cell: signal(None),
            window: Rc::default(),
            quick: signal_with(None, SignalEquals::Never),
            guide: crate::guide::Guide::new(),
            inner: Rc::new(Inner {
                owner: Owner::current(),
                daemon: RefCell::default(),
                tabs_restored: std::cell::Cell::new(false),
                editor: RefCell::new(Value::Null),
                pending_folder: RefCell::default(),
                sources: RefCell::default(),
                saved: RefCell::default(),
                media_file: RefCell::default(),
                mtime_ms: std::cell::Cell::new(0),
                runs: RefCell::default(),
                latency: RefCell::default(),
                next_slot: std::cell::Cell::new(0),
                sent: RefCell::default(),
                next_sent: std::cell::Cell::default(),
                generation: std::cell::Cell::new(0),
                document_load: std::cell::Cell::new(0),
                parked: RefCell::default(),
                restore_undo: RefCell::default(),
                restore_redo: RefCell::default(),
                other_shape: RefCell::default(),
                seen: RefCell::default(),
                keyboard: std::cell::Cell::default(),
                on_closed: RefCell::default(),
            }),
        }
    }

    /// Runs `future` for as long as the window lives.
    pub fn task(&self, future: impl std::future::Future<Output = ()> + 'static) {
        self.inner.owner.run(|| {
            spawn(future);
        });
    }

    /// `f` under the window's owner: signals made in it live as long as
    /// the window, not as long as the button that asked.
    pub fn in_window<R>(&self, f: impl FnOnce() -> R) -> R {
        self.inner.owner.run(f)
    }

    pub fn daemon(&self) -> Option<Rc<Daemon>> {
        self.inner.daemon.borrow().clone()
    }

    pub(crate) fn is_current_daemon(&self, daemon: &Rc<Daemon>) -> bool {
        self.daemon()
            .is_some_and(|current| Rc::ptr_eq(&current, daemon))
    }

    pub fn latency(&self) -> Option<String> {
        self.inner.latency.borrow().summary()
    }

    pub fn project_path(&self) -> Option<String> {
        self.project
            .with_untracked(|p| p.as_ref().map(|p| p.path.clone()))
    }

    /// Connects to the daemon, then opens `folder` if one is given.
    pub fn connect(&self, folder: Option<String>) {
        self.watch();
        self.link_up(folder, None);
    }

    /// What follows the project as it connects: the agents, the Guide and
    /// missing packages.
    fn watch(&self) {
        crate::agents::watch_focus(self);
        crate::agents::notes::watch(self);
        self.watch_guide();
        self.watch_signal();
        self.watch_pipeline_map();
        crate::missing_packages::watch(self);
        crate::agents::watch_start(self);
        // The tabs and the one shown, saved in the project's state as they
        // change, so the project comes back with them (question 446).
        let tabs = self.clone();
        effect(move || {
            let open = tabs.tabs.get();
            let shown = tabs.open_file.get();
            untracked(|| tabs.remember_tabs(open, shown));
        });
    }

    /// Saves the tabs and the one shown in the project's state
    /// (`state["editor"]`), once they were put back as it opened.
    fn remember_tabs(&self, open: Vec<String>, shown: Option<String>) {
        if !self.inner.tabs_restored.get() {
            return;
        }
        let editor = editor_state(&open, shown.as_deref());
        if *self.inner.editor.borrow() == editor {
            return;
        }
        let Some((path, state)) = self
            .project
            .with_untracked(|p| p.as_ref().map(|p| (p.path.clone(), p.state.clone())))
        else {
            return;
        };
        *self.inner.editor.borrow_mut() = editor;
        if let Some(daemon) = self.daemon() {
            let state = self.state_to_save(state);
            daemon.fire(Call::SaveProjectState { path, state });
        }
    }

    /// The project's state as it is saved: with the tabs as they are now
    /// (kept beside `project`, [`Self::remember_tabs`]).
    fn state_to_save(&self, mut state: Value) -> Value {
        let editor = self.inner.editor.borrow().clone();
        if !editor.is_null() {
            if !state.is_object() {
                state = serde_json::json!({});
            }
            state["editor"] = editor;
        }
        state
    }

    /// Puts back the tabs the project's state saved (question 446 of
    /// `docs/design/done/welcome-to-main-window-plan.md`), those still there, and
    /// shows the one shown then when it is of a kind that opens in the
    /// editor by itself. Tabs come back as names; each opens when picked,
    /// a table then asking how, as when it was first opened.
    fn restore_tabs(&self, saved: &Value) {
        let (tabs, shown) = saved_tabs(saved);
        let shown = shown.filter(|s| restorable(s));
        let (Some(daemon), Some(root)) = (self.daemon(), self.project_path()) else {
            self.inner.tabs_restored.set(true);
            return;
        };
        if tabs.is_empty() {
            self.inner.tabs_restored.set(true);
            return;
        }
        let wb = self.clone();
        let generation = self.inner.generation.get();
        self.task(async move {
            // Each folder holding a tab, read once: a file gone since is
            // left out rather than shown as an error.
            let mut folders: HashMap<String, HashSet<String>> = HashMap::new();
            let mut present = Vec::new();
            for rel in tabs {
                let (folder, name) = match rel.rsplit_once('/') {
                    Some((folder, name)) => (folder.to_string(), name.to_string()),
                    None => (String::new(), rel.clone()),
                };
                if !folders.contains_key(&folder) {
                    let path = if folder.is_empty() {
                        root.clone()
                    } else {
                        format!("{}/{folder}", root.trim_end_matches('/'))
                    };
                    let names = daemon
                        .call::<Vec<DirEntry>>(Call::ListDir {
                            path,
                            sizes: false,
                            marks: false,
                        })
                        .await
                        .map(|entries| {
                            entries
                                .into_iter()
                                .filter(|e| e.kind == EntryKind::File)
                                .map(|e| e.name)
                                .collect()
                        })
                        .unwrap_or_default();
                    folders.insert(folder.clone(), names);
                }
                if folders[&folder].contains(&name) {
                    present.push(rel);
                }
            }
            if wb.inner.generation.get() != generation
                || wb.project_path().as_deref() != Some(root.as_str())
            {
                return;
            }
            wb.inner.tabs_restored.set(true);
            // Before any opened while they were looked for.
            wb.tabs.update(|open| {
                let local = (wb.host == sandhill_link::LOCAL).then(|| std::path::Path::new(&root));
                let mut all = Vec::with_capacity(present.len() + open.len());
                for saved in &present {
                    // Keep the name of a tab already open under another
                    // spelling, since its editor state uses that key.
                    let tab = tab_for_path(open, saved, local).unwrap_or(saved);
                    if tab_for_path(&all, tab, local).is_none() {
                        all.push(tab.clone());
                    }
                }
                for t in open.drain(..) {
                    if tab_for_path(&all, &t, local).is_none() {
                        all.push(t);
                    }
                }
                *open = all;
            });
            if let Some(shown) = shown.filter(|s| present.contains(s))
                && wb.open_file.with_untracked(Option::is_none)
            {
                wb.open_file(shown);
            }
        });
    }

    /// The connection itself, made again by the device menu's Reconnect
    /// and Connect (`device_menu.rs`) after [`Self::drop_connection`].
    pub(crate) fn link_up(&self, folder: Option<String>, reopen: Option<String>) {
        let generation = self.inner.generation.get() + 1;
        self.inner.generation.set(generation);
        let wb = self.clone();
        let target = match sandhill_link::Target::parse(&self.host) {
            Ok(t) => t,
            Err(err) => {
                self.link.set(Link::Failed(format!("{err:#}")));
                return;
            }
        };
        self.task(async move {
            let current = move |wb: &Workbench| wb.inner.generation.get() == generation;
            wb.link.set(Link::Connecting);
            let connected = Daemon::connect_first(target).await;
            if !current(&wb) {
                if let Ok((daemon, _)) = connected {
                    daemon.close();
                }
                return;
            }
            let (daemon, streams) = match connected {
                Ok(c) => c,
                Err(err) => {
                    wb.link.set(Link::Failed(format!("{err:#}")));
                    return;
                }
            };
            let daemon = Rc::new(daemon);
            *wb.inner.daemon.borrow_mut() = Some(daemon.clone());
            wb.device.connected_ms.set(Some(now_ms()));
            wb.link.set(Link::Ready);
            let ping = daemon.call::<sandhill_proto::PingReply>(Call::Ping);
            let kernels = daemon.call::<Vec<KernelspecInfo>>(Call::ListKernelspecs);
            // The list of devices may have no link of its own to this one.
            crate::step_news::follow(&crate::devices::devices(), &wb.host, &daemon);
            drop(daemon);
            let pending = wb.inner.pending_folder.borrow_mut().take();
            if let Some(folder) = pending {
                wb.open_project(folder);
            } else if let Some(folder) = folder {
                wb.open_project_with_file(folder, reopen);
            }
            if let Ok(about) = ping.await
                && current(&wb)
            {
                // Together: the device's logo and its Linux version read
                // both, and a region run twice in one turn is made anew.
                batch(|| {
                    wb.system.set(about.os.clone());
                    wb.device.about.set(Some(about));
                });
            }
            if let Ok(k) = kernels.await
                && current(&wb)
            {
                wb.kernels.set(k);
            }
            let terminal_wb = wb.clone();
            let mut terminals = streams.terminals;
            wb.task(async move {
                let take = |event| {
                    if !current(&terminal_wb) {
                        return false;
                    }
                    terminal_wb.agents.event(&event);
                    crate::agents::notify::changed(&terminal_wb, &event);
                    terminal_wb.bottom.terminal_event(&terminal_wb, event);
                    true
                };
                crate::arrivals::take_turns(&mut terminals, take, || ()).await;
            });
            // A project connection also carries Git questions and agent edits.
            if let Some(mut requests) = streams.requests {
                let request_wb = wb.clone();
                wb.task(async move {
                    while let Some(request) = requests.recv().await {
                        if !current(&request_wb) {
                            break;
                        }
                        let devices = crate::devices::devices();
                        if crate::step_news::heard(&devices, &request_wb.host, &request) {
                            continue;
                        }
                        if request.method == "git_credential"
                            && request_wb.project_path().as_deref() == Some(&request.project)
                        {
                            crate::panes::git::credential(&request_wb, request.id, &request.params);
                        } else if matches!(request.method.as_str(), "guide_run" | "guide_notebook")
                        {
                            crate::quick::guided::ai_work::on_request(&request_wb, request);
                        } else {
                            crate::agents::on_request(&request_wb, request);
                        }
                    }
                });
            }
            let mut events = streams.sessions;
            // The session events, as they come; the outputs of those taken
            // together are built and shown once.
            let taken = RefCell::new(Vec::new());
            let take = |Arrived { event, at }| {
                if !current(&wb) {
                    return false;
                }
                wb.on_event(event);
                taken.borrow_mut().push(at);
                true
            };
            let show = || {
                wb.show_outputs();
                let took = |at: std::time::Instant| at.elapsed().as_micros() as u64;
                let samples = taken.take().into_iter().map(took);
                wb.inner.latency.borrow_mut().samples_us.extend(samples);
            };
            crate::arrivals::take_turns(&mut events, take, show).await;
            if current(&wb) {
                wb.link
                    .set(Link::Failed("The connection to sandhilld ended".into()));
                wb.guided_connection_lost();
            }
        });
    }

    /// Leaves the connection (Reconnect, Disconnect, Restart sandhilld):
    /// its work stops touching the window, and the link to the daemon
    /// closes. Kernels and the daemon keep running.
    /// Empties the window after Disconnect, as today's `forget_connection`:
    /// no project, document, tree, kernels or pane contents until Connect.
    pub(crate) fn empty_window(&self) {
        // Nothing of the emptying is saved as the project's tabs.
        self.inner.tabs_restored.set(false);
        batch(|| {
            self.bottom.reset(self);
            self.side.reset();
            self.plot_window.reset();
            self.files.reset();
            self.setup.set(None);
            self.viewer.reset();
            // Every open tab goes too, but for unsaved ones; Connect opens
            // the shown one again.
            self.keep_unsaved_tabs();
            self.close_notebook();
            self.images.reset();
            self.folders.set(HashMap::new());
            self.open_folders.set(HashSet::new());
            self.kernels.set(Vec::new());
            self.project.set(None);
        });
    }

    pub(crate) fn drop_connection(&self) {
        self.inner.generation.set(self.inner.generation.get() + 1);
        self.project_chooser.set(None);
        if let Some(daemon) = self.inner.daemon.borrow_mut().take() {
            daemon.close();
        }
        self.pages
            .update(|pages| pages.retain(|key, _| !key.starts_with("file:")));
        self.language.forget_transport();
        self.device.forget();
    }

    /// Opens `path` as the window's project (`Call::OpenProject`), then its
    /// settings' kernels and the tree's root. Chosen while the daemon is
    /// still being reached, it opens once it is.
    pub fn open_project(&self, path: String) {
        self.open_project_with_file(path, None);
    }

    fn open_project_with_file(&self, path: String, reopen: Option<String>) {
        let Some(daemon) = self.daemon() else {
            *self.inner.pending_folder.borrow_mut() = Some(path);
            return;
        };
        let wb = self.clone();
        let generation = self.inner.generation.get();
        self.task(async move {
            let opened = daemon.call::<ProjectInfo>(Call::OpenProject { path }).await;
            if wb.inner.generation.get() != generation {
                return;
            }
            let info = match opened {
                Ok(info) => info,
                Err(err) => {
                    wb.notice
                        .problem(format!("Could not open the folder: {err:#}"));
                    return;
                }
            };
            if info.exists {
                let kernels = daemon
                    .call::<Vec<KernelspecInfo>>(Call::ListProjectKernelspecs {
                        path: info.path.clone(),
                    })
                    .await;
                if wb.inner.generation.get() != generation {
                    return;
                }
                if let Ok(k) = kernels
                    && !k.is_empty()
                {
                    wb.kernels.set(k);
                }
            }
            // The tabs it had, put back once it has opened; until then
            // the tabs emptied here are not saved.
            let kept_tabs = info.state["editor"].clone();
            wb.inner.tabs_restored.set(false);
            *wb.inner.editor.borrow_mut() = kept_tabs.clone();
            batch(|| {
                if wb.project_path().as_deref() != Some(&info.path) {
                    crate::quick::guided::ai_work::opens(&wb);
                    wb.guide.captions.clear();
                }
                wb.asking_trust.set(!info.trusted);
                wb.trust_error.set(None);
                wb.bottom.reset(&wb);
                wb.side.reset();
                wb.plot_window.reset();
                wb.files.reset();
                wb.setup.set(None);
                wb.viewer.reset();
                // Those kept as its connection went, or typed in since.
                wb.keep_unsaved_tabs();
                wb.close_notebook();
                wb.images.reset();
                wb.folders.set(HashMap::new());
                wb.open_folders.set(HashSet::new());
                wb.project.set(Some(info));
            });
            wb.device.project_opened();
            wb.follow_kept(daemon);
            wb.agents.opened(&wb);
            crate::panes::kernels::watch_memory(&wb);
            wb.read_folder(String::new());
            wb.read_setup();
            wb.bottom.opened(&wb);
            // An explored table or a guided analysis has a Guide.
            wb.quick_opened();
            // Reconnect puts back the document it had; otherwise the
            // tabs saved in the project's state come back.
            if let Some(file) = reopen {
                wb.inner.tabs_restored.set(true);
                wb.open_file(file);
            } else {
                wb.restore_tabs(&kept_tabs);
            }
        });
    }

    /// Trusts the open folder, as Juanjose answered its question.
    pub fn trust(&self) {
        let (Some(daemon), Some(path)) = (self.daemon(), self.project_path()) else {
            return;
        };
        if self.trust_saving.get_untracked() {
            return;
        }
        batch(|| {
            self.trust_saving.set(true);
            self.trust_error.set(None);
        });
        let wb = self.clone();
        self.task(async move {
            let trusted = daemon
                .call::<Value>(Call::TrustFolder { path: path.clone() })
                .await;
            wb.trust_saving.set(false);
            if wb.project_path().as_deref() != Some(path.as_str()) {
                return;
            }
            match trusted {
                Ok(_) => {
                    batch(|| {
                        wb.asking_trust.set(false);
                        wb.project.update(|p| {
                            if let Some(p) = p {
                                p.trusted = true;
                            }
                        });
                    });
                    wb.bottom.opened(&wb);
                    wb.agents.catalogue(&wb);
                    if wb.has_quick() {
                        wb.quick_start();
                    }
                }
                Err(err) => wb
                    .trust_error
                    .set(Some(format!("Could not trust the folder: {err:#}"))),
            }
        });
    }

    /// Whether the open project waits for trust, so nothing starts in it
    /// (tracked).
    pub fn restricted_signal(&self) -> Memo<bool> {
        let project = self.project;
        computed(move || project.with(|p| p.as_ref().is_some_and(|p| !p.trusted)))
    }

    pub fn trusted(&self) -> bool {
        self.project
            .with_untracked(|p| p.as_ref().is_some_and(|p| p.trusted))
    }

    pub(crate) fn join(&self, rel: &str) -> Option<String> {
        let root = self.project_path()?;
        Some(if rel.is_empty() {
            root
        } else {
            format!("{}/{rel}", root.trim_end_matches('/'))
        })
    }

    /// Lists a folder of the project (`Call::ListDir`), `""` for its root.
    pub fn read_folder(&self, rel: String) {
        let wb = self.clone();
        self.task(async move {
            wb.load_folder(rel).await;
        });
    }

    /// Also used by the Files pane's background check, which waits for
    /// each listing before requesting another one.
    pub(crate) async fn load_folder(&self, rel: String) {
        let (Some(daemon), Some(path)) = (self.daemon(), self.join(&rel)) else {
            return;
        };
        // A folder read again keeps its rows until the new list comes.
        if !self.folders.with_untracked(|f| f.contains_key(&rel)) {
            self.folders.update(|f| {
                f.insert(rel.clone(), Folder::Loading);
            });
        }
        let serial = self.files.reads.begin(&rel);
        let sized = self.files.sort.get_untracked() == crate::tree::SortBy::Size;
        let listed = daemon
            .call::<Vec<DirEntry>>(Call::ListDir {
                path,
                // Folder sizes are only worked out when sorting by size.
                sizes: sized,
                marks: false,
            })
            .await;
        if !self.files.reads.finish(&rel, serial) || !self.is_current_daemon(&daemon) {
            return;
        }
        let folder = match listed {
            Ok(mut entries) => {
                entries.retain(|e| !HIDDEN.contains(&e.name.as_str()));
                sort_entries(&mut entries);
                Folder::Ready(entries)
            }
            Err(err) => Folder::Failed(format!("{err:#}")),
        };
        if self
            .folders
            .with_untracked(|f| f.get(&rel) != Some(&folder))
        {
            self.folders.update(|f| {
                f.insert(rel, folder);
            });
        }
    }

    pub fn toggle_folder(&self, rel: &str) {
        let opening = !self.open_folders.with_untracked(|o| o.contains(rel));
        self.open_folders.update(|o| {
            if opening {
                o.insert(rel.to_string());
            } else {
                o.remove(rel);
            }
        });
        if opening {
            self.read_folder(rel.to_string());
        }
    }

    pub(crate) fn close_notebook(&self) {
        self.inner
            .document_load
            .set(self.inner.document_load.get() + 1);
        self.open_file.set(None);
        // Another tab, or none: its document shows, not a file's history.
        self.history.close();
        self.notebook.set(None);
        self.doc_error.set(None);
        self.session.set(Session::None);
        self.live_kernel.set(None);
        self.cell_runs.set(HashMap::new());
        self.stored.set(Stored::default());
        self.waiting.set(Vec::new());
        self.focused_cell.set(None);
        self.selected_cell.set(None);
        self.dirty.set(false);
        self.media.set(None);
        self.h5ad.set(None);
        // An image tab's document is kept for its tab while it is open.
        self.images.close(self);
        self.markdown_rendered.set(false);
        self.preview.reset();
        self.inner.media_file.borrow_mut().take();
        self.find.clear();
        self.page_scroll.clear();
        self.page.come_back(None);
        self.outline.clear();
        self.language.hover.close();
        self.language.diagnostics.clear();
        self.language.signature.hide();
        self.inner.sources.borrow_mut().clear();
        self.inner.saved.borrow_mut().clear();
        self.inner.runs.borrow_mut().clear();
        self.inner.restore_undo.borrow_mut().clear();
        self.inner.restore_redo.borrow_mut().clear();
        self.inner.other_shape.take();
    }

    /// Opens a document from the tree, or shows its tab when it is open:
    /// the shown one stays open in its tab, unsaved edits and kernel kept
    /// (today's `tabs`).
    pub fn open_file(&self, rel: String) {
        self.layout.reveal_middle();
        self.side.data.document();
        self.history.close();
        if self
            .open_file
            .with_untracked(|f| f.as_deref() == Some(rel.as_str()))
        {
            return;
        }
        let local = (self.host == sandhill_link::LOCAL)
            .then(|| self.project_path())
            .flatten();
        let tab = self.tabs.with_untracked(|t| {
            tab_for_path(t, &rel, local.as_deref().map(std::path::Path::new)).cloned()
        });
        if let Some(tab) = tab {
            self.show_tab(tab);
            return;
        }
        self.open_file_now(rel);
    }

    /// The tab `rel` shown: the shown document parked, `rel`'s taken back.
    pub fn show_tab(&self, rel: String) {
        if self
            .open_file
            .with_untracked(|f| f.as_deref() == Some(rel.as_str()))
        {
            return;
        }
        let parked = self.inner.parked.borrow_mut().remove(&rel);
        match parked {
            Some(parked) if parked.notebook.is_some() => {
                self.park();
                self.unpark(rel, parked);
            }
            // A preview, a summary or a tab still opening: read again.
            _ => self.open_file_now(rel),
        }
    }

    /// Before another document shows: the shown one's state, kept in its
    /// tab, then the editor emptied.
    fn park(&self) {
        self.settle_results();
        self.park_here();
    }

    /// [`Self::park`] when the file has another path already.
    fn park_here(&self) {
        let Some(rel) = self.open_file.get_untracked() else {
            return;
        };
        // First: it moves the results of chunks typed a moment ago.
        let place = self.page.leave(self);
        let parked = Parked {
            editors: self.find.leave(),
            page_scroll: self.page_scroll.leave(),
            notebook: self.notebook.get_untracked(),
            sources: self.inner.sources.borrow().clone(),
            saved: self.inner.saved.borrow().clone(),
            mtime_ms: self.inner.mtime_ms.get(),
            dirty: self.dirty.get_untracked(),
            session: self.session.get_untracked(),
            live_kernel: self.live_kernel.get_untracked(),
            cell_runs: self.cell_runs.get_untracked(),
            stored: self.stored.get_untracked(),
            runs: std::mem::take(&mut *self.inner.runs.borrow_mut()),
            markdown_rendered: self.markdown_rendered.get_untracked(),
            waiting: self.waiting.get_untracked(),
            place,
            selected_cell: self.selected_cell.get_untracked(),
            restore_undo: std::mem::take(&mut *self.inner.restore_undo.borrow_mut()),
            restore_redo: std::mem::take(&mut *self.inner.restore_redo.borrow_mut()),
            other_shape: self.inner.other_shape.take(),
        };
        if parked.dirty {
            self.parked_dirty.update(|d| {
                d.insert(rel.clone());
            });
        }
        self.inner.parked.borrow_mut().insert(rel, parked);
        self.close_notebook();
    }

    /// Shows parked document `rel` as it was left, its unsaved edits in
    /// its editors and its outputs as its kernel's events left them.
    fn unpark(&self, rel: String, parked: Parked) {
        self.parked_dirty.update(|d| {
            d.remove(&rel);
        });
        let Some(mut nb) = parked.notebook else {
            return;
        };
        for cell in &mut nb.cells {
            if let Some(source) = parked.sources.get(&cell.id) {
                cell.source = source.clone();
            }
        }
        *self.inner.sources.borrow_mut() = parked.sources;
        *self.inner.saved.borrow_mut() = parked.saved;
        self.inner.mtime_ms.set(parked.mtime_ms);
        *self.inner.runs.borrow_mut() = parked.runs;
        *self.inner.restore_undo.borrow_mut() = parked.restore_undo;
        *self.inner.restore_redo.borrow_mut() = parked.restore_redo;
        self.inner.other_shape.replace(parked.other_shape);
        self.page.come_back(parked.place);
        self.find.come_back(parked.editors);
        self.page_scroll.come_back(parked.page_scroll);
        let session = parked.session.clone();
        batch(|| {
            self.open_file.set(Some(rel));
            self.dirty.set(parked.dirty);
            // A start still under way finishes for it (its queued cells
            // then run).
            self.session.set(session.clone());
            self.waiting.set(parked.waiting);
            self.live_kernel.set(parked.live_kernel);
            self.cell_runs.set(parked.cell_runs);
            self.stored.set(parked.stored);
            self.markdown_rendered.set(parked.markdown_rendered);
            self.selected_cell.set(parked.selected_cell);
            self.notebook.set(Some(nb.clone()));
        });
        // Its kernel's events went on gathering while it was parked; the
        // Console moves to it, as when a document is activated (today's
        // `follow_console_session` when a tab shows).
        if let Session::Ready(id) = session {
            self.bottom.console.follow_document(self, id);
        }
        if let Some(file) = self.open_file.get_untracked() {
            crate::quick::guided::ai_work::notebook_opened(self, &file);
        }
        self.fetch_pictures_for_notebook();
    }

    /// Where a document opens: the shown one parked (unless it is `rel`),
    /// the editor emptied, and `rel`'s tab added after the shown one.
    pub(crate) fn begin_document(&self, rel: &str) {
        let shown = self.open_file.get_untracked();
        if shown.as_deref() != Some(rel) {
            self.park();
        }
        self.close_notebook();
        self.inner.parked.borrow_mut().remove(rel);
        self.tabs.update(|tabs| {
            if !tabs.iter().any(|t| t == rel) {
                tabs.push(rel.to_string());
            }
        });
        self.open_file.set(Some(rel.to_string()));
        crate::quick::guided::ai_work::notebook_opened(self, rel);
    }

    /// File → Close Tab (⌘W), or a title bar tab's close button: closes the
    /// shown document, asking first about unsaved changes, its running
    /// kernel and AI conversations about it (`window::close_card`).
    pub fn close_file(&self) {
        if self.open_file.with_untracked(Option::is_none) {
            return;
        }
        if self.dirty.get_untracked() || crate::window::close_asks(self) {
            // No document to open next: only close.
            self.asking_save.set(Some(String::new()));
            return;
        }
        self.page_closes();
        self.close_shown();
    }

    /// Closes tab `rel`: shown first, then closed as [`Self::close_file`].
    pub fn close_tab(&self, rel: String) {
        if self
            .open_file
            .with_untracked(|f| f.as_deref() != Some(rel.as_str()))
        {
            let parked_clean = self
                .inner
                .parked
                .borrow()
                .get(&rel)
                .is_none_or(|p| !p.dirty && !matches!(p.session, Session::Ready(_)));
            if parked_clean && !crate::window::conversations_about(self, &rel) {
                // Nothing to ask: it goes without showing.
                let doc = self.inner.parked.borrow_mut().remove(&rel);
                if let Some(mut doc) = doc {
                    self.parked_closes(&mut doc);
                }
                self.parked_dirty.update(|d| {
                    d.remove(&rel);
                });
                self.tabs.update(|t| t.retain(|r| *r != rel));
                return;
            }
            self.show_tab(rel);
        }
        self.close_file();
    }

    /// Unsaved changes in any open document, shown or parked.
    pub fn any_unsaved(&self) -> bool {
        self.dirty.get_untracked() || self.inner.parked.borrow().values().any(|p| p.dirty)
    }

    /// The open documents with unsaved changes, by path relative to the
    /// project: the shown one first.
    pub fn unsaved_tabs(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .open_file
            .get_untracked()
            .filter(|_| self.dirty.get_untracked())
            .into_iter()
            .collect();
        out.extend(
            self.inner
                .parked
                .borrow()
                .iter()
                .filter(|(_, p)| p.dirty)
                .map(|(rel, _)| rel.clone()),
        );
        out
    }

    /// Saves every open document with unsaved changes, one tab after
    /// another (each shown to be saved); `done(true)` once all are written.
    /// A linked data file asks first, as [`Self::save_then`].
    pub fn save_all_then(&self, done: impl FnOnce(bool) + 'static) {
        self.save_all_asking(move |saved| done(saved == Saved::Written));
    }

    /// [`Self::save_all_then`], telling a linked file's card's answer
    /// ([`Saved::Kept`]) apart from a save that failed: quitting stops on
    /// it (Juanjose, 2026-12-05). Each linked file asks in turn, one card
    /// at a time.
    pub fn save_all_asking(&self, done: impl FnOnce(Saved) + 'static) {
        self.save_each(true, HashSet::new(), Box::new(done));
    }

    /// [`Self::save_all_then`] where no card can be answered (uninstalling,
    /// from Welcome): a linked data file stays unsaved, as
    /// [`Self::autosave_then`].
    pub fn autosave_all_then(&self, done: impl FnOnce(bool) + 'static) {
        self.save_each(
            false,
            HashSet::new(),
            Box::new(move |saved| done(saved == Saved::Written)),
        );
    }

    /// [`Self::save_all_then`]'s steps: each file tried once, so a file
    /// that stays unsaved ends it rather than going round again.
    fn save_each(&self, asks: bool, mut tried: HashSet<String>, done: Box<dyn FnOnce(Saved)>) {
        let unsaved = self.unsaved_tabs();
        let Some(next) = unsaved.iter().find(|r| !tried.contains(*r)).cloned() else {
            done(if unsaved.is_empty() {
                Saved::Written
            } else {
                Saved::Failed
            });
            return;
        };
        tried.insert(next.clone());
        self.show_tab(next);
        let wb = self.clone();
        self.save_with(
            asks,
            Box::new(move |saved| {
                if saved == Saved::Written {
                    wb.save_each(asks, tried, done);
                } else {
                    done(saved);
                }
            }),
        );
    }

    /// The shown notebook as it is now, its cells holding their current
    /// text.
    fn shape_now(&self) -> Option<Shape> {
        let mut notebook = self.notebook.get_untracked()?;
        for cell in &mut notebook.cells {
            if let Some(text) = self.cell_source(&cell.id) {
                cell.source = text;
            }
        }
        Some(Shape {
            notebook,
            results: restored::Results::default(),
            dirty: self.dirty.get_untracked(),
            expected: Vec::new(),
            editors: HashMap::new(),
        })
    }

    /// The shown notebook as it is, its editors about to go for those of
    /// another version of it, on the same place of its page.
    fn shape_left(&self) -> Option<Shape> {
        let mut shape = self.shape_now()?;
        shape.editors = self.find.leave();
        self.page_scroll.come_back(self.page_scroll.leave());
        Some(shape)
    }

    /// After a restore that showed `sources`: `before` goes on the undo
    /// stack, and redo is forgotten.
    fn restored(&self, mut before: Shape, sources: Vec<String>) {
        /// A program can write the file every second for hours.
        const MOST: usize = 20;
        before.expected = sources;
        let mut undo = self.inner.restore_undo.borrow_mut();
        undo.push(before);
        let over = undo.len().saturating_sub(MOST);
        undo.drain(..over);
        drop(undo);
        self.inner.restore_redo.borrow_mut().clear();
    }

    /// ⌘Z (⇧⌘Z with `redo`) in a notebook: the last restore taken back (or
    /// done again) when nothing was typed since; false otherwise, so the
    /// editor's own undo runs.
    pub fn undo_restore(&self, redo: bool) -> bool {
        let stack = if redo {
            &self.inner.restore_redo
        } else {
            &self.inner.restore_undo
        };
        let Some(mut top) = stack.borrow_mut().pop() else {
            return false;
        };
        if self.current_sources() != top.expected {
            stack.borrow_mut().push(top);
            return false;
        }
        let Some(mut back) = self.shape_left() else {
            stack.borrow_mut().push(top);
            return false;
        };
        back.expected = top
            .notebook
            .cells
            .iter()
            .map(|c| c.source.clone())
            .collect();
        // The cells it leaves as they are keep their editors' undo.
        for (ix, cell) in top.notebook.cells.iter().enumerate() {
            let same = |c: &notebook::Cell| c.id == cell.id && c.source == cell.source;
            if !top.editors.contains_key(&ix)
                && let Some(at) = back.notebook.cells.iter().position(same)
                && let Some(kept) = back.editors.remove(&at)
            {
                top.editors.insert(ix, kept);
            }
        }
        self.cell_runs.update(|runs| {
            let made_by = |cell: &str, run: &RunView| restored::made_by(&top.notebook, cell, run);
            back.results = top.results.swapped(runs, made_by);
        });
        // Unsaved when it was, or when something else was saved since.
        let unsaved = top.dirty || back.expected != *self.inner.saved.borrow();
        if redo {
            self.inner.restore_undo.borrow_mut().push(back);
        } else {
            self.inner.restore_redo.borrow_mut().push(back);
        }
        {
            let mut sources = self.inner.sources.borrow_mut();
            sources.clear();
            for cell in &top.notebook.cells {
                sources.insert(cell.id.clone(), cell.source.clone());
            }
        }
        self.dirty.set(unsaved);
        // The cells are made again from it.
        let target = self.notebook;
        let dirty = self.dirty;
        let notebook = top.notebook;
        self.find.come_back(top.editors);
        target.set(None);
        // The project's owner: emptying the notebook draws again the cell
        // whose key asked (`crate::tasks`).
        self.task(async move {
            timer(std::time::Duration::ZERO).await;
            target.set(Some(notebook));
            dirty.set(unsaved);
        });
        true
    }

    /// Where Insert into Document puts code (today's `insertion_editor`):
    /// the shown script, or the notebook's current code cell; none for a
    /// text file, a preview, a summary, the Guide, a diff or history.
    pub fn insertion_editor(&self) -> Option<Rc<nsh_base::EditorApi>> {
        if self.media.with_untracked(Option::is_some)
            || self.h5ad.with_untracked(Option::is_some)
            || self.images.doc.with_untracked(Option::is_some)
            || self.history.file.with_untracked(Option::is_some)
            || self.git.diff_shown.get_untracked()
            || self.guide.selected.get_untracked()
            || self.signal.inner().shown.get_untracked()
            || self.pipeline_map.shown.get_untracked()
        {
            return None;
        }
        let nb = self.notebook.get_untracked()?;
        if !nb.can_run() {
            return None;
        }
        let ix = if nb.single_editor() {
            0
        } else {
            let current = self
                .focused_cell
                .get_untracked()
                .or_else(|| self.selected_cell.get_untracked())?;
            nb.cells.iter().position(|c| c.id == current)?
        };
        if nb.cells.get(ix)?.kind != notebook::CellKind::Code {
            return None;
        }
        self.find.editor(ix).map(|(api, _)| api)
    }

    /// Inserts `code` at the caret of [`Self::insertion_editor`]; whether
    /// it could.
    pub fn insert_into_document(&self, code: &str) -> bool {
        let Some(api) = self.insertion_editor() else {
            return false;
        };
        api.focus();
        // Its own lines: what followed the caret stays on the next one.
        let mut code = code.to_string();
        if !code.ends_with('\n') {
            code.push('\n');
        }
        api.insert(code);
        true
    }

    /// The open document (shown or parked) whose kernel is `session`.
    pub fn session_file(&self, session: &str) -> Option<String> {
        if matches!(self.session.get_untracked(), Session::Ready(ref s) if s == session) {
            return self.open_file.get_untracked();
        }
        self.inner
            .parked
            .borrow()
            .iter()
            .find(|(_, p)| matches!(&p.session, Session::Ready(s) if s == session))
            .map(|(rel, _)| rel.clone())
    }

    /// The kernels of the open documents that are parked.
    pub(crate) fn parked_sessions(&self) -> Vec<String> {
        self.inner
            .parked
            .borrow()
            .values()
            .filter_map(|p| match &p.session {
                Session::Ready(id) => Some(id.clone()),
                _ => None,
            })
            .collect()
    }

    /// The close card's ticked stops, run once the file has closed (not
    /// when the save fails or the card is cancelled).
    pub(crate) fn after_close(&self, stop: impl FnOnce() + 'static) {
        *self.inner.on_closed.borrow_mut() = Some(Box::new(stop));
    }

    /// The shown document's tab closed (its kernel keeps running), and the
    /// tab beside it shown, as browsers do.
    pub(crate) fn close_shown(&self) {
        let Some(rel) = self.open_file.get_untracked() else {
            return;
        };
        let stop = self.inner.on_closed.borrow_mut().take();
        if let Some(stop) = stop {
            stop();
        }
        let mut next = None;
        self.tabs.update(|tabs| {
            if let Some(ix) = tabs.iter().position(|t| *t == rel) {
                tabs.remove(ix);
                next = tabs.get(ix.min(tabs.len().saturating_sub(1))).cloned();
            }
        });
        self.close_notebook();
        if let Some(next) = next {
            self.show_tab(next);
        }
    }

    /// [`Self::open_media`] for a TIFF the image view found to be a plain
    /// picture (`crate::images`).
    pub(crate) fn open_media_now(&self, rel: String, path: String) {
        self.open_media(rel, path);
    }

    /// Opens a picture or a PDF as a preview: a copy through the daemon,
    /// shown by PDFKit (`media/`).
    fn open_media(&self, rel: String, path: String) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        batch(|| {
            self.begin_document(&rel);
            self.media.set(Some(MediaDoc {
                rel: rel.clone(),
                pdf: crate::media::is_pdf(&rel),
                state: MediaState::Loading,
            }));
        });
        let wb = self.clone();
        let load = self.inner.document_load.get();
        self.task(async move {
            let loaded = crate::media::load(&daemon, path).await;
            if wb.inner.document_load.get() != load || !wb.is_current_daemon(&daemon) {
                return;
            }
            let state = match loaded {
                Ok(file) => {
                    let at = file.path().to_string_lossy().into_owned();
                    *wb.inner.media_file.borrow_mut() = Some(file);
                    MediaState::Ready(at)
                }
                Err(err) => MediaState::Failed(format!("{err:#}")),
            };
            wb.media.update(|m| {
                if let Some(m) = m {
                    m.state = state;
                }
            });
        });
    }

    /// "Open x with its default app?" (today's `offer_external`), then
    /// the Mac's default app for it.
    pub fn offer_external(&self, path: String) {
        let name = path.rsplit('/').next().unwrap_or(&path).to_string();
        // A server's file is downloaded first and the copy opened, as the
        // Files menu does; nothing runs on the server.
        let remote = self.host != sandhill_link::LOCAL;
        let (detail, action) = if remote {
            (
                "This file is on the server. Download a copy to this Mac and open that copy with its default app? No application will run on the server.",
                "Download to This Mac and Open",
            )
        } else {
            (
                "This file is not supported by the editor. Open it with this Mac's default application?",
                "Open with Default App",
            )
        };
        let wb = self.clone();
        self.task(async move {
            let answer = nsh_base::alert_dialog()
                .title(format!("Open “{name}” with its default app?"))
                .description(detail)
                .action("open", action)
                .cancel("cancel", "Cancel")
                .show()
                .await;
            if answer.ok().and_then(|a| a.action).as_deref() == Some("open") {
                crate::panes::files::open_external(&wb, path);
            }
        });
    }

    /// Opens `path` (on this Mac) in its default app.
    pub fn open_external(&self, path: String) {
        let wb = self.clone();
        self.task(async move {
            if let Err(err) = open_path(std::path::PathBuf::from(&path)).await {
                wb.notice
                    .problem(format!("Could not open it with its default app: {err}"));
            }
        });
    }

    /// Opens `next` after the save question, or only closes for `""`.
    fn go_on(&self, next: String) {
        if next.is_empty() {
            self.close_shown();
        } else {
            self.open_file_now(next);
        }
    }

    /// The save question's answers: save then go on, go on without saving,
    /// or stay.
    pub fn answer_save(&self, answer: SaveAnswer) {
        let Some(next) = self.asking_save.get_untracked() else {
            return;
        };
        match answer {
            SaveAnswer::Cancel => {
                self.inner.on_closed.borrow_mut().take();
                self.asking_save.set(None)
            }
            SaveAnswer::Discard => {
                self.asking_save.set(None);
                self.page_closes();
                self.dirty.set(false);
                self.go_on(next);
            }
            SaveAnswer::Save => {
                let wb = self.clone();
                self.save_then(move |saved| {
                    wb.asking_save.set(None);
                    if saved {
                        wb.page_closes();
                        wb.go_on(next);
                    } else {
                        // Not written: the file stays open, nothing stops.
                        wb.inner.on_closed.borrow_mut().take();
                    }
                });
            }
        }
    }

    /// Opens a notebook: its text (`ReadDocument`, falling back to
    /// `ReadNotebook`) and its cells' latest runs (`FileOutputs`) together.
    fn open_file_now(&self, rel: String) {
        let (Some(daemon), Some(path)) = (self.daemon(), self.join(&rel)) else {
            return;
        };
        // Microscope files (TIFFs among them) and image tabs put aside
        // open in the image view, the daemon asked first
        // (`crate::images`; questions 477, 490 and 491).
        if crate::images::open_from_files(self, &rel, &path) {
            return;
        }
        // Pictures and PDFs open as previews.
        if crate::media::is_media(&rel) {
            self.open_media(rel, path);
            return;
        }
        // A CSV or TSV first asks how to open it: as text, or imported
        // into a live session.
        if notebook::format_of(&rel) == Some(notebook::Format::Delimited)
            && !crate::panes::import::opens_as_text(self, &rel)
        {
            return;
        }
        // HTML files show in the Viewer.
        if crate::panes::viewer::is_html(&rel) {
            crate::panes::viewer::open_html(self, path, rel);
            return;
        }
        // AnnData: a read-only summary from the daemon (no kernel).
        if crate::h5ad::is_h5ad(&rel) {
            crate::h5ad::open(self, rel, path);
            return;
        }
        // Binary kinds without a preview (Office files among them) go to
        // the default app, if Juanjose says so.
        if notebook::is_binary(&rel) {
            self.offer_external(path);
            return;
        }
        let format = notebook::format_of(&rel);
        let is_notebook = matches!(
            format,
            Some(notebook::Format::Ipynb | notebook::Format::Quarto)
        );
        batch(|| self.begin_document(&rel));
        let wb = self.clone();
        let project = self.project_path();
        let load = self.inner.document_load.get();
        let generation = self.inner.generation.get();
        self.task(async move {
            let current =
                || wb.inner.document_load.get() == load && wb.inner.generation.get() == generation;
            // Every other file reads as text: a notebook whole, any other
            // file at most its first 5 MB, after its first bytes are looked
            // at when its kind is unknown or shared with a binary one.
            if !is_notebook {
                let known = format.is_some();
                if !known || notebook::shared_with_binary(&path) {
                    match crate::documents::sniff(&daemon, &path, known).await {
                        Ok(true) => {}
                        Ok(false) => {
                            wb.close_shown();
                            wb.offer_external(path);
                            return;
                        }
                        Err(err) => {
                            wb.doc_error.set(Some(format!("{err:#}")));
                            return;
                        }
                    }
                }
            }
            // After what this page told the daemon as it closed, and with
            // whether the daemon can move results (older ones can't).
            let outputs = is_notebook.then(|| {
                daemon.call_in_order::<FileOutputs>(Call::FileOutputs { file: path.clone() })
            });
            let can_move = (format == Some(notebook::Format::Quarto)).then(|| {
                daemon.call_in_order::<usize>(Call::MoveCellOutputs {
                    file: path.clone(),
                    moves: Vec::new(),
                    saved: None,
                })
            });
            let (text, truncated) = if let Some(format) = format.filter(|_| is_notebook) {
                let text = crate::documents::read_whole(&daemon, &path, format).await;
                (text, false)
            } else {
                match crate::documents::read_text_preview(daemon.clone(), path.clone(), project)
                    .await
                {
                    Ok((t, truncated)) => (Ok(t), truncated),
                    Err(err) => (Err(err), false),
                }
            };
            let mtime = text.as_ref().map(|t| t.mtime_ms).unwrap_or(0);
            if !current() {
                return;
            }
            let nb = text.and_then(|t| notebook::parse_loaded(&path, &t.text, truncated));
            let nb = match nb {
                Ok(nb) => nb,
                Err(err) => {
                    wb.doc_error.set(Some(format!("{err:#}")));
                    return;
                }
            };
            // A colouring chosen for this file on this Mac wins over its
            // type's (today's `show_notebook`).
            let nb = match crate::settings::text_colouring(&wb.host, &nb.path) {
                Some(choice) if nb.can_recolour() => nb.recoloured(&choice),
                _ => nb,
            };
            // A Quarto or R Markdown document opens as one page, its
            // results under its chunks (Juanjose, 2026-12-04,
            // `docs/design/done/quarto-page-plan.md`).
            let nb = if nb.format == notebook::Format::Quarto && !nb.truncated {
                let sources: Vec<String> = nb.cells.iter().map(|c| c.source.clone()).collect();
                crate::quarto_page::as_page(&nb, &sources)
            } else {
                nb
            };
            // Its chunks, which its results are kept under.
            let page_chunks = nb
                .quarto_source()
                .then(|| crate::quarto_page::chunks::read(&nb.cells[0].source));
            {
                let mut sources = wb.inner.sources.borrow_mut();
                for cell in &nb.cells {
                    sources.insert(cell.id.clone(), cell.source.clone());
                }
                *wb.inner.saved.borrow_mut() = nb.cells.iter().map(|c| c.source.clone()).collect();
                wb.inner.mtime_ms.set(mtime);
            }
            let ids: HashSet<String> = nb.cells.iter().map(|c| c.id.clone()).collect();
            // Keep the notebook in its opening state until its old kernel
            // and outputs have been found. A Run must use that kernel.
            if is_notebook {
                crate::checks::hold_notebook_restore().await;
            }
            // Saved outputs: each cell's latest run.
            let saved = match outputs {
                Some(outputs) => outputs.await.ok(),
                None => None,
            };
            if !current() {
                return;
            }
            if let Some(saved) = saved {
                // Renamed in Finder or the Terminal since.
                if let Some(old) = &saved.renamed_from {
                    wb.documents_moved(&|file: &str| {
                        Some(if file == old { &path } else { file }.to_string())
                    });
                }
                // The kernel the notebook last ran in, if it still runs: it is
                // the notebook's again, with its variables, as today's app
                // adopts it (`show_saved_outputs`).
                let latest = saved
                    .cells
                    .iter()
                    .filter(|c| !c.session.is_empty())
                    .max_by_key(|c| c.started_ms)
                    .map(|c| c.session.clone());
                let mut views = HashMap::new();
                // A Quarto page can also have older results whose ID was
                // shared by more than one chunk. A notebook uses cell IDs.
                let mine: Vec<(String, sandhill_proto::CellOutputs)> = match &page_chunks {
                    Some(found) => {
                        let tied = crate::quarto_page::chunks::tie_saved(
                            &shown(&nb.cells[0].source),
                            found,
                            &saved.cells,
                            &saved.quarto_sources,
                        );
                        let moves = match can_move {
                            Some(answer) => answer.await.is_ok(),
                            None => false,
                        };
                        if !current() {
                            return;
                        }
                        wb.stored
                            .set(Stored::opened(found, &saved.cells, &tied, moves));
                        let mut cells: Vec<Option<sandhill_proto::CellOutputs>> =
                            saved.cells.into_iter().map(Some).collect();
                        found
                            .iter()
                            .zip(tied.runs)
                            .filter_map(|(chunk, tie)| {
                                Some((chunk.cell_id.clone(), cells[tie?].take()?))
                            })
                            .collect()
                    }
                    None => saved
                        .cells
                        .into_iter()
                        .filter(|c| ids.contains(&c.cell_id))
                        .map(|c| (c.cell_id.clone(), c))
                        .collect(),
                };
                for (id, c) in mine {
                    views.insert(
                        id,
                        RunView {
                            outputs: c.outputs,
                            finished: c.finished_ms.is_some(),
                            status: c.status,
                            execution_count: c.execution_count,
                            code: c.code,
                            part: c.part,
                            started_ms: Some(c.started_ms),
                            finished_ms: c.finished_ms,
                            session: c.session,
                            run: c.run,
                        },
                    );
                }
                wb.cell_runs.set(views);
                if let Some(latest) = latest
                    && wb.trusted()
                {
                    wb.adopt(&daemon, &nb.path, latest, saved.seq, &current)
                        .await;
                }
            }
            if current() {
                if page_chunks.is_some() {
                    wb.changes_opened(&nb.path, &nb.cells[0].source);
                }
                wb.notebook.set(Some(nb));
                wb.fetch_pictures_for_notebook();
            }
        });
    }

    /// Makes `session` the notebook's kernel when it is still running,
    /// subscribed from `since` so no output after the saved ones is missed.
    async fn adopt(
        &self,
        daemon: &Daemon,
        path: &str,
        session: String,
        since: i64,
        current: &impl Fn() -> bool,
    ) {
        let running = daemon
            .call::<Vec<SessionInfo>>(Call::ListSessions)
            .await
            .ok()
            .and_then(|all| {
                all.into_iter()
                    .find(|s| s.id == session && s.status == sandhill_proto::SessionStatus::Running)
            });
        let Some(running) = running else {
            return;
        };
        if !current() {
            return;
        }
        // Replay can arrive as soon as Subscribe answers. Route it to the
        // notebook now, before the Run button can send any new work.
        self.session.set(Session::Ready(session.clone()));
        self.saw(&session, since);
        let subscribed = daemon
            .call::<Subscribed>(Call::Subscribe {
                session: session.clone(),
                since_seq: Some(since),
            })
            .await;
        if !current() {
            return;
        }
        if let Err(err) = subscribed {
            self.session.set(Session::Failed(format!(
                "Could not follow the kernel: {err:#}"
            )));
        } else if self.session.get_untracked() == Session::Ready(session.clone()) {
            // The document's kernel is the one running for it, remembered.
            self.live_kernel.set(Some(running.kernel.clone()));
            self.remember_kernel(path, &running.kernel);
            self.bottom.console.follow_document(self, session);
        }
    }

    /// Reads the project's settings (`GetProjectSettings`): the kernels its
    /// documents start in, and where they run.
    pub fn read_setup(&self) {
        let (Some(daemon), Some(path)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let setup = daemon
            .call::<sandhill_proto::ProjectSetup>(Call::GetProjectSettings { path: path.clone() });
        let wb = self.clone();
        self.task(async move {
            if let Ok(setup) = setup.await
                && wb.project_path().as_deref() == Some(path.as_str())
            {
                wb.setup.set(Some(setup));
            }
        });
    }

    /// The kernel the project runs `language` in: its settings', else the
    /// environment its files point to (`ProjectSetup`'s `r` and `python`).
    pub fn project_kernel(&self, language: Option<&str>) -> Option<String> {
        self.setup.with(|s| {
            let s = s.as_ref()?;
            match language?.to_ascii_lowercase().as_str() {
                "r" => s.r.clone(),
                "python" => s.python.clone(),
                _ => None,
            }
        })
    }

    /// The kernel a document used last time, from the project's state.
    pub fn remembered_kernel(&self, path: &str) -> Option<String> {
        self.project.with(|p| {
            p.as_ref()?.state["documents"][path]["kernel"]
                .as_str()
                .map(str::to_string)
        })
    }

    /// The kernel the Console used last in this project, from the
    /// project's state (what an empty Variables pane or Console offers when
    /// the project names none).
    pub fn console_kernel(&self) -> Option<String> {
        self.project.with(|p| {
            p.as_ref()?.state["console"]["kernel"]
                .as_str()
                .map(str::to_string)
        })
    }

    /// Remembers the Console's kernel in the project's state.
    pub fn remember_console_kernel(&self, kernel: &str) {
        if self.console_kernel().as_deref() == Some(kernel) {
            return;
        }
        let mut state = None;
        self.project.update(|p| {
            let Some(p) = p else { return };
            if !p.state.is_object() {
                p.state = serde_json::json!({});
            }
            if !p.state["console"].is_object() {
                p.state["console"] = serde_json::json!({});
            }
            p.state["console"]["kernel"] = Value::String(kernel.to_string());
            state = Some((p.path.clone(), p.state.clone()));
        });
        if let (Some(daemon), Some((path, state))) = (self.daemon(), state) {
            let state = self.state_to_save(state);
            daemon.fire(Call::SaveProjectState { path, state });
        }
    }

    /// Remembers a document's kernel in the project's state
    /// (`SaveProjectState`), as today's app does.
    pub fn remember_kernel(&self, path: &str, kernel: &str) {
        self.remember(path, "kernel", Value::String(kernel.to_string()));
    }

    /// What the project's state keeps as `what` of the document at `path`.
    fn remembered(&self, path: &str, what: &str) -> Value {
        self.project.with_untracked(|p| {
            let state = p.as_ref().map(|p| &p.state["documents"][path][what]);
            state.cloned().unwrap_or_default()
        })
    }

    fn remember(&self, path: &str, what: &str, value: Value) {
        if self.remembered(path, what) != value {
            self.change_documents(|documents| {
                if !documents[path].is_object() {
                    documents[path] = serde_json::json!({});
                }
                documents[path][what] = value;
            });
        }
    }

    /// `change` to what the project's state keeps of its documents, an
    /// object by their paths, which is saved.
    fn change_documents(&self, change: impl FnOnce(&mut Value)) {
        let mut state = None;
        self.project.update(|p| {
            let Some(p) = p else { return };
            if !p.state.is_object() {
                p.state = serde_json::json!({});
            }
            if !p.state["documents"].is_object() {
                p.state["documents"] = serde_json::json!({});
            }
            change(&mut p.state["documents"]);
            state = Some((p.path.clone(), p.state.clone()));
        });
        if let (Some(daemon), Some((path, state))) = (self.daemon(), state) {
            let state = self.state_to_save(state);
            daemon.fire(Call::SaveProjectState { path, state });
        }
    }

    /// The open document's kernel (tracked), as today's app recovers it: a
    /// running one taken back for it, else the one it used last time, else
    /// the project's for its language, else the one it names or the first
    /// for its language. A remembered kernel that has gone stays the choice
    /// (starting it says so) rather than another taking its place.
    pub fn document_kernel(&self) -> Option<String> {
        let nb = self.notebook.get()?;
        let live = self.live_kernel.get();
        let remembered = self.remembered_kernel(&nb.path);
        let project = self.project_kernel(nb.language.as_deref());
        self.kernels.with(|k| {
            notebook::recover_kernel(
                &nb,
                k,
                live.as_deref(),
                remembered.as_deref(),
                project.as_deref(),
            )
        })
    }

    /// Why a kernel can't run the open document, if it can't.
    pub fn kernel_unavailable(&self, name: &str) -> Option<String> {
        let spec = self
            .kernels
            .with_untracked(|k| k.iter().find(|s| s.name == name).cloned());
        let Some(spec) = spec else {
            return Some(format!(
                "Kernel “{name}” is unavailable on this machine. Select an installed kernel to run this document; its remembered choice has not been changed."
            ));
        };
        let script_language = self.notebook.with_untracked(|n| {
            n.as_ref()
                .filter(|n| n.format == notebook::Format::Script)
                .and_then(|n| n.language.clone())
        });
        if script_language.is_some_and(|l| !spec.language.eq_ignore_ascii_case(&l)) {
            return Some(format!(
                "Kernel “{name}” cannot run this script's language. Select a matching kernel."
            ));
        }
        None
    }

    /// The kernel list's choice for the open document: remembered for it,
    /// and its running kernel (if another) stopped, so the next run starts
    /// the new one.
    pub fn choose_kernel(&self, name: String) {
        let Some(nb) = self.notebook.get_untracked() else {
            return;
        };
        if !nb.can_run() {
            return;
        }
        if let Some(reason) = self.kernel_unavailable(&name) {
            self.notice.problem(reason);
            return;
        }
        let before = untracked(|| self.document_kernel());
        self.remember_kernel(&nb.path, &name);
        if before.as_deref() == Some(name.as_str()) && self.live_kernel.get_untracked().is_none() {
            return;
        }
        self.live_kernel.set(None);
        let old = match self.session.get_untracked() {
            Session::Ready(id) => Some(id),
            _ => None,
        };
        batch(|| {
            self.session.set(Session::None);
            self.waiting.set(Vec::new());
        });
        if let (Some(old), Some(daemon)) = (old, self.daemon()) {
            let stopped = daemon.call::<Value>(Call::Shutdown { session: old });
            self.task(async move {
                let _ = stopped.await;
            });
        }
    }

    /// A cell's (or the script's) text as its editor last reported it.
    pub fn source_text(&self, id: &str) -> Option<String> {
        self.inner.sources.borrow().get(id).cloned()
    }

    /// The open document's path, when it is `path` and holds what was
    /// last read or saved from disk (`agents::take_out`: else the disk is
    /// newer, as after an agent wrote the file itself).
    pub(crate) fn open_and_current(&self, path: &str, disk_mtime_ms: i64) -> bool {
        self.notebook
            .with_untracked(|nb| nb.as_ref().is_some_and(|nb| nb.path == path))
            && self.inner.mtime_ms.get() >= disk_mtime_ms
    }

    /// Puts back cells of the open document (taking an agent's turns out),
    /// as an agent's own cell edit changes them; the caller saves.
    pub(crate) fn set_cells(&self, path: &str, cells: &[(String, String)]) -> bool {
        let Some(mut nb) = self.notebook.get_untracked().filter(|nb| nb.path == path) else {
            return false;
        };
        let mut texts = Vec::new();
        for (id, text) in cells {
            let Some(cell) = nb.cells.iter_mut().find(|cell| &cell.id == id) else {
                return false;
            };
            let now = self.source_text(id);
            cell.source = kept(now.as_ref().unwrap_or(&cell.source), text, None);
            texts.push((id, cell.source.clone()));
        }
        // Unsaved edits in the other cells stay, as `make_edit` keeps them.
        for cell in nb.cells.iter_mut() {
            if !cells.iter().any(|(id, _)| id == &cell.id)
                && let Some(text) = self.source_text(&cell.id)
            {
                cell.source = text;
            }
        }
        self.cells_changed(nb);
        for (id, text) in texts {
            self.edited(id, &text);
        }
        true
    }

    /// The file at `path` was written with `text` behind the open
    /// document's back: when the document already holds that text, later
    /// saves start from the new modification time instead of refusing.
    pub(crate) fn caught_up(&self, path: &str, text: &str, mtime_ms: i64) {
        if self
            .edit_now()
            .is_some_and(|edit| edit.path == path && edit.text == text)
        {
            self.inner.mtime_ms.set(mtime_ms);
        }
    }

    /// Counts the documents shown: it changes when another (or the same
    /// one again) is shown, so work started for one stops touching the next.
    pub(crate) fn document_load(&self) -> u64 {
        self.inner.document_load.get()
    }

    /// The open document's modification time as last read or saved: what
    /// a save expects to find on disk.
    pub(crate) fn disk_mtime(&self) -> i64 {
        self.inner.mtime_ms.get()
    }

    /// Later saves expect the file on disk to have been modified at
    /// `mtime_ms` (Keep Mine and Save Over, `crate::on_disk`).
    pub(crate) fn set_disk_mtime(&self, mtime_ms: i64) {
        self.inner.mtime_ms.set(mtime_ms);
    }

    /// The cells' text as last read or saved.
    pub(crate) fn saved_texts(&self) -> Vec<String> {
        self.inner.saved.borrow().clone()
    }

    /// The open document's text as last read or saved, its first cell's
    /// (a script or text file has one).
    pub(crate) fn saved_text(&self) -> Option<String> {
        self.inner.saved.borrow().first().cloned()
    }

    /// The open document now holds `nb`, read from disk at `mtime_ms`: what
    /// later saves start from and compare with, so it is not unsaved. The
    /// caller puts its text in the editor.
    pub(crate) fn took_up(&self, nb: Notebook, mtime_ms: i64) {
        self.read_from_disk(&nb, mtime_ms);
        batch(|| {
            self.notebook.set(Some(nb));
            self.dirty.set(false);
        });
    }

    fn read_from_disk(&self, nb: &Notebook, mtime_ms: i64) {
        let texts: Vec<String> = nb.cells.iter().map(|c| c.source.clone()).collect();
        {
            let mut sources = self.inner.sources.borrow_mut();
            for cell in &nb.cells {
                sources.insert(cell.id.clone(), cell.source.clone());
            }
        }
        *self.inner.saved.borrow_mut() = texts;
        self.inner.mtime_ms.set(mtime_ms);
    }

    /// The open document's file on disk holds `texts`, one for each of its
    /// cells (Keep Mine, `crate::on_disk`): its edits are unsaved against
    /// that.
    pub(crate) fn saved_as(&self, texts: Vec<String>) {
        *self.inner.saved.borrow_mut() = texts;
        let dirty = self.current_sources() != *self.inner.saved.borrow();
        self.dirty.set(dirty);
    }

    /// The open document's file is gone from disk and its text is kept
    /// (Keep, `crate::on_disk`): nothing on disk holds it, so it is
    /// unsaved until a save writes it again.
    pub(crate) fn kept_without_file(&self) {
        self.inner.saved.borrow_mut().clear();
        self.dirty.set(true);
    }

    /// The editor of `cell` holds `text`: its text is that with the line
    /// ends of the file, which the editor doesn't hold (`line_ends`).
    pub(crate) fn typed(&self, cell: &str, text: &str) {
        let now = {
            let sources = self.inner.sources.borrow();
            let before = sources.get(cell).map_or("", String::as_str);
            let saved = self.inner.saved.borrow();
            self.notebook.with_untracked(|nb| {
                let cells = nb.as_ref().filter(|nb| !nb.single_editor());
                let read = match cells {
                    Some(nb) => nb.text_read(cell),
                    None => saved.first().map(String::as_str),
                };
                kept(before, text, read)
            })
        };
        self.edited(cell, &now);
    }

    /// The text of `cell` of the open document now, as its editor holds it.
    pub(crate) fn text_shown(&self, cell: &notebook::Cell) -> String {
        let sources = self.inner.sources.borrow();
        shown(sources.get(&cell.id).unwrap_or(&cell.source)).into_owned()
    }

    /// The text of a cell changed, its line ends as the file has them.
    pub fn edited(&self, cell: &str, text: &str) {
        self.inner
            .sources
            .borrow_mut()
            .insert(cell.to_string(), text.to_string());
        let dirty = self.current_sources() != *self.inner.saved.borrow();
        if dirty != self.dirty.get_untracked() {
            self.dirty.set(dirty);
        }
    }

    /// The current text of one cell.
    pub(crate) fn cell_source(&self, id: &str) -> Option<String> {
        self.inner.sources.borrow().get(id).cloned()
    }

    /// The code a run of `id` sends: a Quarto page's chunk, which has no
    /// editor of its own (`crate::quarto_page`).
    pub(crate) fn set_run_code(&self, id: &str, code: &str) {
        self.inner
            .sources
            .borrow_mut()
            .insert(id.to_string(), code.to_string());
    }

    /// Cells' ids changed (`(old, new)` pairs; a Quarto page's unlabelled
    /// chunk moved, which changes its `chunk-<n>`): their runs, the runs
    /// still under way and waiting ones, and their code, move to the new
    /// ids together, so two ids can swap.
    pub(crate) fn rename_cells(&self, renames: &[(String, String)]) {
        let map: HashMap<&str, &str> = renames
            .iter()
            .filter(|(old, new)| old != new)
            .map(|(old, new)| (old.as_str(), new.as_str()))
            .collect();
        if map.is_empty() {
            return;
        }
        let shown: HashSet<String> = self
            .cell_runs
            .with_untracked(|r| r.keys().cloned().collect());
        let moved = |all: &mut HashMap<String, RunView>| {
            let taken: Vec<(&str, RunView)> = map
                .iter()
                .filter_map(|(old, new)| all.remove(*old).map(|v| (*new, v)))
                .collect();
            for (new, view) in taken {
                all.insert(new.to_string(), view);
            }
        };
        self.cell_runs.update(|runs| moved(runs));
        self.stored
            .update(|stored| stored.rename(&map, |id| shown.contains(id)));
        let path = self
            .notebook
            .with_untracked(|nb| nb.as_ref().map(|nb| nb.path.clone()));
        if let Some(path) = &path {
            self.agents.cell_ai.rename(path, &map);
            self.agents.chips_moved(self, path, &map);
        }
        crate::missing_packages::cells_renamed(self, &map);
        if let Some(file) = self.open_file.get_untracked() {
            self.guide.captions.rename(&file, &map);
        }
        let lit = self.lit_cell.get_untracked();
        if let Some(new) = lit.and_then(|id| map.get(id.as_str()).copied()) {
            self.lit_cell.set(Some(new.to_string()));
        }
        for sent in self.inner.sent.borrow_mut().values_mut() {
            if let Some(new) = map.get(sent.now.as_str())
                && Some(&sent.file) == path.as_ref()
            {
                sent.now = new.to_string();
            }
        }
        for run in self.inner.runs.borrow_mut().values_mut() {
            if let Some(new) = run.cell.as_deref().and_then(|c| map.get(c)) {
                run.cell = Some(new.to_string());
            }
        }
        if self
            .waiting
            .with_untracked(|w| w.iter().any(|q| map.contains_key(q.cell.as_str())))
        {
            self.waiting.update(|w| {
                for queued in w.iter_mut() {
                    if let Some(new) = map.get(queued.cell.as_str()) {
                        queued.cell = new.to_string();
                    }
                }
            });
        }
        let mut sources = self.inner.sources.borrow_mut();
        let taken: Vec<(&str, String)> = map
            .iter()
            .filter_map(|(old, new)| sources.remove(*old).map(|s| (*new, s)))
            .collect();
        for (new, code) in taken {
            sources.insert(new.to_string(), code);
        }
    }

    /// Shows the open document in another shape (a Quarto document as one
    /// page, or as cells), its text, unsaved edits and runs kept: what was
    /// last saved is read in the new shape, so it is unsaved only if it was.
    pub(crate) fn reshape(&self, nb: Notebook) {
        let saved_so = self.swap_shape();
        let saved_text = self.notebook.with_untracked(|old| {
            old.as_ref()
                .and_then(|old| old.render(&self.inner.saved.borrow()).ok())
        });
        let sources: Vec<String> = nb.cells.iter().map(|c| c.source.clone()).collect();
        let mut saved = saved_so
            .or_else(|| {
                let text = saved_text?;
                if nb.single_editor() {
                    return Some(vec![text]);
                }
                let again = notebook::parse_as(&nb.path, &text, nb.format).ok()?;
                let ids = |n: &Notebook| n.cells.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
                (ids(&again) == ids(&nb))
                    .then(|| again.cells.iter().map(|c| c.source.clone()).collect())
            })
            .unwrap_or_default();
        {
            let mut all = self.inner.sources.borrow_mut();
            for cell in &nb.cells {
                all.insert(cell.id.clone(), cell.source.clone());
            }
        }
        // As it was: a change outside every cell (a chunk's options) shows
        // in no cell's text, and must not count as saved.
        let dirty = self.dirty.get_untracked();
        if dirty == (sources == saved) {
            saved = if dirty { Vec::new() } else { sources };
        }
        *self.inner.saved.borrow_mut() = saved;
        batch(|| {
            self.focused_cell.set(None);
            self.notebook.set(Some(nb));
        });
    }

    /// Each cell's text now, in the notebook's order.
    fn current_sources(&self) -> Vec<String> {
        let sources = self.inner.sources.borrow();
        self.notebook.with_untracked(|nb| {
            nb.as_ref()
                .map(|nb| {
                    nb.cells
                        .iter()
                        .map(|c| {
                            sources
                                .get(&c.id)
                                .cloned()
                                .unwrap_or_else(|| c.source.clone())
                        })
                        .collect()
                })
                .unwrap_or_default()
        })
    }

    /// File → Save (⌘S): the open document written with its cells' text
    /// (`app/src/workbench/tabs.rs` `save_file`). A linked data file asks
    /// first (`crate::linked_save`).
    pub fn save(&self) {
        self.save_then(|_| {});
    }

    /// Saves, then calls `done` with whether it was written. A save the
    /// person asked for: a linked data file asks first, and `done` waits
    /// for the answer.
    pub fn save_then(&self, done: impl FnOnce(bool) + 'static) {
        self.save_asking(move |saved| done(saved == Saved::Written));
    }

    /// [`Self::save_then`], telling the linked file's card's answer
    /// ([`Saved::Kept`]) apart from a save that failed.
    pub fn save_asking(&self, done: impl FnOnce(Saved) + 'static) {
        self.save_with(true, Box::new(done));
    }

    /// A save Sandhill makes by itself (an agent's edit, the cell AI's
    /// undo): a linked data file is never asked about and its
    /// edit stays unsaved (Juanjose, 2026-12-05). `done` hears whether it
    /// was written.
    pub fn autosave_then(&self, done: impl FnOnce(bool) + 'static) {
        self.save_with(false, Box::new(move |saved| done(saved == Saved::Written)));
    }

    pub fn autosave(&self) {
        self.autosave_then(|_| {});
    }

    /// The open document's save: asked about first when `asks` and it is a
    /// linked data file.
    fn save_with(&self, asks: bool, done: Box<dyn FnOnce(Saved)>) {
        // One save at a time, and none while the linked file's card waits
        // for its answer.
        if self.saving.get_untracked() || self.linked.asking() {
            return done(Saved::Failed);
        }
        let Some(edit) = self.edit_now() else {
            return done(Saved::Failed);
        };
        let expected_mtime_ms = Some(edit.mtime_ms);
        let write = match edit.nb.format {
            notebook::Format::Ipynb => Call::WriteNotebook {
                path: edit.path.clone(),
                text: edit.text.clone(),
                expected_mtime_ms,
            },
            _ => Call::WriteFile {
                path: edit.path.clone(),
                text: edit.text.clone(),
                expected_mtime_ms,
                base64: false,
                create: false,
            },
        };
        self.write_edit(write, edit, asks, done);
    }

    /// The open document as a save writes it now, from its cells' text and
    /// the modification time it was last read or saved at; `None` with no
    /// connection or document, or when it can't be written out (said).
    fn edit_now(&self) -> Option<Edit> {
        self.daemon()?;
        let nb = self.notebook.get_untracked()?;
        self.page.reread(self);
        let sources = self.current_sources();
        let text = match nb.render(&sources) {
            Ok(text) => text,
            Err(err) => {
                self.notice.problem(format!("Saving failed: {err:#}"));
                return None;
            }
        };
        Some(Edit {
            path: nb.path.clone(),
            ai: self.changes_to_keep(&nb, &text),
            text,
            sources,
            mtime_ms: self.inner.mtime_ms.get(),
            page: self.page.written(self),
            nb,
        })
    }

    /// Save Original on the linked file's card: the document at `path`, as
    /// it is now, written to `original`, the file the card named, through
    /// the link, which stays. The modification time is still the one from
    /// when it was opened or last saved: nothing was written since.
    pub(crate) fn write_linked(&self, path: &str, original: String, done: Box<dyn FnOnce(Saved)>) {
        let Some(edit) = self.edit_now().filter(|edit| edit.path == path) else {
            return done(Saved::Failed);
        };
        let format = match edit.nb.format {
            notebook::Format::Ipynb => sandhill_proto::LinkedFileFormat::Notebook,
            _ => sandhill_proto::LinkedFileFormat::Text,
        };
        let write = Call::WriteLinkedFile {
            path: edit.path.clone(),
            original,
            text: edit.text.clone(),
            expected_mtime_ms: edit.mtime_ms,
            format,
        };
        self.write_edit(write, edit, false, done);
    }

    /// Sends `write` for `edit` and settles what the daemon says. Written,
    /// the edit counts as saved; refused because the file is linked, the
    /// card asks when `asks` (and `done` waits for it); a file changed on
    /// disk, or a link moved since the card showed, says so. Anything not
    /// written stays unsaved.
    fn write_edit(&self, write: Call, mut edit: Edit, asks: bool, done: Box<dyn FnOnce(Saved)>) {
        let Some(daemon) = self.daemon() else {
            // An unsaved tab kept as the connection went.
            if asks {
                self.notice
                    .problem("Not saved: the device isn’t connected. Connect, then save.");
            }
            return done(Saved::Failed);
        };
        self.saving.set(true);
        let written =
            daemon.call_in_project::<sandhill_proto::FileWritten>(self.project_path(), write);
        let wb = self.clone();
        self.task(async move {
            let written = written.await;
            wb.saving.set(false);
            let still_open = wb
                .notebook
                .with_untracked(|n| n.as_ref().is_some_and(|n| n.path == edit.path));
            let err = match written {
                Ok(written) => {
                    let (path, page) = (edit.path.clone(), edit.page.take());
                    let ai = edit.ai.take();
                    if still_open {
                        wb.saved(written, edit);
                    } else {
                        wb.saved_in_tab(written, edit);
                    }
                    if let Some(page) = page {
                        wb.page_saved(&path, &page);
                    }
                    if let Some(ai) = ai {
                        wb.keep_changes(&path, &ai);
                    }
                    return done(Saved::Written);
                }
                Err(err) => err,
            };
            if let Some(original) = crate::linked_save::refused_original(&err) {
                match wb.open_file.get_untracked() {
                    Some(file) if asks && still_open => {
                        wb.linked.ask(file, original, edit.path, done)
                    }
                    _ => done(Saved::Failed),
                }
            } else if format!("{err:#}").contains(sandhill_proto::CONFLICT_ERROR) {
                // Asked in the line over the document; a save Sandhill makes
                // by itself says so as before.
                if asks && still_open && crate::on_disk::follows(&edit.nb) {
                    wb.on_disk
                        .set(Some((wb.document_load(), crate::on_disk::OnDisk::SaveOver)));
                    // Asked where it is seen, not behind a history or the
                    // Guide.
                    if let Some(rel) = wb.open_file.get_untracked() {
                        crate::window::show_file(&wb, rel);
                    }
                } else {
                    wb.notice.problem(
                        "Not saved: the file changed on disk. Reopen it to see the change.",
                    );
                }
                done(Saved::Failed);
            } else {
                wb.notice.problem(format!("Saving failed: {err:#}"));
                done(Saved::Failed);
            }
        });
    }

    /// `edit` was written: what is on disk now is what later saves start
    /// from, and the document is unsaved only if it changed since.
    fn saved(&self, written: sandhill_proto::FileWritten, edit: Edit) {
        self.inner.mtime_ms.set(written.mtime_ms);
        let (sources, read) = self.read_as_written(edit);
        *self.inner.saved.borrow_mut() = sources;
        if let Some(again) = read {
            self.notebook.set(Some(again));
        }
        let dirty = self.current_sources() != *self.inner.saved.borrow();
        self.dirty.set(dirty);
    }

    /// `edit` was written after its document went back into its tab,
    /// another shown (⌘S, then another tab before the answer came), as
    /// [`Self::saved`] for the shown one: its tab is unsaved only if it
    /// changed since, and its next save starts from what is on disk now.
    /// Before, the answer was dropped: the tab stayed marked unsaved though
    /// written, and closing the project or quitting asked to save it again
    /// (2026-12-21).
    fn saved_in_tab(&self, written: sandhill_proto::FileWritten, edit: Edit) {
        let path = edit.path.clone();
        let in_tab = |p: &Parked| p.notebook.as_ref().is_some_and(|n| n.path == path);
        if !self.inner.parked.borrow().values().any(in_tab) {
            // Closed meanwhile: nothing keeps it.
            return;
        }
        let (sources, read) = self.read_as_written(edit);
        let mut parked = self.inner.parked.borrow_mut();
        let Some((rel, doc)) = parked.iter_mut().find(|(_, p)| in_tab(p)) else {
            return;
        };
        doc.mtime_ms = written.mtime_ms;
        doc.saved = sources;
        if let Some(again) = read {
            doc.notebook = Some(again);
        }
        doc.dirty = doc.current_sources() != doc.saved;
        let (rel, dirty) = (rel.clone(), doc.dirty);
        drop(parked);
        if !dirty {
            self.parked_dirty.update(|d| {
                d.remove(&rel);
            });
        }
    }

    /// What a written `edit` leaves: its cells' text as saved, and the
    /// document read back from what was written when later saves start
    /// from that (a notebook's cells, a Quarto document's chunks moved with
    /// the text around them); `None` where the document as it is stays.
    fn read_as_written(&self, edit: Edit) -> (Vec<String>, Option<Notebook>) {
        let Edit {
            path,
            text,
            sources,
            nb,
            ..
        } = edit;
        let ids = |n: &notebook::Notebook| n.cells.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        let read = match notebook::parse_as(&path, &text, nb.format) {
            // A Quarto page is its text, written as it is: it
            // stays as it is.
            _ if nb.quarto_source() => None,
            Ok(mut again) if ids(&again) == ids(&nb) => {
                again.language = nb.language.clone();
                Some(again)
            }
            // Quarto prose is named by where it starts, which
            // moves as the code above it grows: the notebook as
            // read still renders the right text, so it stays.
            Ok(_) if nb.can_add_cells() => None,
            _ => {
                self.notice
                    .problem("Saved. The cells changed shape; reopen the file to edit further.");
                None
            }
        };
        (sources, read)
    }

    /// The project's running kernels on its device (today's
    /// `project_kernels`): the open document's, the Console's, and any
    /// other the Kernels pane last listed.
    fn project_kernels(&self) -> Vec<ProjectKernel> {
        let Some(project) = self.project_path() else {
            return Vec::new();
        };
        let mut kernels: Vec<ProjectKernel> = Vec::new();
        let mut add = |id: String, own: bool, used: bool| {
            if let Some(known) = kernels.iter_mut().find(|k| k.id == id) {
                known.own |= own;
                known.used |= used;
            } else {
                kernels.push(ProjectKernel { id, own, used });
            }
        };
        for s in self.bottom.console.live_sessions() {
            add(s.id, s.guide, s.used);
        }
        self.kernels_pane.sessions.with_untracked(|sessions| {
            for s in sessions.iter().filter(|s| {
                s.status != sandhill_proto::SessionStatus::Ended
                    && s.project.as_deref() == Some(project.as_str())
            }) {
                add(s.id.clone(), s.guide, s.used);
            }
        });
        if let Session::Ready(id) = self.session.get_untracked() {
            add(id, false, false);
        }
        for id in self.parked_sessions() {
            add(id, false, false);
        }
        kernels
    }

    /// The kernels that go on once the project has closed
    /// (`sandhill_proto::Call::CloseProject`).
    pub fn kernels_that_stay(&self) -> Vec<String> {
        self.project_kernels()
            .into_iter()
            .filter(ProjectKernel::stays)
            .map(|k| k.id)
            .collect()
    }

    /// What closing the project would leave running, stop or save.
    pub fn closing(&self) -> crate::shell::rules::Closing {
        let mut kernels = self.project_kernels();
        kernels.retain(ProjectKernel::stays);
        crate::shell::rules::Closing {
            unsaved: self.unsaved_tabs().len(),
            runs: untracked(|| Some(self.quick_at_work()?.closing(&self.closing_name()))),
            kernels: kernels.len(),
            own_stays: kernels.iter().any(|k| k.own),
            scratch: self
                .with_quick_untracked(|q| q.card.scratch)
                .unwrap_or(false),
        }
    }

    pub fn run_all(&self) {
        if !self.can_run_code() {
            return;
        }
        let Some(notebook) = self.notebook.get_untracked() else {
            self.notice
                .notice("Wait for the notebook to open before running its cells.");
            return;
        };
        crate::quick::guided::ai_work::notebook_run_all(self);
        let code = |cell: &&notebook::Cell| cell.kind == notebook::CellKind::Code;
        for (i, cell) in notebook.cells.iter().filter(code).enumerate() {
            self.run_in_turn(cell.id.clone(), i > 0);
        }
    }

    /// Runs a code cell, starting the notebook's kernel first if need be.
    pub fn run_cell(&self, cell: String) {
        self.run_in_turn(cell, false);
    }

    /// The same, `behind` another cell of the same press.
    pub(crate) fn run_in_turn(&self, cell: String, behind: bool) {
        self.run(Queued {
            behind,
            ..Queued::new(cell)
        });
    }

    /// Runs some lines of a Quarto page's chunk, as [`Self::run_cell`].
    pub(crate) fn run_lines(&self, lines: ChunkLines) {
        self.run(Queued {
            lines: Some(lines.clone()),
            ..Queued::new(lines.id)
        });
    }

    fn run(&self, queued: Queued) {
        self.layout.reveal_middle();
        if !self.can_run_code() {
            return;
        }
        match self.session.get_untracked() {
            Session::Ready(session) => {
                // Running a document moves the Console to its kernel, as
                // starting one does (today's `bind_console_document`).
                self.bottom.console.follow_document(self, session.clone());
                self.execute(session, queued)
            }
            Session::Starting => self.waiting.update(|w| w.push(queued)),
            Session::None | Session::Failed(_) => {
                self.waiting.update(|w| w.push(queued));
                self.start_session();
            }
        }
    }

    fn can_run_code(&self) -> bool {
        match self.link.get_untracked() {
            Link::Connecting => {
                self.notice
                    .notice("Sandhill is reconnecting. Run the cell again once it is connected.");
                return false;
            }
            Link::Failed(_) => {
                self.notice.problem(
                    "Sandhill is disconnected. Connect to the device before running code.",
                );
                return false;
            }
            Link::Ready => {}
        }
        if !self.trusted() {
            // In Restricted Mode nothing starts: it says so (today's
            // `held_back`); the title bar's chip asks again.
            self.notice
                .notice(crate::window::restricted_text("run code"));
            return false;
        }
        true
    }

    /// Runs `code` from the open script in its kernel, starting it if
    /// needed (the Console follows it): journaled under the script and its
    /// next slot, as today's `send_script_run`, so it shows in the Console.
    pub fn run_script_code(&self, code: String) {
        const SCRIPT_SLOTS: usize = 100;
        let n = self.inner.next_slot.get();
        self.inner.next_slot.set((n + 1) % SCRIPT_SLOTS);
        let slot = format!("console-{n}");
        self.inner.sources.borrow_mut().insert(slot.clone(), code);
        self.bottom.tab.set(crate::layout::ConsoleTab::Console);
        self.run_cell(slot);
    }

    /// Starts the notebook's kernel (`StartSession`) and subscribes to it
    /// before anything runs, so no output is missed.
    fn start_session(&self) {
        let (Some(daemon), Some(nb), Some(project)) = (
            self.daemon(),
            self.notebook.get_untracked(),
            self.project_path(),
        ) else {
            return;
        };
        let Some(kernel) = untracked(|| self.document_kernel()) else {
            self.session
                .set(Session::Failed("No R or Python kernel is installed".into()));
            self.waiting.set(Vec::new());
            return;
        };
        if let Some(reason) = self.kernel_unavailable(&kernel) {
            self.session.set(Session::Failed(reason));
            self.waiting.set(Vec::new());
            return;
        }
        // Where documents run: their own folder, or the project's when its
        // settings say so.
        let cwd = if self.setup.with_untracked(|s| {
            s.as_ref()
                .is_some_and(|s| s.settings.documents == sandhill_proto::DocumentsRunIn::Project)
        }) {
            project.clone()
        } else {
            nb.folder().to_string()
        };
        self.session.set(Session::Starting);
        let wb = self.clone();
        let rel = self.open_file.get_untracked();
        self.task(async move {
            let started = daemon
                .call::<SessionInfo>(Call::StartSession {
                    kernel,
                    cwd: Some(cwd),
                    project: Some(project),
                })
                .await;
            // A failed start is the document's that asked, shown or parked
            // by now; its queued cells are dropped.
            let failed = |wb: &Workbench, reason: String| {
                if wb.open_file.get_untracked() == rel {
                    wb.session.set(Session::Failed(reason));
                    wb.waiting.set(Vec::new());
                } else if let Some(doc) = rel.as_ref().and_then(|r| {
                    wb.inner
                        .parked
                        .borrow_mut()
                        .remove(r)
                        .map(|d| (r.clone(), d))
                }) {
                    let (r, mut doc) = doc;
                    doc.session = Session::Failed(reason);
                    doc.waiting.clear();
                    wb.inner.parked.borrow_mut().insert(r, doc);
                }
            };
            let info = match started {
                Ok(info) => info,
                Err(err) => {
                    failed(&wb, format!("{err:#}"));
                    return;
                }
            };
            match daemon
                .call::<Subscribed>(Call::Subscribe {
                    session: info.id.clone(),
                    since_seq: None,
                })
                .await
            {
                Ok(followed) => wb.saw(&info.id, followed.from_seq),
                Err(err) => {
                    failed(&wb, format!("{err:#}"));
                    return;
                }
            }
            if wb.open_file.get_untracked() != rel {
                // Its tab was left while it started: the kernel is the
                // parked document's, and the cells it queued run now, their
                // runs kept in its tab.
                let Some(r) = rel.clone() else {
                    return;
                };
                let queued = {
                    let mut parked = wb.inner.parked.borrow_mut();
                    match parked.get_mut(&r) {
                        Some(doc) => {
                            doc.session = Session::Ready(info.id.clone());
                            std::mem::take(&mut doc.waiting)
                        }
                        None => return,
                    }
                };
                for queued in queued {
                    wb.execute_parked(&r, info.id.clone(), queued);
                }
                return;
            }
            wb.session.set(Session::Ready(info.id.clone()));
            wb.bottom.console.follow_document(&wb, info.id.clone());
            // First: it can change the ids of those waiting.
            wb.settle_results();
            let waiting = wb.waiting.get_untracked();
            wb.waiting.set(Vec::new());
            for queued in waiting {
                wb.execute(info.id.clone(), queued);
            }
        });
    }

    fn execute(&self, session: String, queued: Queued) {
        self.settle_results();
        let Some(nb) = self.notebook.get_untracked() else {
            return;
        };
        let cell = queued.cell.clone();
        let sending = Sending::new(
            &nb,
            &self.inner.sources.borrow(),
            &cell,
            queued.lines.clone(),
        );
        crate::missing_packages::cell_ran(self, &cell);
        self.cell_runs.update(|r| {
            r.insert(cell.clone(), sending.view(&session));
        });
        self.stored.update(|stored| stored.ran(&cell));
        self.send_run(session, queued, nb.path, sending);
    }

    /// A cell queued in a parked tab, run once its kernel has started: its
    /// text and its run kept in the tab (shown as they are when it is
    /// picked again).
    fn execute_parked(&self, rel: &str, session: String, queued: Queued) {
        let cell = queued.cell.clone();
        let sending = {
            let mut parked = self.inner.parked.borrow_mut();
            parked.get_mut(rel).and_then(|doc| {
                let notebook = doc.notebook.as_ref()?;
                let path = notebook.path.clone();
                let sending = Sending::new(notebook, &doc.sources, &cell, queued.lines.clone());
                doc.cell_runs.insert(cell.clone(), sending.view(&session));
                doc.stored.ran(&cell);
                Some((path, sending))
            })
        };
        if let Some((path, sending)) = sending {
            self.send_run(session, queued, path, sending);
        }
    }

    /// The daemon found `session`'s kernel gone before it gave it `queued`,
    /// of the document in front: that starts the kernel again, as Run does
    /// for one known to be gone. Not after a cell of the same press that the
    /// kernel did take: it stopped at that one, whose results are missing.
    fn run_again(&self, session: &str, queued: Queued) -> bool {
        self.kernel_went(session);
        let gone = (self.session).with_untracked(|s| matches!(s, Session::Failed(_)));
        if queued.again || queued.behind && gone {
            return false;
        }
        self.cell_runs.update(|runs| {
            runs.remove(&queued.cell);
        });
        self.run(Queued {
            again: true,
            ..queued
        });
        true
    }

    /// Asks the daemon to run `sending` as `queued`'s cell of the document at
    /// `path`; the run is kept with that document, shown or parked by then,
    /// under the id the cell has by then.
    fn send_run(&self, session: String, queued: Queued, path: String, sending: Sending) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let cell = queued.cell.clone();
        let sent_view = sending.view(&session);
        let sent_to = session.clone();
        let reply = daemon.call_in_order::<RunStarted>(Call::Execute {
            session,
            code: sending.code,
            cell: Some(CellRef {
                file: path.clone(),
                cell_id: cell.clone(),
            }),
            quiet: false,
            by: None,
            quarto_text: sending.document,
            chunk_lines: sending.part.map(|part| part.lines),
        });
        let sent = self.inner.next_sent.get();
        self.inner.next_sent.set(sent + 1);
        let (file, now) = (path, cell.clone());
        (self.inner.sent.borrow_mut()).insert(sent, Sent { file, cell, now });
        let wb = self.clone();
        self.task(async move {
            let reply = reply.await;
            let sent = wb.inner.sent.borrow_mut().remove(&sent);
            let Some((path, cell)) = sent.map(|sent| (sent.file, sent.now)) else {
                return;
            };
            let started = |runs: &mut HashMap<String, RunEvents>, started: RunStarted| {
                let run = runs.entry(started.run.clone()).or_default();
                run.view.run = started.run;
                run.cell = Some(cell.clone());
                run.view.code = sent_view.code;
                run.view.part = sent_view.part;
                run.view.session = sent_view.session;
                run.view.clone()
            };
            let not_run = reply.as_ref().err().and_then(crate::quick::not_run);
            let failed = |err: anyhow::Error| RunView {
                outputs: vec![serde_json::json!({
                    "output_type": "error", "ename": "Error",
                    "evalue": not_run.clone().unwrap_or_else(|| format!("{err:#}")),
                    "traceback": []})],
                finished: true,
                status: Some("error".into()),
                ..RunView::default()
            };
            let shown = wb
                .notebook
                .with_untracked(|n| n.as_ref().is_some_and(|n| n.path == path));
            if shown {
                let queued = Queued {
                    cell: cell.clone(),
                    ..queued
                };
                if not_run.is_some() && wb.run_again(&sent_to, queued) {
                    return;
                }
                let view = match reply {
                    Ok(run) => started(&mut wb.inner.runs.borrow_mut(), run),
                    Err(err) => failed(err),
                };
                wb.cell_runs.update(|r| {
                    r.insert(cell.clone(), view);
                });
                return;
            }
            // Its tab was left: the run is the parked document's.
            let mut parked = wb.inner.parked.borrow_mut();
            let here = |doc: &&mut Parked| doc.notebook.as_ref().is_some_and(|n| n.path == path);
            if let Some(doc) = parked.values_mut().find(here) {
                let view = match reply {
                    Ok(run) => started(&mut doc.runs, run),
                    Err(err) => failed(err),
                };
                doc.cell_runs.insert(cell.clone(), view);
            }
        });
    }

    /// A session event. An output waits for [`Self::show_outputs`]; what
    /// else comes finds those before it shown.
    fn on_event(&self, mut event: sandhill_proto::Event) {
        if !crate::panes::bottom::console::is_output(&event.msg_type) {
            self.show_cell_outputs();
        }
        self.saw(&event.session, event.seq);
        self.bottom.session_event(self, &event);
        self.side.event(self, &event);
        crate::missing_packages::event(self, &event);
        // A running Python Guide step's progress, for its footer.
        self.guided_progress(&event);
        // The Guide's R or Python stopped (`quick::guided::stopped`).
        self.guided_session_ended(&event);
        self.name_cell_now(&mut event);
        let mine =
            matches!(self.session.get_untracked(), Session::Ready(ref s) if *s == event.session);
        if !mine {
            // A parked document's kernel: its outputs go on gathering in
            // its tab, so they show as they are when it is picked again.
            let mut parked = self.inner.parked.borrow_mut();
            if let Some(doc) = parked
                .values_mut()
                .find(|d| matches!(&d.session, Session::Ready(s) if *s == event.session))
            {
                if event.msg_type == sandhill_proto::EVENT_SESSION_ENDED {
                    doc.session = Session::Failed("The kernel stopped".into());
                } else if let Some((cell, view)) = apply_event(&mut doc.runs, &event) {
                    doc.cell_runs.insert(cell, view);
                }
            }
            return;
        }
        if event.msg_type == sandhill_proto::EVENT_SESSION_ENDED {
            self.session
                .set(Session::Failed("The kernel stopped".into()));
            return;
        }
        tracing::debug!(
            target: "sandhill::events",
            "{} {} run={:?} keys={:?}",
            event.seq,
            event.msg_type,
            event.run,
            event.content.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>())
        );
        let finished_now = event.msg_type == sandhill_proto::EVENT_RUN_FINISHED;
        let applied = apply_event(&mut self.inner.runs.borrow_mut(), &event);
        if let Some((cell, view)) = applied {
            self.cell_runs.update(|r| {
                r.insert(cell.clone(), view.clone());
            });
            if finished_now {
                // Run All: a next-cell suggestion waits for the last cell.
                let more = self.waiting.with_untracked(|w| !w.is_empty())
                    || self
                        .cell_runs
                        .with_untracked(|r| r.iter().any(|(id, run)| *id != cell && !run.finished));
                crate::agents::cell_ai::run_finished(self, &cell, &view, more);
                crate::quick::guided::ai_work::notebook_finished(self, more);
            }
            if view.finished
                && let Some(summary) = self.latency()
            {
                tracing::info!(target: "sandhill::latency", "{summary}");
            }
        }
    }

    /// Shows the outputs that came since the last time, in the Console and
    /// under their cells: each run's built once, however many came.
    fn show_outputs(&self) {
        self.bottom.console.show_outputs(self);
        self.show_cell_outputs();
    }

    fn show_cell_outputs(&self) {
        for doc in self.inner.parked.borrow_mut().values_mut() {
            for (cell, view, _) in build_outputs(&mut doc.runs) {
                doc.cell_runs.insert(cell, view);
            }
        }
        let built = build_outputs(&mut self.inner.runs.borrow_mut());
        for (cell, view, images) in built {
            self.cell_runs.update(|r| {
                r.insert(cell, view.clone());
            });
            if images {
                self.fetch_run_pictures(&view.outputs);
            }
        }
    }

    /// A run can start before the daemon's answer to it is here, for a
    /// cell whose id has changed since it was sent.
    fn name_cell_now(&self, event: &mut sandhill_proto::Event) {
        if event.msg_type != sandhill_proto::EVENT_RUN_STARTED {
            return;
        }
        let sent = self.inner.sent.borrow();
        let cell = &mut event.content["cell"];
        let same = |sent: &&Sent| cell["file"] == *sent.file && cell["cell_id"] == *sent.cell;
        if let Some(sent) = sent.values().find(same) {
            cell["cell_id"] = sent.now.clone().into();
        }
    }

    /// Fetches the pictures and pages of every cell's outputs.
    fn fetch_pictures_for_notebook(&self) {
        let mut outputs: Vec<Value> = self
            .cell_runs
            .with_untracked(|r| r.values().flat_map(|v| v.outputs.clone()).collect());
        if let Some(nb) = self.notebook.get_untracked() {
            for cell in &nb.cells {
                if !self.cell_runs.with_untracked(|r| r.contains_key(&cell.id)) {
                    outputs.extend(cell.outputs.iter().cloned());
                }
            }
        }
        self.fetch_run_pictures(&outputs);
    }

    /// [`Self::fetch_pictures`] for the document's own results. A Quarto
    /// page reads the HTML of its web pages itself, each only while it is
    /// alive: megabytes each, and a long report has many.
    fn fetch_run_pictures(&self, outputs: &[Value]) {
        let page = |nb: &Option<Notebook>| nb.as_ref().is_some_and(Notebook::quarto_source);
        if !self.notebook.with_untracked(page) {
            return self.fetch_pictures(outputs);
        }
        let plots = outputs.iter().filter(|o| notebook::kept_page(o).is_none());
        self.fetch_pictures(&plots.cloned().collect::<Vec<_>>());
    }

    /// Makes `data:` URLs of the outputs' images and fetches pages kept as
    /// blobs (`GetBlob`, near the open notebook).
    pub(crate) fn fetch_pictures(&self, outputs: &[Value]) {
        for output in outputs {
            match notebook::show(output) {
                notebook::Shown::Plot { mime, value, .. } => {
                    let key = notebook::image_key(&value);
                    if self.pictures.with_untracked(|p| p.contains_key(&key)) {
                        continue;
                    }
                    self.pictures.update(|p| {
                        p.insert(key.clone(), Picture::Loading);
                    });
                    let wb = self.clone();
                    let daemon = self.daemon();
                    let near = self
                        .notebook
                        .with_untracked(|n| n.as_ref().map(|n| n.path.clone()));
                    self.task(async move {
                        let data = match value[BLOB_KEY].as_str() {
                            Some(hash) => match daemon {
                                Some(d) => d
                                    .call::<Blob>(Call::GetBlob {
                                        hash: hash.to_string(),
                                        near,
                                    })
                                    .await
                                    .map(|b| b.data),
                                None => Err(anyhow::anyhow!("not connected")),
                            },
                            None => Ok(notebook::multiline(&value)),
                        };
                        let picture = match data {
                            Ok(data) => Picture::Ready(
                                data_url(&mime, &data),
                                crate::plot_image::intrinsic_size(&mime, &data),
                            ),
                            Err(err) => Picture::Failed(format!("{err:#}")),
                        };
                        wb.pictures.update(|p| {
                            p.insert(key, picture);
                        });
                    });
                }
                notebook::Shown::Page(
                    page @ (notebook::Page::Blob(_)
                    | notebook::Page::PlotlyBlob(_)
                    | notebook::Page::File(_)),
                ) => {
                    let key = page_key(&page);
                    if self.pages.with_untracked(|p| p.contains_key(&key)) {
                        continue;
                    }
                    self.pages.update(|p| {
                        p.insert(key.clone(), Picture::Loading);
                    });
                    let wb = self.clone();
                    let daemon = self.daemon();
                    let near = self
                        .notebook
                        .with_untracked(|n| n.as_ref().map(|n| n.path.clone()));
                    self.task(async move {
                        let Some(d) = daemon else {
                            return;
                        };
                        let served_file = matches!(page, notebook::Page::File(_));
                        let got = page_source(&d, page, near).await;
                        if served_file && !wb.is_current_daemon(&d) {
                            return;
                        }
                        let page = match got {
                            Ok(v) => Picture::Ready(v, None),
                            Err(err) => Picture::Failed(format!("{err:#}")),
                        };
                        wb.pages.update(|p| {
                            p.insert(key, page);
                        });
                    });
                }
                _ => {}
            }
        }
    }
}

/// The full Quarto source, including any edits still in the editor.
fn quarto_run_text(notebook: &Notebook, sources: &HashMap<String, String>) -> Option<String> {
    if notebook.format != notebook::Format::Quarto {
        return None;
    }
    let current: Vec<_> = notebook
        .cells
        .iter()
        .map(|cell| sources.get(&cell.id).unwrap_or(&cell.source).clone())
        .collect();
    let text = notebook.render(&current).ok()?;
    Some(shown(&text).into_owned())
}

/// One kernel event added to the run it belongs to. For a start or an end,
/// the cell it ran for and its run as it now reads; an output waits for
/// [`build_outputs`].
fn apply_event(
    runs: &mut HashMap<String, RunEvents>,
    event: &sandhill_proto::Event,
) -> Option<(String, RunView)> {
    let run_id = event.run.clone()?;
    let run = runs.entry(run_id.clone()).or_default();
    run.view.run = run_id;
    match event.msg_type.as_str() {
        sandhill_proto::EVENT_RUN_STARTED => {
            run.view.started_ms = Some(event.ts_ms);
            run.view.session.clone_from(&event.session);
            if run.cell.is_none() {
                run.cell = event.content["cell"]["cell_id"]
                    .as_str()
                    .map(str::to_string);
            }
        }
        sandhill_proto::EVENT_RUN_FINISHED => {
            run.view.finished = true;
            run.view.finished_ms = Some(event.ts_ms);
            run.view.status = event.content["status"].as_str().map(str::to_string);
            run.view.execution_count = event.content["execution_count"].as_u64();
        }
        "status" | "execute_input" => return None,
        other => {
            let images = matches!(
                other,
                "display_data" | "execute_result" | "update_display_data"
            );
            run.events
                .insert(event.seq, (other.to_string(), event.content.clone()));
            *run.unbuilt.get_or_insert_default() |= images;
            return None;
        }
    }
    Some((run.cell.clone()?, run.view.clone()))
}

/// Builds the outputs of the runs that more came for, with the daemon's own
/// output rules (`OutputBuilder`): each cell, its run as it now reads, and
/// whether pictures came.
fn build_outputs(runs: &mut HashMap<String, RunEvents>) -> Vec<(String, RunView, bool)> {
    let mut built = Vec::new();
    for run in runs.values_mut() {
        let Some(images) = run.unbuilt.take() else {
            continue;
        };
        let mut builder = sandhill_daemon::outputs::OutputBuilder::new();
        for (msg_type, content) in run.events.values() {
            builder.push(msg_type, content);
        }
        run.view.outputs = builder.finish();
        if let Some(cell) = run.cell.clone() {
            built.push((cell, run.view.clone(), images));
        }
    }
    built
}

/// What shows a web page: its HTML, or its address. `near`: the document
/// it is in, beside which its results may be kept.
pub(crate) async fn page_source(
    daemon: &Daemon,
    page: notebook::Page,
    near: Option<String>,
) -> anyhow::Result<String> {
    let blob = |hash: String| daemon.call::<Blob>(Call::GetBlob { hash, near });
    match page {
        notebook::Page::Html(html) => Ok(html),
        notebook::Page::Url(address) => Ok(address),
        notebook::Page::Blob(hash) => blob(hash).await.map(|b| b.data),
        // A plotly figure kept as a blob, drawn by plotly.js in a page of
        // its own.
        notebook::Page::PlotlyBlob(hash) => {
            let figure: Value = serde_json::from_str(&blob(hash).await?.data)?;
            Ok(notebook::plotly_page(&figure))
        }
        // An HTML file (R's viewer), served by the daemon with the folder
        // it is in.
        notebook::Page::File(path) => {
            let served = daemon.serve_file(path).await?;
            Ok(format!("http://127.0.0.1:{}{}", served.port, served.path))
        }
    }
}

pub fn page_key(page: &notebook::Page) -> String {
    match page {
        notebook::Page::Blob(hash) => hash.clone(),
        notebook::Page::PlotlyBlob(hash) => format!("plotly:{hash}"),
        notebook::Page::File(path) => format!("file:{path}"),
        notebook::Page::Html(_) | notebook::Page::Url(_) => String::new(),
    }
}

/// A `data:` URL for an image value: base64 for bitmaps (whitespace taken
/// out, as Jupyter wraps it), the SVG text itself for SVG.
pub fn data_url(mime: &str, data: &str) -> String {
    if mime == "image/svg+xml" {
        const SVG: &percent_encoding::AsciiSet = &sandhill_daemon::url::URL_PATH
            .remove(b' ')
            .remove(b'!')
            .remove(b'$')
            .remove(b'\'')
            .remove(b'(')
            .remove(b')')
            .remove(b'*')
            .remove(b'+')
            .remove(b',')
            .remove(b';')
            .remove(b'=')
            .remove(b':')
            .remove(b'@')
            .remove(b'?');
        return format!(
            "data:image/svg+xml,{}",
            percent_encoding::utf8_percent_encode(data, SVG)
        );
    }
    let compact: String = data.chars().filter(|c| !c.is_whitespace()).collect();
    format!("data:{mime};base64,{compact}")
}

/// Folders first, then names in Finder's order: case-insensitive, with runs
/// of digits compared as numbers ("run2" before "run10").
pub fn sort_entries(entries: &mut [DirEntry]) {
    entries.sort_by(|a, b| {
        let dir = |e: &DirEntry| e.kind != EntryKind::Dir;
        dir(a).cmp(&dir(b)).then_with(|| natural(&a.name, &b.name))
    });
}

/// Names as Finder compares them: ignoring case, and "run2" before "run10".
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = a.peek().copied().filter(char::is_ascii_digit) {
                    na.push(c);
                    a.next();
                }
                let mut nb = String::new();
                while let Some(c) = b.peek().copied().filter(char::is_ascii_digit) {
                    nb.push(c);
                    b.next();
                }
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let o = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                let o = x.to_lowercase().cmp(y.to_lowercase());
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
                a.next();
                b.next();
            }
        }
    }
}

pub use sandhill_daemon::journal::now_ms;

/// The editor's tabs as kept in a project's state (`state["editor"]`):
/// each one's path in the project, in their order, and the one shown.
pub(crate) fn editor_state(tabs: &[String], shown: Option<&str>) -> Value {
    serde_json::json!({ "tabs": tabs, "shown": shown })
}

/// The tabs and the one shown, from [`editor_state`]'s value; nothing from
/// anything else.
pub(crate) fn saved_tabs(editor: &Value) -> (Vec<String>, Option<String>) {
    let tabs: Vec<String> = editor["tabs"]
        .as_array()
        .map(|all| {
            let mut tabs: Vec<String> = Vec::new();
            for t in all.iter().filter_map(Value::as_str) {
                if !t.is_empty() && !t.starts_with('/') && !tabs.iter().any(|x| x == t) {
                    tabs.push(t.to_string());
                }
            }
            tabs
        })
        .unwrap_or_default();
    let shown = editor["shown"]
        .as_str()
        .filter(|s| tabs.iter().any(|t| t == s))
        .map(str::to_string);
    (tabs, shown)
}

/// Whether the tab shown at the quit is shown again by itself as its
/// project opens: not a table (it asks how to open), a web page (it opens
/// in the Viewer) nor a file another app opens. Every tab comes back as a
/// name either way.
pub(crate) fn restorable(rel: &str) -> bool {
    notebook::format_of(rel) != Some(notebook::Format::Delimited)
        && !crate::panes::viewer::is_html(rel)
        && (crate::media::is_media(rel) || !notebook::is_binary(rel))
}

fn tab_for_path<'a>(
    tabs: &'a [String],
    rel: &str,
    local_root: Option<&std::path::Path>,
) -> Option<&'a String> {
    use std::os::unix::fs::MetadataExt;
    if let Some(tab) = tabs.iter().find(|tab| tab.as_str() == rel) {
        return Some(tab);
    }
    let root = local_root?;
    let folded = rel.to_lowercase();
    let mut candidates = tabs.iter().filter(|tab| tab.to_lowercase() == folded);
    let mut requested = None;
    candidates.find(|tab| {
        // A Mac volume can distinguish case. Compare file identities before
        // reusing a tab, and keep independently named links independent.
        let original =
            requested.get_or_insert_with(|| std::fs::symlink_metadata(root.join(rel)).ok());
        original.as_ref().is_some_and(|original| {
            std::fs::symlink_metadata(root.join(tab)).is_ok_and(|existing| {
                (existing.dev(), existing.ino()) == (original.dev(), original.ino())
            })
        })
    })
}

#[cfg(test)]
mod outputs_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn different_letter_case_reopens_the_same_file_tab() {
        let dir = tempfile::tempdir().unwrap();
        let original = "Results/TP53.ipynb";
        let alternate = "results/tp53.ipynb";
        std::fs::create_dir(dir.path().join("Results")).unwrap();
        std::fs::write(dir.path().join(original), "{}").unwrap();
        let tabs = vec![original.to_owned()];
        let expected = dir.path().join(alternate).is_file().then(|| &tabs[0]);
        assert_eq!(tab_for_path(&tabs, alternate, Some(dir.path())), expected);
        assert_eq!(tab_for_path(&tabs, alternate, None), None);
        if expected.is_none() {
            std::fs::create_dir(dir.path().join("results")).unwrap();
            std::fs::write(dir.path().join(alternate), "{}").unwrap();
            assert_eq!(tab_for_path(&tabs, alternate, Some(dir.path())), None);
        }
    }

    #[test]
    fn percent_encoding_svg_data_urls() {
        assert_eq!(
            data_url("image/svg+xml", "<ä +%Z&#!$'()*+,;=:@/?-._~\n>"),
            "data:image/svg+xml,%3C%C3%A4 +%25Z%26%23!$'()*+,;=:@/?-._~%0A%3E"
        );
        assert_eq!(data_url("image/png", "a+ \n="), "data:image/png;base64,a+=");
    }

    #[test]
    fn the_tabs_kept_come_back_in_order_with_the_one_shown() {
        let tabs: Vec<String> = ["analysis.R", "notes/readme.md", "plot.png"]
            .map(String::from)
            .to_vec();
        let kept = editor_state(&tabs, Some("notes/readme.md"));
        assert_eq!(
            saved_tabs(&kept),
            (tabs.clone(), Some("notes/readme.md".to_string()))
        );
        // Nothing shown, nothing kept, or something else entirely.
        assert_eq!(saved_tabs(&editor_state(&tabs, None)).1, None);
        assert_eq!(saved_tabs(&Value::Null), (Vec::new(), None));
        // An older state's absolute paths and repeats are left out, and a
        // shown one not among the tabs isn't shown.
        let odd = serde_json::json!({"tabs": ["/w/a/x.qmd", "a.R", "a.R"], "shown": "b.R"});
        assert_eq!(saved_tabs(&odd), (vec!["a.R".to_string()], None));
    }

    #[test]
    fn tables_web_pages_and_other_apps_files_arent_shown_by_themselves() {
        assert!(restorable("analysis.R"));
        assert!(restorable("report.qmd"));
        assert!(restorable("figures/plot.png"));
        assert!(!restorable("data/counts.csv"));
        assert!(!restorable("data/counts.tsv"));
        assert!(!restorable("report.html"));
        assert!(!restorable("slides.pptx"));
    }

    fn entry(name: &str, dir: bool) -> DirEntry {
        DirEntry {
            name: name.into(),
            kind: if dir { EntryKind::Dir } else { EntryKind::File },
            size: 0,
            mtime_ms: 0,
            git: false,
            sandhill: false,
        }
    }

    #[test]
    fn folders_come_first_then_names_in_finders_order() {
        let mut e = vec![
            entry("run10.txt", false),
            entry("b", true),
            entry("Run2.txt", false),
            entry("A", true),
        ];
        sort_entries(&mut e);
        let names: Vec<&str> = e.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["A", "b", "Run2.txt", "run10.txt"]);
    }

    #[test]
    fn durations_read_as_the_run_line_writes_them() {
        use crate::units::duration;
        assert_eq!(duration(400), "0.4s");
        assert_eq!(duration(12_300), "12s");
        assert_eq!(duration(12_600), "13s");
        assert_eq!(duration(185_000), "3m 05s");
    }
}
