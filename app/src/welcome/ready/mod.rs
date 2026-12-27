//! Start → R and Python (`app/src/welcome/start_screen/quick_tools.rs`,
//! its R and Python parts): whether R and Python are ready on the device
//! chosen at the top, where they come from, one card per environment, What
//! Sandhill Installed, installs that stopped part way, and Advanced
//! (`docs/decisions/window.md`, "R and Python", "A simpler R and Python
//! page"). Every change shows its plan and command first
//! (`install_confirm.rs`), then runs as a job (`install_job.rs`).
//!
//! - `cards.rs`: one card per environment, and its panels;
//! - `environment.rs`: the first-run setup and kits for Sandhill's own folder;
//! - `advanced.rs`: the where-from choice, sources, suggested tool,
//!   Bioconductor releases and Install Without Asking;
//! - `reviews.rs`: the setup, copy and environment reviews;
//! - `terminal_here.rs`: Open Terminal Here.
//!
//! Explore a Table and Start an Analysis use [`check`], [`not_ready`] and
//! the small pieces marked `pub(crate)`.

mod advanced;
mod cards;
mod environment;
mod omicverse;
mod reads_tools;
mod reviews;
mod terminal_here;

pub use environment::offer_first_setup;
pub(crate) use omicverse::{Answer, KITS_LINE, Tone, python_line};

use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;
use sandhill_proto::{
    Call, EnvActionPlan, FailureFix, InstallTool, InstalledKey, InterruptedInstall, NewRuntime,
    PYTHON_ENV_NAME, PYTHON_SETS, PYTHON_VERSIONS, PackageChange, PackagePlan, QuickCondaEnv,
    QuickInstalled, QuickInstalling, QuickReadiness, QuickTool, RWithoutIrkernel, RuntimePlan,
    TerminalInfo, python_env_name_ok,
};

use super::install_confirm::{self as review, Actions, Choice, Review};
use super::install_job::{self, Job};
use super::widgets::{self, Kind, Size, wp};
use super::{Link, Page, Welcome, folder_dialog, host_label, parent_of};
use crate::daemon::Daemon;
use crate::icons::icon;
use crate::look;

// ---- State -------------------------------------------------------------

/// Where a package review shows: under a "Ready for" row, in the open
/// card, or where a failed job was (Choose Another Source, Repair…).
#[derive(Clone, Debug, PartialEq, Eq)]
enum PackageRow {
    ReadyFor(&'static str),
    Card,
    Retry(Section),
}

/// What each package of the other enrichment choices is for (Juanjose,
/// 2026-11-21).
fn more_enrichment_purpose(name: &str) -> &'static str {
    match name {
        "fgsea" => "for GSEA and gene set files",
        "ggridges" => "for GSEA ridge plots",
        "gprofiler2" => "for g:Profiler",
        "geneset" => "for KEGG, Reactome and WikiPathways, and GO for GSEA",
        "msigdbr" => "for transcription factor targets (GTRD)",
        _ => "for other enrichment choices",
    }
}

fn more_single_cell_purpose(name: &str) -> &'static str {
    match name {
        "hdf5r" => "for .h5 matrices",
        "harmony" => "to correct for sample differences",
        "speckle" => "to test changes in cell type shares",
        "enrichit" => "for single-cell GSEA",
        _ => "for other single-cell choices",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RuntimeRow {
    CranR,
    BrewR,
    CondaR,
    Python,
    Miniforge,
    /// sandhill-omicverse's Make…, under its offer.
    Omicverse,
    /// Its Repair…, on its card's Check and Repair or under its row.
    OmicverseRepair,
    /// The scCODA add-on's Add scCODA…, on the pin's card.
    OmicverseScCoda,
}

/// The one review open on the page.
#[derive(Clone, Debug, PartialEq)]
enum QuickReview {
    Packages(PackageRow, Vec<String>, Vec<Review<PackagePlan>>),
    Runtime(RuntimeRow, Review<RuntimePlan>),
    Environment(Review<EnvActionPlan>),
    Kernel(Review<RWithoutIrkernel>),
}

/// Where to show a job's progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Cards,
    Environment,
    Record,
    /// An install that stopped part way, being finished or undone.
    Interrupted,
}

/// The new Python environment's choices, while its form is open; its name
/// is [`Ready::python_name`].
#[derive(Clone, Debug, PartialEq)]
struct PythonForm {
    /// Tells one opening of the form from the next.
    id: u64,
    version: &'static str,
    sets: Vec<&'static str>,
    tool: InstallTool,
    parent: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Install {
    section: Section,
    job: Job,
    notice: Option<String>,
}

/// A question asked in its row before something runs.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Confirm {
    Remove,
    Ipykernel(String),
    /// Finish an interrupted install, by its id.
    Finish(String),
    /// Undo an interrupted install, by its id.
    Undo(String),
    /// Which of an R's folders gets the packages of its earlier R.
    Reinstall(String),
}

/// A chosen path, from the system's chooser or a server's.
type Chosen = Pin<Box<dyn Future<Output = Option<String>>>>;

/// The page's state, kept while Welcome is open. Cheap to copy.
#[derive(Clone)]
pub struct Ready {
    /// The device whose R and Python are shown.
    host: Signal<String>,
    readiness: Signal<Option<Result<QuickReadiness, String>>>,
    checking: Signal<bool>,
    install: Signal<Option<Install>>,
    /// A job runs (it changes only when one starts or ends, unlike
    /// `install`, whose output grows).
    running: Memo<bool>,
    starting: Signal<Option<Section>>,
    install_error: Signal<Option<(Section, String)>>,
    notice: Signal<Option<(Section, String)>>,
    reviewing: Signal<Option<QuickReview>>,
    plan_id: Rc<Cell<u64>>,
    setting_prefs: Signal<bool>,
    prefs_error: Signal<Option<String>>,
    selected: Signal<HashSet<InstalledKey>>,
    record_open: Signal<bool>,
    /// What Sandhill Installed is to be opened and shown (On This
    /// Computer's button).
    show_record: Signal<bool>,
    record_ref: ElementRef,
    confirm: Signal<Option<Confirm>>,
    waiting: Rc<RefCell<VecDeque<PackageChange>>>,
    python_form: Signal<Option<PythonForm>>,
    python_name: Signal<String>,
    form_ids: Rc<Cell<u64>>,
    /// The locked folders are listed.
    show_locked: Signal<bool>,
    cards: cards::State,
    environment: environment::State,
    advanced: advanced::State,
    /// sandhill-omicverse and the guided analysis's Python, per device.
    omicverse: omicverse::State,
    /// sandhill-rnaseq and sandhill-nextflow, per device.
    reads_tools: reads_tools::State,
}

impl Default for Ready {
    fn default() -> Self {
        Self::new()
    }
}

impl Ready {
    pub fn new() -> Self {
        let install = signal(None::<Install>);
        Ready {
            host: signal(LOCAL.to_string()),
            readiness: signal(None),
            checking: signal(false),
            install,
            running: computed(move || {
                install.with(|i| i.as_ref().is_some_and(|i| i.job.finished.is_none()))
            }),
            starting: signal(None),
            install_error: signal(None),
            notice: signal(None),
            reviewing: signal(None),
            plan_id: Rc::default(),
            setting_prefs: signal(false),
            prefs_error: signal(None),
            selected: signal(HashSet::new()),
            record_open: signal(false),
            show_record: signal(false),
            record_ref: element_ref(),
            confirm: signal(None),
            waiting: Rc::default(),
            python_form: signal(None),
            python_name: signal(String::new()),
            form_ids: Rc::default(),
            show_locked: signal(false),
            cards: cards::State::new(),
            environment: environment::State::new(),
            advanced: advanced::State::new(),
            omicverse: omicverse::State::new(),
            reads_tools: reads_tools::State::new(),
        }
    }

    /// Something starts or runs (tracked).
    fn busy(&self) -> bool {
        self.starting.with(Option::is_some) || self.running.get()
    }

    fn busy_now(&self) -> bool {
        untracked(|| self.busy())
    }

    fn clear_review(&self) {
        batch(|| {
            self.reviewing.set(None);
            self.confirm.set(None);
            self.omicverse.review_all.set(false);
        });
        self.plan_id.set(self.plan_id.get() + 1);
    }

    /// Checks the device again the next time the page shows.
    pub fn forget_check(&self) {
        if !self.checking.get_untracked()
            && !self.busy_now()
            && !self.environment.switching.get_untracked()
        {
            batch(|| {
                self.readiness.set(None);
                self.cards.list.set(None);
            });
        }
    }

    /// The device whose R and Python were read last, and are shown.
    pub(crate) fn host_now(&self) -> String {
        self.host.get_untracked()
    }

    /// Shows `host`'s R and Python, letting go of what was read for the
    /// device shown before. Not while something runs or saves there.
    pub(crate) fn show_host(&self, host: &str) -> bool {
        if self.host.get_untracked() == host {
            return true;
        }
        if self.busy_now()
            || self.environment.switching.get_untracked()
            || self.setting_prefs.get_untracked()
        {
            return false;
        }
        batch(|| {
            self.host.set(host.to_owned());
            self.readiness.set(None);
            self.checking.set(false);
            self.install.set(None);
            self.install_error.set(None);
            self.notice.set(None);
            self.clear_review();
            self.prefs_error.set(None);
            self.selected.set(HashSet::new());
            self.record_open.set(false);
            self.python_form.set(None);
            self.show_locked.set(false);
            self.environment.leave_device();
            self.cards.leave_device();
            self.advanced.leave_device();
        });
        self.waiting.borrow_mut().clear();
        true
    }

    /// The readiness, when the check answered (tracked).
    fn found(&self) -> Option<QuickReadiness> {
        self.readiness
            .with(|r| r.as_ref().and_then(|r| r.as_ref().ok()).cloned())
    }

    fn found_now(&self) -> Option<QuickReadiness> {
        untracked(|| self.found())
    }
}

/// "Setting up Sandhill's own R and Python stopped part way on
/// 2026-11-21."
fn interrupted_line(stopped: &InterruptedInstall) -> String {
    if stopped.date.is_empty() {
        format!("{} stopped part way.", stopped.what)
    } else {
        format!("{} stopped part way on {}.", stopped.what, stopped.date)
    }
}

/// The R version line of the card.
fn r_line(readiness: &QuickReadiness) -> (bool, String) {
    match &readiness.r {
        Some(r) if r.new_enough => (true, format!("R {}", r.version)),
        Some(r) => (
            false,
            format!(
                "R {} is too old: exploring tables needs R 4.4 or newer.",
                if r.version.is_empty() {
                    "?"
                } else {
                    &r.version
                }
            ),
        ),
        None => (false, "R isn't installed on this Mac.".into()),
    }
}

/// Whether the readiness has everything Explore a Table's plots need.
fn ready_for_plots(readiness: &QuickReadiness) -> bool {
    r_line(readiness).0
        && readiness.kernel.is_some()
        && readiness
            .packages
            .iter()
            .all(|p| p.version.is_some() || p.tool != QuickTool::Plot)
}

/// A job or terminal being started, with its note.
type Starting = Pin<Box<dyn Future<Output = anyhow::Result<(TerminalInfo, Option<String>)>>>>;

thread_local! {
    /// The page's lasting work lives under this owner, not the drawing's
    /// or the button's: nsh ends a task with its owner, and the page
    /// redraws as the work's own signals change.
    static OWNER: Owner = nsh_core::element::create_root(|| ()).0;
}

/// Runs `task` for as long as the app.
pub(crate) fn lasting(task: impl std::future::Future<Output = ()> + 'static) {
    OWNER.with(|owner| {
        owner.run(|| {
            spawn(task);
        })
    });
}

// ---- What other pages use ------------------------------------------------

/// Starts reading this Mac's R and Python (shown on R and Python too) when
/// they haven't been read and aren't being read. Explore a Table and Start
/// an Analysis call it, untracked, as they show.
pub(crate) fn check(w: &Welcome) {
    let q = &w.ready;
    if !q.show_host(LOCAL) {
        return;
    }
    if q.readiness.with_untracked(Option::is_none) && !q.checking.get_untracked() {
        w.quick_check();
    }
}

/// Whether this Mac lacks something the plots need: R 4.4 or newer, its
/// kernel, or a plot package. Reactive; false until a check has answered.
/// Tables are explored on this computer, with its R.
pub(crate) fn not_ready(w: &Welcome) -> bool {
    let q = &w.ready;
    q.host.with(|h| h == LOCAL)
        && q.readiness
            .with(|r| matches!(r, Some(Ok(found)) if !ready_for_plots(found)))
}

/// What `host` has for a guided analysis in Python (tracked), once read
/// with [`Welcome::omicverse_check`]: Start an Analysis's language step
/// and the GEO study card's Work in row.
pub(crate) fn python_answer(w: &Welcome, host: &str) -> Option<Answer> {
    w.ready.omicverse.answer(host)
}

/// Whether R on `host` is ready for a single-cell analysis (tracked): R new
/// enough, its kernel and Seurat, scop and the rest; known only while R and
/// Python's last reading is that device's.
pub(crate) fn r_single_cell_ready(w: &Welcome, host: &str) -> bool {
    let q = &w.ready;
    q.host.with(|h| h == host)
        && q.readiness
            .with(|r| matches!(r, Some(Ok(found)) if omicverse::r_single_cell_ready(found)))
}

/// Explore a Table's "Open R and Python": this Mac's page, where tables are
/// explored, with the card of the R it uses opened.
pub(crate) fn show_explore_r(w: &Welcome) {
    w.ready.cards.focus_explore.set(true);
    w.show_page_on(Page::Ready, LOCAL);
}

/// Sandhill's Files' "What Sandhill Installed": R and Python for `host`,
/// with the record opened.
pub fn show_record(w: &Welcome, host: &str) {
    if !w.ready.show_host(host) {
        return;
    }
    w.ready.forget_check();
    w.ready.show_record.set(true);
    w.show_page_on(Page::Ready, host);
}

/// The sidebar's R and Python row: the device chosen in Welcome, read
/// again as it shows.
pub fn open(w: &Welcome) {
    w.ready.forget_check();
    w.show_page(Page::Ready);
}

// ---- Small drawing pieces --------------------------------------------------

/// The grey line under a settings row's name (`look::settings_detail`).
pub(crate) fn detail(s: impl Into<String>) -> Text {
    text(s.into())
        .text_size(move || px(look::small()))
        .text_color(wp().muted)
}

/// A settings row's name with its line under it (`look::settings_label`).
fn label(name: impl Into<String>, under: Option<AnyElement>) -> View {
    view()
        .flex_1()
        .min_w(px(0.0))
        .gap(px(look::GAP_2))
        .child(text(name.into()))
        .child(under)
}

/// A settings row (`look::settings_row`) whose line under the name can be
/// any element; the caller adds the controls.
pub(crate) fn row(name: impl Into<String>, under: Option<AnyElement>) -> View {
    view()
        .flex_row()
        .items_center()
        .w_full()
        .min_h(move || px(look::row()))
        .gap(px(look::GAP_12))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .child(label(name, under))
}

/// A row with a grey line under its name.
pub(crate) fn row_d(name: impl Into<String>, under: impl Into<String>) -> View {
    row(name, Some(detail(under).into_element()))
}

/// A box of rows with lines between them, without a heading
/// (`look::settings_box`).
pub(crate) fn boxed(rows: Vec<AnyElement>) -> View {
    let p = wp();
    let mut body = look::group();
    for (i, r) in rows.into_iter().enumerate() {
        let mut cell = view().w_full();
        if i > 0 {
            cell = cell.border_t(px(look::HAIRLINE)).border_t_color(p.line);
        }
        body = body.child(cell.child(r));
    }
    body
}

/// A small button (Kit's `.small()`), faded and inert unless `on`.
pub(crate) fn btn(name: &str, kind: Kind, on: bool) -> View {
    widgets::enabled(widgets::button(name, None, kind, Size::Card), on)
}

/// Kit's ghost button: no fill or edge until the pointer is over it.
fn ghost(name: &str) -> View {
    let p = wp();
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(move || px(look::control_card()))
        .px(px(look::GAP_8))
        .rounded(px(look::CONTROL_RADIUS))
        .role(AccessibilityRole::Button)
        .label(name.to_string())
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .active(|s| s.opacity(0.8))
        .child(
            text(name.to_string())
                .text_size(move || px(look::small()))
                .number_of_lines(1),
        )
}

/// The small heading above one of the page's boxes.
pub(crate) fn section_title(title: impl Into<String>) -> Text {
    text(title.into())
        .flex_1()
        .text_size(move || px(look::group_heading()))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(wp().muted)
}

/// A row's chevron: down when open.
pub(crate) fn disclosure_icon(open: bool) -> nsh_core::element::Svg {
    icon(
        if open {
            "chevron.down"
        } else {
            "chevron.right"
        },
        look::icon_small,
        wp().muted,
    )
}

/// The muted padding of a box's inner block (`card_body`).
fn card_body() -> View {
    view()
        .w_full()
        .min_w(px(0.0))
        .gap(px(look::GAP_6))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
}

/// Check Again: reads the device's R and Python and its environments anew.
pub(crate) fn check_again(w: &Welcome) -> View {
    let w = w.clone();
    btn("Check Again", Kind::Plain, true)
        .test_id("quick-check")
        .on_press(move || {
            let q = &w.ready;
            if q.setting_prefs.get_untracked() || q.checking.get_untracked() || q.busy_now() {
                return;
            }
            q.clear_review();
            q.readiness.set(None);
            w.quick_check();
            w.quick_invalidate_cards();
        })
}

// ---- Reading, planning and running -----------------------------------------

impl Welcome {
    /// The daemon of the device R and Python shows.
    fn quick_daemon(&self) -> Option<Rc<Daemon>> {
        self.daemon(&self.ready.host.get_untracked())
    }

    fn quick_local(&self) -> bool {
        self.ready.host.with_untracked(|h| h == LOCAL)
    }

    /// The home folder of the device R and Python shows.
    fn quick_home(&self) -> Option<String> {
        let host = self.ready.host.get_untracked();
        untracked(|| self.machine(&host))
            .and_then(|m| m.home)
            .or_else(|| {
                (host == LOCAL)
                    .then(|| std::env::var("HOME").ok())
                    .flatten()
            })
            .filter(|home| !home.is_empty())
    }

    /// "this Mac", or the server's name.
    fn quick_place(&self) -> String {
        let host = self.ready.host.get();
        if host == LOCAL {
            "this Mac".into()
        } else {
            host_label(&host)
        }
    }

    /// The system's chooser for this Mac; the server's own chooser, backed
    /// by its daemon, for a server (a file in its file mode, as today's).
    fn quick_choose_path(&self, title: &str, files: bool, folders: bool) -> Chosen {
        use crate::checks::OpenDialog;
        if self.quick_local() {
            let dialog = match (files, folders) {
                (true, true) => OpenDialog::files_and_folders(),
                (true, false) => OpenDialog::files(),
                _ => OpenDialog::folders(),
            }
            .title(title.to_string())
            .button_label("Choose");
            let picked = crate::checks::pick_paths(dialog);
            return Box::pin(async move {
                picked
                    .await
                    .ok()
                    .flatten()
                    .and_then(|paths| paths.into_iter().next())
                    .map(|path| path.to_string_lossy().into_owned())
            });
        }
        let Some(daemon) = self.quick_daemon() else {
            return Box::pin(async { None });
        };
        let host = self.ready.host.get_untracked();
        let (send, chosen) = tokio::sync::oneshot::channel();
        let send = RefCell::new(Some(send));
        let w = self.clone();
        let dialog = folder_dialog::FolderDialog::new(
            daemon,
            format!("{title} on {}", host_label(&host)),
            "Choose".into(),
            self.quick_home(),
            Vec::new(),
            Rc::new(move |picked: Option<String>| {
                w.folder.set(None);
                if let Some(send) = send.borrow_mut().take() {
                    send.send(picked).ok();
                }
            }),
        );
        let dialog = if files {
            dialog.files(|_| true, folders)
        } else {
            dialog
        };
        self.folder.set(Some(dialog));
        Box::pin(async move { chosen.await.ok().flatten() })
    }

    /// Reads what the device has for R and Python.
    fn quick_check(&self) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let q = &self.ready;
        if q.checking.get_untracked() {
            return;
        }
        q.checking.set(true);
        let host = q.host.get_untracked();
        let read = daemon.call::<QuickReadiness>(Call::QuickReadiness);
        // sandhill-omicverse and the guided analysis's Python, read again
        // with the rest.
        self.omicverse_check(&host, true);
        let w = self.clone();
        lasting(async move {
            let read = read.await;
            let q = &w.ready;
            if q.host.get_untracked() != host {
                return;
            }
            batch(|| {
                q.checking.set(false);
                q.readiness
                    .set(Some(read.map_err(|err| format!("{err:#}"))));
            });
            w.quick_resume_setup();
            w.omicverse_ask_cards();
        });
    }

    fn quick_request_packages(
        &self,
        row: PackageRow,
        libraries: Vec<String>,
        changes: Vec<PackageChange>,
        automatic: Option<InstallTool>,
    ) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let q = &self.ready;
        if q.busy_now() || changes.is_empty() {
            return;
        }
        q.clear_review();
        q.python_form.set(None);
        let count = changes.len();
        q.reviewing.set(Some(QuickReview::Packages(
            row,
            libraries,
            (0..count).map(|_| Review::Planning).collect(),
        )));
        for (ix, change) in changes.into_iter().enumerate() {
            self.quick_plan_package(&daemon, ix, change, automatic.filter(|_| count == 1));
        }
    }

    fn quick_plan_package(
        &self,
        daemon: &Daemon,
        ix: usize,
        change: PackageChange,
        automatic: Option<InstallTool>,
    ) {
        let id = self.ready.plan_id.get();
        let pending = daemon.call::<PackagePlan>(Call::PlanPackages { change });
        let w = self.clone();
        lasting(async move {
            let result = pending.await;
            let q = &w.ready;
            if q.plan_id.get() != id {
                return;
            }
            if let (Some(tool), Ok(plan)) = (automatic, &result)
                && plan.change.tool == Some(tool)
                && review::runnable(plan)
            {
                w.quick_run_packages(plan, true);
                return;
            }
            q.reviewing.update(|r| {
                if let Some(QuickReview::Packages(_, _, plans)) = r
                    && let Some(at) = plans.get_mut(ix)
                {
                    *at = result.into();
                }
            });
        });
    }

    fn quick_change_plan(&self, ix: usize, choice: Choice) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let q = &self.ready;
        let change = q.reviewing.with_untracked(|r| match r {
            Some(QuickReview::Packages(_, _, plans)) => match plans.get(ix) {
                Some(Review::Ready(plan)) => {
                    let mut change = plan.change.clone();
                    choice.apply(&mut change);
                    (change != plan.change).then_some(change)
                }
                _ => None,
            },
            _ => None,
        });
        if let Some(change) = change {
            q.reviewing.update(|r| {
                if let Some(QuickReview::Packages(_, _, plans)) = r {
                    plans[ix] = Review::Planning;
                }
            });
            self.quick_plan_package(&daemon, ix, change, None);
        }
    }

    fn quick_plan_runtime(&self, row: RuntimeRow, runtime: NewRuntime) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let q = &self.ready;
        if q.busy_now() {
            return;
        }
        q.clear_review();
        if row != RuntimeRow::Python {
            q.python_form.set(None);
        }
        q.reviewing
            .set(Some(QuickReview::Runtime(row, Review::Planning)));
        let id = q.plan_id.get();
        let pending = daemon.call::<RuntimePlan>(Call::PlanRuntime { runtime });
        let w = self.clone();
        lasting(async move {
            let result = pending.await;
            if w.ready.plan_id.get() == id {
                w.ready
                    .reviewing
                    .set(Some(QuickReview::Runtime(row, result.into())));
            }
        });
    }

    fn quick_run_review(&self) {
        let reviewing = self.ready.reviewing.get_untracked();
        match reviewing {
            Some(QuickReview::Packages(_, _, plans)) => {
                if plans
                    .iter()
                    .any(|plan| matches!(plan, Review::Planning | Review::Error(_)))
                {
                    return;
                }
                let mut runnable = plans.iter().filter_map(|plan| match plan {
                    Review::Ready(plan) if review::runnable(plan) => Some(plan),
                    _ => None,
                });
                if let Some(plan) = runnable.next().cloned() {
                    *self.ready.waiting.borrow_mut() =
                        runnable.map(|plan| plan.change.clone()).collect();
                    self.quick_run_packages(&plan, false);
                }
            }
            Some(QuickReview::Runtime(_, Review::Ready(plan)))
                if plan.refused.is_none() && !plan.command.is_empty() =>
            {
                let runtime = plan.runtime.clone();
                let title = match runtime {
                    NewRuntime::GuidedOmicverse => "Making sandhill-omicverse".into(),
                    NewRuntime::GuidedOmicverseRepair => "Repairing sandhill-omicverse".into(),
                    NewRuntime::GuidedOmicverseScCoda => {
                        "Adding scCODA to sandhill-omicverse".into()
                    }
                    _ => format!("Installing {}", review::runtime_name(&runtime)),
                };
                self.quick_start_card_job(Call::RunRuntime { runtime }, title, None);
            }
            Some(QuickReview::Environment(Review::Ready(plan)))
                if plan.refused.is_none() && !plan.command.is_empty() =>
            {
                let action = plan.action.clone();
                let title = reviews::env_job_title(&action).into();
                self.quick_start_card_job(Call::RunEnvAction { action }, title, None);
            }
            _ => {}
        }
    }

    fn quick_run_packages(&self, plan: &PackagePlan, automatic: bool) {
        let call = Call::RunPackages {
            change: plan.change.clone(),
        };
        let title = review::progress_title(&plan.change);
        let notice = automatic.then(|| review::auto_notice(plan));
        let retry = self.ready.reviewing.with_untracked(|r| match r {
            Some(QuickReview::Packages(PackageRow::Retry(section), _, _)) => Some(*section),
            _ => None,
        });
        if let Some(section) = retry {
            self.quick_start_install(call, section, title, notice);
        } else {
            self.quick_start_card_job(call, title, notice);
        }
    }

    fn quick_start_install(
        &self,
        call: Call,
        section: Section,
        title: String,
        notice: Option<String>,
    ) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let q = &self.ready;
        if q.busy_now() {
            return;
        }
        q.clear_review();
        batch(|| {
            q.python_form.set(None);
            q.install.set(None);
            q.install_error.set(None);
            q.notice.set(None);
            q.starting.set(Some(section));
        });
        let kernel = matches!(&call, Call::InstallIrkernel { .. });
        let change = match &call {
            Call::RunPackages { change } => Some(change.clone()),
            _ => None,
        };
        let w = self.clone();
        let host = q.host.get_untracked();
        let started: Starting = if kernel {
            let call = daemon.call::<TerminalInfo>(call);
            Box::pin(async move { call.await.map(|job| (job, None)) })
        } else {
            let call = daemon.call::<QuickInstalling>(call);
            Box::pin(async move { call.await.map(|i| (i.job, Some(i.log))) })
        };
        lasting(async move {
            let started = started.await;
            let q = &w.ready;
            if q.host.get_untracked() != host {
                return;
            }
            q.starting.set(None);
            match started {
                Ok((info, log)) => {
                    let mut job = Job::new(info, log, title);
                    job.change = change;
                    q.install.set(Some(Install {
                        section,
                        job: job.clone(),
                        notice,
                    }));
                    let (follow, id) = (w.clone(), job.id.clone());
                    install_job::watch(daemon, &job, move |status| {
                        follow.quick_install_status(&id, status)
                    })
                    .await;
                }
                Err(err) => {
                    q.install_error
                        .set(Some((section, format!("{title} didn't start: {err:#}"))));
                    w.quick_advance_jobs(section, false);
                    w.quick_refresh_after_job();
                }
            }
        });
    }

    fn quick_install_status(&self, id: &str, status: install_job::JobStatus) -> bool {
        let q = &self.ready;
        let mut found = None;
        q.install.update(|i| {
            if let Some(install) = i.as_mut().filter(|i| i.job.id == id) {
                install.job.update(status);
                found = Some((install.section, install.job.finished));
            }
        });
        let Some((section, finished)) = found else {
            return false;
        };
        if finished.is_some() {
            if self.quick_advance_jobs(section, finished == Some(true)) {
                return true;
            }
            if finished == Some(true) {
                let mut notice = None;
                q.install.update(|i| {
                    if let Some(i) = i {
                        notice = i.notice.take();
                    }
                });
                if let Some(notice) = notice {
                    q.notice.set(Some((section, notice)));
                }
            }
            self.quick_refresh_after_job();
        }
        true
    }

    fn quick_refresh_after_job(&self) {
        let host = self.ready.host.get_untracked();
        self.ready.reads_tools.forget(&host);
        self.quick_check();
        self.quick_invalidate_cards();
    }

    /// Runs a batch one change at a time, stopping if a command fails.
    fn quick_advance_jobs(&self, section: Section, success: bool) -> bool {
        let q = &self.ready;
        if !success {
            let mut waiting = q.waiting.borrow_mut();
            if !waiting.is_empty() {
                waiting.clear();
                q.notice.set(Some((
                    section,
                    "The remaining package changes didn't run.".into(),
                )));
            }
            return false;
        }
        let Some(change) = q.waiting.borrow_mut().pop_front() else {
            return false;
        };
        let title = review::progress_title(&change);
        // Its install is still the one finishing: let it go first.
        q.install.set(None);
        self.quick_start_install(Call::RunPackages { change }, section, title, None);
        true
    }

    fn quick_install_fix(&self, fix: FailureFix) {
        match fix {
            FailureFix::InstallDeveloperTools => {
                let Some(daemon) = self.quick_daemon() else {
                    return;
                };
                let install = self.ready.install;
                lasting(install_job::request_developer_tools(daemon, move |state| {
                    install.update(|i| {
                        if let Some(i) = i {
                            i.job.developer_tools = Some(state);
                        }
                    })
                }));
            }
            FailureFix::OtherTool { tool, change } => {
                let found = self.ready.install.with_untracked(|i| {
                    i.as_ref()
                        .and_then(|i| i.job.alternative(tool, change).map(|c| (i.section, c)))
                });
                if let Some((section, change)) = found {
                    self.ready.install.set(None);
                    self.quick_request_packages(
                        PackageRow::Retry(section),
                        Vec::new(),
                        vec![change],
                        None,
                    );
                }
            }
            FailureFix::FreeUpSpace => {
                self.selected_host.set(self.ready.host.get_untracked());
                self.show_page(Page::Resources);
            }
        }
    }

    /// The review's buttons and choices, as the confirmation card takes them.
    fn quick_actions(&self) -> Actions {
        let (cancel, run, space, pick) = (self.clone(), self.clone(), self.clone(), self.clone());
        Actions {
            cancel: Rc::new(move || cancel.ready.clear_review()),
            run: Rc::new(move || run.quick_run_review()),
            space: Rc::new(move || space.quick_install_fix(FailureFix::FreeUpSpace)),
            pick: Rc::new(move |ix, choice| pick.quick_change_plan(ix, choice)),
        }
    }

    fn quick_ask_ipykernel(&self, prefix: String) {
        let q = &self.ready;
        q.clear_review();
        q.python_form.set(None);
        q.confirm.set(Some(Confirm::Ipykernel(prefix)));
    }

    /// Registering IRkernel uses the same offer and job as the kernel picker.
    fn quick_plan_kernel(&self, program: String, canonical: String) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let q = &self.ready;
        q.clear_review();
        q.reviewing.set(Some(QuickReview::Kernel(Review::Planning)));
        let generation = q.plan_id.get();
        let request =
            daemon.call::<Vec<RWithoutIrkernel>>(Call::ListRWithoutIrkernel { project: None });
        let w = self.clone();
        lasting(async move {
            let plan = match request.await {
                Ok(offers) => offers
                    .into_iter()
                    .find(|offer| offer.r == program || offer.r == canonical)
                    .map_or_else(
                        || {
                            Review::Error(
                                "Sandhill couldn't find an IRkernel setup for this R.".into(),
                            )
                        },
                        Review::Ready,
                    ),
                Err(error) => Review::Error(error.to_string()),
            };
            if w.ready.plan_id.get() == generation {
                w.ready.reviewing.set(Some(QuickReview::Kernel(plan)));
            }
        });
    }

    fn quick_remove_selected(&self) {
        let q = &self.ready;
        let Some(found) = q.found_now() else {
            return;
        };
        let selected = q.selected.get_untracked();
        let items = found
            .installed
            .iter()
            .filter(|i| i.ours)
            .map(installed_key)
            .filter(|key| selected.contains(key))
            .collect::<Vec<_>>();
        if !items.is_empty() {
            q.selected.set(HashSet::new());
            self.quick_start_install(
                Call::RemoveInstalled { items },
                Section::Record,
                "Removing selected items".into(),
                None,
            );
        }
    }

    /// Starts what the page needs as it shows: the check, the cards and,
    /// when Advanced is open, its sources.
    fn quick_sync(&self) {
        let q = &self.ready;
        if self.quick_daemon().is_none() {
            return;
        }
        if q.readiness.with_untracked(Option::is_none) && !q.checking.get_untracked() {
            self.quick_check();
        }
        if q.cards.list.with_untracked(Option::is_none) {
            self.quick_list_cards();
        }
        self.quick_load_advanced();
    }
}

// ---- The page --------------------------------------------------------------

/// Start → R and Python, for the device chosen in Welcome: its device tabs
/// are Agents' (Juanjose, 2026-11-27, the device rule).
pub fn page(w: &Welcome) -> AnyElement {
    let w = w.clone();
    dynamic(move || {
        w.links.with(|_| ());
        let q = &w.ready;
        let host = q.host.get();
        untracked(|| w.quick_sync());
        let connected = untracked(|| w.daemon(&host)).is_some();
        if let Some(setup) = environment::setup_page(&w) {
            return setup.into_element();
        }
        // The page can't leave its device while something runs or saves
        // there.
        let held = q.busy() || q.environment.switching.get() || q.setting_prefs.get();
        untracked(|| w.quick_focus_explore());
        if q.show_record.get() && q.readiness.with(|r| matches!(r, Some(Ok(_)))) {
            let w2 = w.clone();
            untracked(|| {
                w2.ready.show_record.set(false);
                w2.ready.record_open.set(true);
            });
            let anchor = q.record_ref;
            lasting(async move {
                timer(std::time::Duration::from_millis(150)).await;
                anchor.reveal(RevealOptions::default());
            });
        }
        view()
            .w_full()
            .gap(px(look::GAP_12))
            .child(widgets::page_head(
                "R and Python",
                "Check that R and Python are ready for your analyses.",
            ))
            .child(super::devices::device_tabs(&w, held))
            .child(if connected || host == LOCAL {
                ready_card(&w)
            } else {
                not_connected(&w, &host)
            })
            .into_element()
    })
}

/// A server chosen above that isn't connected now.
fn not_connected(w: &Welcome, host: &str) -> AnyElement {
    let detail_text = match w.link(host) {
        Some(Link::Failed(error)) => error,
        Some(Link::Connecting) => "Connecting…".into(),
        _ => "Connect to see and manage its R and Python.".into(),
    };
    boxed(vec![
        row_d(format!("{} isn't connected", host_label(host)), detail_text)
            .child(super::devices::connection_button(w, host, "Connect"))
            .into_element(),
    ])
    .into_element()
}

fn ready_card(w: &Welcome) -> AnyElement {
    let q = &w.ready;
    let place = w.quick_place();
    let readiness = q.readiness.get();
    let found = match readiness {
        None => {
            return boxed(vec![
                row(format!("Checking what {place} has…"), None).into_element(),
            ])
            .into_element();
        }
        Some(Err(err)) => {
            return boxed(vec![
                row_d(format!("Sandhill couldn't check {place}"), err)
                    .child(check_again(w))
                    .into_element(),
            ])
            .into_element();
        }
        Some(Ok(found)) => found,
    };
    let busy =
        q.busy() || q.checking.get() || q.setting_prefs.get() || q.environment.switching.get();
    let own = found.prefs.mode == Some(sandhill_proto::EnvMode::Own);
    let progress = install_in(w, Section::Environment);
    let copy_report = found
        .own
        .as_ref()
        .and_then(|folder| folder.copy_report.as_ref().map(|report| (folder, report)));
    let cards_loading = q.cards.loading.get();
    view()
        .gap(px(look::GAP_6))
        .child(interrupted(w, &found, busy))
        .child(environment::mode_card(w, &found, busy))
        .child(match copy_report {
            Some((folder, report)) => Some(
                environment::copy_report(w, &folder.folder, report, busy, progress).into_element(),
            ),
            None => progress.map(|row| boxed(vec![row]).into_element()),
        })
        .child(omicverse::offer(w, busy))
        .child(reads_tools::rows(w, busy))
        .child(cards::environment_cards(
            w,
            &found,
            busy || cards_loading,
            own,
        ))
        .child(install_record(w, &found, busy))
        .child(advanced::section(w, &found, busy))
        .into_element()
}

/// Installs that stopped part way, each with Finish It and Undo It.
fn interrupted(w: &Welcome, found: &QuickReadiness, busy: bool) -> Option<View> {
    let q = &w.ready;
    let progress = install_in(w, Section::Interrupted);
    if found.interrupted.is_empty() && progress.is_none() {
        return None;
    }
    let confirm = q.confirm.get();
    let mut rows = Vec::new();
    for (ix, stopped) in found.interrupted.iter().enumerate() {
        let under = (!stopped.folder.is_empty())
            .then(|| detail(format!("Folder: {}", stopped.folder)).into_element());
        let line = row(interrupted_line(stopped), under);
        let id = stopped.id.clone();
        let (question, call, title, verb) = match &confirm {
            Some(Confirm::Finish(at)) if *at == stopped.id => (
                "Finish it? Sandhill runs it again, keeping what was already done.",
                Call::FinishInterrupted { id },
                stopped.what.clone(),
                "Finish It",
            ),
            Some(Confirm::Undo(at)) if *at == stopped.id => (
                "Undo it? Sandhill puts back what it changed, and removes the part made of a new environment.",
                Call::UndoInterrupted { id },
                "Undoing what stopped part way".to_owned(),
                "Undo It",
            ),
            _ => {
                let mut line = line;
                if stopped.can_finish {
                    let (w, finish) = (w.clone(), id.clone());
                    line = line.child(
                        btn("Finish It…", Kind::Primary, !busy)
                            .test_id(&format!("interrupted-finish-{ix}"))
                            .on_press(move || {
                                w.ready.clear_review();
                                w.ready.confirm.set(Some(Confirm::Finish(finish.clone())));
                            }),
                    );
                }
                if stopped.can_undo {
                    let w = w.clone();
                    line = line.child(
                        btn("Undo It…", Kind::Plain, !busy)
                            .test_id(&format!("interrupted-undo-{ix}"))
                            .on_press(move || {
                                w.ready.clear_review();
                                w.ready.confirm.set(Some(Confirm::Undo(id.clone())));
                            }),
                    );
                }
                if !stopped.can_finish && !stopped.can_undo {
                    line = line.child(detail("Sandhill can't finish or undo it."));
                }
                rows.push(line.into_element());
                continue;
            }
        };
        let undo = matches!(call, Call::UndoInterrupted { .. });
        let (cancel_w, go_w) = (w.clone(), w.clone());
        let escape = w.clone();
        look::on_escape(move || escape.ready.confirm.set(None));
        rows.push(
            view()
                .child(line)
                .child(
                    row(question, None)
                        .child(
                            btn("Cancel", Kind::Plain, true)
                                .on_press(move || cancel_w.ready.confirm.set(None)),
                        )
                        .child(
                            widgets::verb_button(verb, undo, Size::Card, !busy, move || {
                                go_w.quick_start_install(
                                    call.clone(),
                                    Section::Interrupted,
                                    title.clone(),
                                    None,
                                )
                            })
                            .test_id(&format!("interrupted-go-{ix}")),
                        ),
                )
                .into_element(),
        );
    }
    rows.extend(progress);
    Some(boxed(rows))
}

/// One line on Welcome's other pages while an install that stopped part
/// way waits to be finished or undone, with Open R and Python.
pub fn interrupted_notice(w: &Welcome) -> AnyElement {
    let w = w.clone();
    dynamic(move || {
        if w.page.get() == Page::Ready || w.footprint.running() {
            return None;
        }
        let q = &w.ready;
        let _ = w.machines.get();
        let readiness = q.readiness.get();
        if readiness.is_none() {
            untracked(|| {
                if !q.checking.get_untracked() && w.quick_daemon().is_some() {
                    w.quick_check();
                }
            });
        }
        let found = readiness?.ok()?;
        let stopped = found.interrupted.first()?;
        let host = q.host.get();
        let line = if host == LOCAL {
            interrupted_line(stopped)
        } else {
            format!("On {}: {}", host_label(&host), interrupted_line(stopped))
        };
        let p = wp();
        let open = w.clone();
        Some(
            view()
                .flex_row()
                .items_center()
                .px(px(look::PANE_PAD_X))
                .pb(px(look::GAP_12))
                .gap(px(look::GAP_8))
                .child(text(line).flex_1().min_w(px(0.0)).text_color(p.warn))
                .child(
                    btn("Open R and Python", Kind::Plain, true)
                        .test_id("interrupted-open")
                        // That install's device.
                        .on_press(move || open.show_page_on(Page::Ready, &host)),
                ),
        )
    })
}

/// The install tools found: mamba or conda, uv and Homebrew, with where.
fn tools_box(found: &QuickReadiness) -> View {
    let mut tools = found
        .tools
        .iter()
        .map(|tool| {
            let name = review::tool_name(tool);
            let folder = parent_of(&tool.path);
            let version = tool.version.trim();
            if version.is_empty() {
                format!("{name} ({folder})")
            } else if version.starts_with(name) {
                format!("{version} ({folder})")
            } else {
                format!("{name} {version} ({folder})")
            }
        })
        .collect::<Vec<_>>();
    if let Some(path) = &found.brew {
        let version = found
            .brew_version
            .trim()
            .strip_prefix("Homebrew ")
            .unwrap_or(found.brew_version.trim());
        tools.push(if version.is_empty() {
            format!("Homebrew ({})", parent_of(path))
        } else {
            format!("Homebrew {version} ({})", parent_of(path))
        });
    }
    boxed(vec![
        row_d(
            "Install tools",
            if tools.is_empty() {
                "No mamba, conda, uv or Homebrew found.".into()
            } else {
                tools.join(", ")
            },
        )
        .into_element(),
    ])
}

/// R from CRAN or Homebrew, or R with mamba or conda in a new folder.
fn r_offers(w: &Welcome, found: &QuickReadiness, busy: bool) -> Vec<AnyElement> {
    let q = &w.ready;
    let mut rows = Vec::new();
    // The CRAN installer is a Mac package, opened on this Mac only.
    if q.host.get() == LOCAL {
        rows.push(runtime_offer(
            w,
            RuntimeRow::CranR,
            NewRuntime::RFromCran,
            "Install R from CRAN…",
            busy,
        ));
    }
    if found.brew.is_some() {
        rows.push(runtime_offer(
            w,
            RuntimeRow::BrewR,
            NewRuntime::RFromHomebrew,
            "Install R with Homebrew…",
            busy,
        ));
    }
    if found.python.tool.is_some() {
        let line = row_d(
            "R with mamba or conda",
            "Keep R and IRkernel together in a new folder.",
        );
        rows.push(
            if let Some(confirm) = runtime_review(w, RuntimeRow::CondaR) {
                view().child(line).child(confirm).into_element()
            } else if let Some(destination) = cards::destination_form(w, true, busy) {
                view().child(line).child(destination).into_element()
            } else {
                let w = w.clone();
                line.child(
                    btn(
                        "Create an R Environment…",
                        Kind::Plain,
                        !busy && q.reviewing.with(Option::is_none),
                    )
                    .test_id("env-create-r")
                    .on_press(move || w.quick_choose_r_destination()),
                )
                .into_element()
            },
        );
    }
    rows
}

/// Python creation and kernel registration offers.
fn python_rows(w: &Welcome, found: &QuickReadiness, busy: bool) -> Vec<AnyElement> {
    let python = &found.python;
    let q = &w.ready;
    let mut rows = Vec::new();
    let uv = found.tools.iter().any(|tool| tool.tool == InstallTool::Uv);
    if python.tool.is_none() && !uv {
        rows.push(runtime_offer(
            w,
            RuntimeRow::Miniforge,
            NewRuntime::Miniforge,
            "Install Miniforge…",
            busy,
        ));
    }
    for env in &python.bare {
        let name = if env.python.is_empty() {
            env.name.clone()
        } else {
            format!("{} (Python {})", env.name, env.python)
        };
        let line = row_d(
            name,
            "Has Python but no kernel. Adding ipykernel makes it one; nothing else in it changes.",
        );
        rows.push(ipykernel_row(w, env, line, busy));
    }
    let default_tool = if python.tool.is_some() {
        InstallTool::Conda
    } else if uv {
        InstallTool::Uv
    } else {
        return rows;
    };
    let new_row = row_d(
        "New environment",
        "Set up Python and ipykernel. The environment then shows in the notebook's kernel picker.",
    );
    if let Some(confirm) = runtime_review(w, RuntimeRow::Python) {
        rows.push(view().child(new_row).child(confirm).into_element());
        return rows;
    }
    let Some(form) = q.python_form.get() else {
        let w = w.clone();
        rows.push(
            new_row
                .child(
                    btn("Create a Python Environment…", Kind::Plain, !busy)
                        .test_id("python-create")
                        .on_press(move || w.quick_python_form(default_tool)),
                )
                .into_element(),
        );
        return rows;
    };
    let mut tools = view()
        .flex_row()
        .flex_wrap()
        .gap(px(look::GAP_6))
        .child(text("Tool"));
    for tool in [InstallTool::Conda, InstallTool::Uv] {
        let offered = match tool {
            InstallTool::Conda => python.tool.is_some(),
            InstallTool::Uv => uv,
            _ => false,
        };
        if !offered {
            continue;
        }
        let name = found
            .tools
            .iter()
            .find(|f| f.tool == tool)
            .map_or(tool.label(), review::tool_name)
            .to_owned();
        let form_sig = q.python_form;
        tools = tools.child(
            btn(
                &name,
                if form.tool == tool {
                    Kind::Primary
                } else {
                    Kind::Plain
                },
                true,
            )
            .test_id(&format!("python-tool-{}", tool.id()))
            .on_press(move || {
                form_sig.update(|f| {
                    if let Some(f) = f
                        && f.tool != tool
                    {
                        f.tool = tool;
                        f.parent = None;
                    }
                })
            }),
        );
    }
    let mut versions = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_6))
        .child(text("Python").flex_shrink_0());
    for &choice in PYTHON_VERSIONS {
        let form_sig = q.python_form;
        versions = versions.child(
            btn(
                choice,
                if form.version == choice {
                    Kind::Primary
                } else {
                    Kind::Plain
                },
                true,
            )
            .test_id(&format!("python-version-{choice}"))
            .on_press(move || {
                form_sig.update(|f| {
                    if let Some(f) = f {
                        f.version = choice;
                    }
                })
            }),
        );
    }
    let mut checks = view().gap(px(look::GAP_8));
    for &(id, set_label, packages) in PYTHON_SETS {
        let form_sig = q.python_form;
        checks = checks.child(
            widgets::checkbox(
                form.sets.contains(&id),
                &format!("{set_label}: {}", packages.join(", ")),
                move |on| {
                    form_sig.update(|f| {
                        if let Some(f) = f {
                            f.sets.retain(|s| *s != id);
                            if on {
                                f.sets.push(id);
                            }
                        }
                    })
                },
            )
            .test_id(&format!("python-set-{id}")),
        );
    }
    let name_field = widgets::field(q.python_name, "")
        .flex_1()
        .test_id("python-name");
    // What follows the typed name sits in blocks of its own, so the field
    // keeps the keyboard as it changes.
    let w_err = w.clone();
    let name_error = dynamic(move || {
        let (name_ok, _) = python_plan(&w_err);
        (!name_ok).then(|| {
            text("Use letters, digits, - and _ only.")
                .text_size(move || px(look::small()))
                .text_color(wp().err)
        })
    });
    let (w_folder, choose_w) = (w.clone(), w.clone());
    let folder = dynamic(move || {
        let (_, runtime) = python_plan(&w_folder);
        let prefix = runtime.as_ref().map(runtime_prefix);
        let choose = choose_w.clone();
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(
                detail(prefix.map_or_else(
                    || "Choose a folder for the environment.".into(),
                    |prefix| format!("Folder: {prefix}"),
                ))
                .flex_1()
                .min_w(px(0.0)),
            )
            .child(
                btn("Choose Folder…", Kind::Plain, true)
                    .test_id("python-choose-folder")
                    .on_press(move || choose.quick_python_choose_folder()),
            )
    });
    let (w_go, cancel_sig) = (w.clone(), q.python_form);
    let buttons = dynamic(move || {
        let (name_ok, runtime) = python_plan(&w_go);
        let busy = w_go.ready.busy();
        let go = w_go.clone();
        view()
            .flex_row()
            .justify_end()
            .gap(px(look::GAP_8))
            .child(
                btn("Cancel", Kind::Plain, true)
                    .test_id("python-create-cancel")
                    .on_press(move || cancel_sig.set(None)),
            )
            .child(
                btn(
                    "Create…",
                    Kind::Primary,
                    !busy && name_ok && runtime.is_some(),
                )
                .test_id("python-create-go")
                .on_press(move || {
                    if let Some(runtime) = &runtime {
                        go.quick_plan_runtime(RuntimeRow::Python, runtime.clone());
                    }
                }),
            )
    });
    rows.push(
        view()
            .child(new_row)
            .child(
                view()
                    .px(px(look::PANE_PAD_X))
                    .pb(px(look::PANE_PAD_Y))
                    .gap(px(look::GAP_8))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(look::GAP_8))
                            .child(text("Name").flex_shrink_0())
                            .child(name_field),
                    )
                    .child(name_error)
                    .child(versions)
                    .child(tools)
                    .child(folder)
                    .child(checks)
                    .child(buttons),
            )
            .into_element(),
    );
    rows
}

/// The Python form's typed name, whether it is one, and what it would make
/// (tracked).
fn python_plan(w: &Welcome) -> (bool, Option<NewRuntime>) {
    let q = &w.ready;
    let name = q.python_name.get().trim().to_string();
    let name_ok = python_env_name_ok(&name);
    let (Some(form), Some(found)) = (q.python_form.get(), q.found()) else {
        return (name_ok, None);
    };
    // It comes a moment after the device has connected.
    let home = {
        let w = w.clone();
        computed(move || {
            w.machines.with(|_| ());
            w.quick_home()
        })
        .get()
    };
    let parent = form.parent.clone().or_else(|| match form.tool {
        InstallTool::Conda => found
            .python
            .tool
            .as_ref()
            .map(|tool| format!("{}/envs", tool.root)),
        _ => home.map(|home| format!("{home}/.venvs")),
    });
    let runtime = parent.map(|parent| {
        let prefix = std::path::Path::new(&parent)
            .join(&name)
            .to_string_lossy()
            .into_owned();
        let sets: Vec<String> = form.sets.iter().map(|s| s.to_string()).collect();
        let python = form.version.to_string();
        match form.tool {
            InstallTool::Conda => NewRuntime::PythonConda {
                prefix,
                python,
                sets,
            },
            _ => NewRuntime::PythonUv {
                prefix,
                python,
                sets,
            },
        }
    });
    (name_ok, runtime)
}

fn runtime_prefix(runtime: &NewRuntime) -> String {
    match runtime {
        NewRuntime::PythonConda { prefix, .. }
        | NewRuntime::PythonUv { prefix, .. }
        | NewRuntime::RConda { prefix } => prefix.clone(),
        _ => String::new(),
    }
}

impl Welcome {
    /// Opens Create a Python Environment's choices, with the default name,
    /// version and both package sets.
    fn quick_python_form(&self, tool: InstallTool) {
        let q = &self.ready;
        q.clear_review();
        let id = q.form_ids.get() + 1;
        q.form_ids.set(id);
        batch(|| {
            q.python_name.set(PYTHON_ENV_NAME.to_string());
            q.python_form.set(Some(PythonForm {
                id,
                version: PYTHON_VERSIONS[0],
                sets: PYTHON_SETS.iter().map(|(id, ..)| *id).collect(),
                tool,
                parent: None,
            }));
        });
    }

    fn quick_python_choose_folder(&self) {
        let q = &self.ready;
        let Some(id) = q.python_form.with_untracked(|f| f.as_ref().map(|f| f.id)) else {
            return;
        };
        let choose = self.quick_choose_path("Choose a Parent Folder", false, true);
        let form = q.python_form;
        lasting(async move {
            if let Some(parent) = choose.await {
                form.update(|f| {
                    if let Some(f) = f.as_mut().filter(|f| f.id == id) {
                        f.parent = Some(parent);
                    }
                });
            }
        });
    }
}

fn runtime_review(w: &Welcome, at: RuntimeRow) -> Option<View> {
    let planned = w.ready.reviewing.with(|r| match r {
        Some(QuickReview::Runtime(row, planned)) if *row == at => Some(planned.clone()),
        _ => None,
    })?;
    // sandhill-omicverse's review says Make or Repair, with both commands.
    if let Review::Ready(plan) = &planned
        && plan.runtime.uses_guided_omicverse_pin()
    {
        return Some(omicverse::review(
            plan,
            &w.quick_actions(),
            w.ready.omicverse.review_all,
        ));
    }
    Some(review::runtime(&planned, &w.quick_actions()))
}

fn runtime_offer(
    w: &Welcome,
    at: RuntimeRow,
    runtime: NewRuntime,
    button: &'static str,
    busy: bool,
) -> AnyElement {
    let about = match at {
        RuntimeRow::CranR => "Use the official R installer for this Mac.",
        RuntimeRow::BrewR => "Use the Homebrew already on this computer.",
        RuntimeRow::Miniforge => "No mamba, conda or uv found. Miniforge provides mamba and conda.",
        RuntimeRow::CondaR
        | RuntimeRow::Python
        | RuntimeRow::Omicverse
        | RuntimeRow::OmicverseRepair
        | RuntimeRow::OmicverseScCoda => "",
    };
    let line = row_d(review::runtime_name(&runtime), about);
    if let Some(confirm) = runtime_review(w, at) {
        view().child(line).child(confirm).into_element()
    } else {
        let w = w.clone();
        line.child(
            btn(button, Kind::Plain, !busy)
                .test_id(&format!("runtime-{at:?}"))
                .on_press(move || w.quick_plan_runtime(at, runtime.clone())),
        )
        .into_element()
    }
}

/// The package review shown at `at`, when it is the one open.
fn package_panel(w: &Welcome, at: &PackageRow) -> Option<View> {
    let (libraries, planned) = w.ready.reviewing.with(|r| match r {
        Some(QuickReview::Packages(current, libraries, planned)) if current == at => {
            Some((libraries.clone(), planned.clone()))
        }
        _ => None,
    })?;
    Some(review::packages(
        &planned,
        &[],
        &libraries,
        &w.quick_actions(),
    ))
}

fn ipykernel_row(w: &Welcome, env: &QuickCondaEnv, line: View, busy: bool) -> AnyElement {
    if let Some(asked) = ipykernel_review(w, env, busy) {
        return view().child(line).child(asked).into_element();
    }
    let (w, prefix) = (w.clone(), env.prefix.clone());
    line.child(
        btn("Add ipykernel…", Kind::Plain, !busy)
            .test_id(&format!("ipykernel-{}", env.prefix))
            .on_press(move || w.quick_ask_ipykernel(prefix.clone())),
    )
    .into_element()
}

fn ipykernel_review(w: &Welcome, env: &QuickCondaEnv, busy: bool) -> Option<AnyElement> {
    if !w
        .ready
        .confirm
        .with(|c| matches!(c, Some(Confirm::Ipykernel(prefix)) if *prefix == env.prefix))
    {
        return None;
    }
    let (cancel, go, prefix) = (w.clone(), w.clone(), env.prefix.clone());
    Some(
        view()
            .child(
                row("Add ipykernel?", None)
                    .child(
                        btn("Cancel", Kind::Plain, true)
                            .on_press(move || cancel.ready.clear_review()),
                    )
                    .child(
                        btn("Add", Kind::Primary, !busy)
                            .test_id("ipykernel-go")
                            .on_press(move || {
                                go.quick_start_card_job(
                                    Call::QuickAddIpykernel {
                                        prefix: prefix.clone(),
                                    },
                                    "Adding ipykernel".into(),
                                    None,
                                )
                            }),
                    ),
            )
            .child(
                view()
                    .px(px(look::PANE_PAD_X))
                    .pb(px(look::PANE_PAD_Y))
                    .child(review::command_block(&env.command)),
            )
            .into_element(),
    )
}

/// Installing IRkernel for a card's R: the plan, then Install (into the
/// folder chosen, when the R needs one).
fn kernel_review(
    w: &Welcome,
    r: &sandhill_proto::EnvCard,
    plan: &Review<RWithoutIrkernel>,
    busy: bool,
) -> AnyElement {
    let install = |index: usize, library: Option<String>, program: String| {
        let w = w.clone();
        btn("Install", Kind::Primary, !busy)
            .test_id(&format!("quick-kernel-install-{index}"))
            .on_press(move || {
                w.quick_start_card_job(
                    Call::InstallIrkernel {
                        r: program.clone(),
                        project: None,
                        library: library.clone(),
                    },
                    "Installing IRkernel".into(),
                    None,
                )
            })
    };
    let about = match plan {
        Review::Planning => "Working out how to install IRkernel…".to_owned(),
        Review::Ready(offer) => offer.plan.clone(),
        Review::Error(error) => error.clone(),
    };
    let cancel = w.clone();
    let mut summary = row_d("Install IRkernel?", about)
        .child(btn("Cancel", Kind::Plain, true).on_press(move || cancel.ready.clear_review()));
    if let Review::Ready(offer) = plan
        && !offer.needs_library
    {
        summary = summary.child(install(0, None, offer.r.clone()));
    }
    let mut body = view().child(summary);
    if let Review::Ready(offer) = plan
        && offer.needs_library
    {
        for (index, lib) in r.libraries.iter().filter(|lib| lib.writable).enumerate() {
            body = body.child(row(lib.path.clone(), None).child(install(
                index,
                Some(lib.path.clone()),
                offer.r.clone(),
            )));
        }
    }
    body.into_element()
}

/// The running install's progress when it belongs in `section`'s box, or
/// a retry's review there, its notice, or why it didn't start.
fn install_in(w: &Welcome, section: Section) -> Option<AnyElement> {
    let q = &w.ready;
    if let Some(panel) = package_panel(w, &PackageRow::Retry(section)) {
        return Some(panel.into_element());
    }
    let notice = q
        .notice
        .get()
        .filter(|(at, _)| *at == section)
        .map(|(_, notice)| row(notice, None));
    if q.starting.get() == Some(section) {
        return Some(row("Starting…", None).into_element());
    }
    if let Some((_, error)) = q.install_error.get().filter(|(at, _)| *at == section) {
        return Some(
            view()
                .child(row_d("Couldn't start", error))
                .child(notice)
                .into_element(),
        );
    }
    let here = q
        .install
        .with(|i| i.as_ref().is_some_and(|i| i.section == section));
    if !here {
        return notice.map(IntoElement::into_element);
    }
    // The job's own block follows its output as it grows.
    let (install, w2) = (q.install, w.clone());
    let job = dynamic(move || {
        let current = install.get()?;
        let toggle = Rc::new(move || {
            install.update(|i| {
                if let Some(i) = i {
                    i.job.details = !i.job.details;
                }
            })
        });
        let w3 = w2.clone();
        let fix = install_job::fix_button(
            &current.job,
            current.job.fix(),
            Rc::new(move |fix| w3.quick_install_fix(fix)),
        );
        Some(install_job::job_view(&current.job, toggle, fix))
    });
    Some(view().child(notice).child(job).into_element())
}

// ---- What Sandhill Installed ---------------------------------------------

fn installed_key(item: &QuickInstalled) -> InstalledKey {
    InstalledKey {
        kind: item.kind.clone(),
        name: item.name.clone(),
        place: item.place.clone(),
    }
}

fn installed_group(item: &QuickInstalled) -> &'static str {
    match item.kind.as_str() {
        "r-package" => "R packages",
        "conda-package"
            if item.name.starts_with("r-") || item.name.starts_with("bioconductor-") =>
        {
            "R packages"
        }
        "python-package" | "conda-package" | "ipykernel" => "Python packages",
        "kernel" => "Kernels",
        "agent" => "Agents",
        _ => "Environments and R",
    }
}

fn record_title(count: usize) -> String {
    match count {
        0 => "What Sandhill installed · nothing yet".into(),
        1 => "What Sandhill installed · 1 item".into(),
        _ => format!("What Sandhill installed · {count} items"),
    }
}

fn agent_name(kind: &str) -> &'static str {
    if kind == "claude" {
        "Claude Code"
    } else {
        "Codex"
    }
}

/// What Sandhill Installed: one closed row with its count; opened, the
/// record with ticks and Remove Selected….
fn install_record(w: &Welcome, found: &QuickReadiness, busy: bool) -> View {
    let q = &w.ready;
    let open = q.record_open.get();
    let p = wp();
    let toggle = w.clone();
    let head = row(record_title(found.installed.len()), None)
        .test_id("quick-installed-heading")
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .on_press(move || {
            let q = &toggle.ready;
            let now = !q.record_open.get_untracked();
            q.record_open.set(now);
            if !now && q.confirm.get_untracked() == Some(Confirm::Remove) {
                q.confirm.set(None);
            }
        })
        .child(disclosure_icon(open));
    let mut rows = vec![head.into_element()];
    if open {
        rows.extend(record_rows(w, found, busy));
        rows.extend(install_in(w, Section::Record));
    }
    boxed(rows)
        .element_ref(&q.record_ref)
        .test_id("quick-installed")
}

fn record_rows(w: &Welcome, found: &QuickReadiness, busy: bool) -> Vec<AnyElement> {
    let q = &w.ready;
    let asking = q.confirm.get() == Some(Confirm::Remove);
    let selected = q.selected.get();
    let available = found
        .installed
        .iter()
        .filter(|i| i.ours)
        .map(installed_key)
        .collect::<Vec<_>>();
    if found.installed.is_empty() {
        return vec![
            row(
                "No installs recorded yet",
                Some(
                    detail("What Sandhill installs for you is listed here, so it can be removed later.")
                        .into_element(),
                ),
            )
            .into_element(),
        ];
    }
    let count = available
        .iter()
        .filter(|key| selected.contains(*key))
        .count();
    let mut rows = Vec::new();
    for group in [
        "R packages",
        "Python packages",
        "Environments and R",
        "Kernels",
        "Agents",
    ] {
        let mut items = found
            .installed
            .iter()
            .enumerate()
            .filter(|(_, i)| installed_group(i) == group)
            .peekable();
        if items.peek().is_none() {
            continue;
        }
        rows.push(row(group, None).into_element());
        for (index, item) in items {
            let key = installed_key(item);
            let version = if item.version.is_empty() {
                "Version not recorded".into()
            } else {
                format!("Version {}", item.version)
            };
            let title = if item.kind == "agent" {
                agent_name(&item.name).into()
            } else if item.kind == "own-environment" {
                "Sandhill's own R and Python".into()
            } else {
                item.name.clone()
            };
            let tool = match item.tool.as_str() {
                "r" => "R's own installer",
                "conda" => "mamba/conda",
                "brew" => "Homebrew",
                "installer" => "Installer",
                "native" => "Official installer",
                "" => "Not recorded",
                tool => tool,
            };
            let place = if item.place.is_empty() {
                "Not recorded"
            } else {
                &item.place
            };
            let date = if item.date.is_empty() {
                "Not recorded"
            } else {
                &item.date
            };
            let mut about = format!("{version} · Folder: {place} · Tool: {tool} · Date: {date}");
            if !item.reason.is_empty() {
                about.push_str(&format!(" · {}", item.reason));
            }
            if !item.ours {
                about.push_str(" · changed since: yours now");
            }
            let ticked = selected.contains(&key) && item.ours;
            let sel = q.selected;
            let tick = widgets::checkbox(ticked, "", move |on| {
                sel.update(|s| {
                    if on {
                        s.insert(key.clone());
                    } else {
                        s.remove(&key);
                    }
                })
            })
            .test_id(&format!("quick-record-check-{index}"));
            rows.push(
                row_d(title, about)
                    .child(widgets::enabled(tick, !busy && !asking && item.ours))
                    .into_element(),
            );
        }
    }
    let action = if asking {
        let (cancel, go) = (w.clone(), w.clone());
        let escape = w.clone();
        look::on_escape(move || escape.ready.clear_review());
        row_d(
            format!(
                "Remove {count} selected {}?",
                if count == 1 { "item" } else { "items" }
            ),
            "Your own work may use these packages too. Removing an environment removes its contents.",
        )
        .child(btn("Cancel", Kind::Plain, true).on_press(move || cancel.ready.clear_review()))
        .child(
            widgets::red_button("Remove", Size::Card, !busy && count > 0, move || {
                go.quick_remove_selected()
            })
            .test_id("quick-remove-record-go"),
        )
    } else {
        let (all, none, ask) = (q.selected, q.selected, w.clone());
        let every: HashSet<InstalledKey> = available.iter().cloned().collect();
        row(format!("{count} selected"), None)
            .child(
                btn("Select All", Kind::Plain, !busy && count != available.len())
                    .test_id("quick-record-all")
                    .on_press(move || all.set(every.clone())),
            )
            .child(
                btn("Select None", Kind::Plain, !busy && count > 0)
                    .test_id("quick-record-none")
                    .on_press(move || none.set(HashSet::new())),
            )
            .child(
                btn("Remove Selected…", Kind::Plain, !busy && count > 0)
                    .test_id("quick-record-remove")
                    .on_press(move || {
                        ask.ready.clear_review();
                        ask.ready.confirm.set(Some(Confirm::Remove));
                    }),
            )
    };
    rows.push(action.into_element());
    rows
}

// ---- The check aid's -------------------------------------------------------

/// The check aid's view of the page: `welcome ready-state`.
pub fn state_line(w: &Welcome) -> String {
    let q = &w.ready;
    untracked(|| {
        let readiness = match q.readiness.get() {
            None => "unchecked".to_string(),
            Some(Err(e)) => format!("failed({e})"),
            Some(Ok(found)) => format!(
                "r={} kernel={} mode={:?} installed={} interrupted={} omicverse={:?}",
                found.r.as_ref().map_or("none", |r| r.version.as_str()),
                found.kernel.as_deref().unwrap_or("none"),
                found.prefs.mode,
                found.installed.len(),
                found.interrupted.len(),
                found.python.omicverse_privacy
            ),
        };
        let cards = match q.cards.list.get() {
            None => "unlisted".to_string(),
            Some(Err(e)) => format!("failed({e})"),
            Some(Ok(cards)) => cards
                .iter()
                .map(|c| c.id.clone())
                .collect::<Vec<_>>()
                .join(","),
        };
        format!(
            ": host {}, {readiness}, cards [{cards}], open {:?}, setup {}, reviewing {}, {}",
            q.host.get(),
            q.cards.open_id(),
            q.environment.flow.with(Option::is_some),
            q.reviewing.with(Option::is_some),
            omicverse::state_line(w)
        )
    })
}

/// The check aid's commands for the page (`welcome ready-…`).
pub fn command(w: &Welcome, cmd: &str, arg: &str) -> Result<(), String> {
    match cmd {
        "ready-card" => {
            let ix: usize = arg
                .parse()
                .map_err(|_| format!("not a card number: {arg:?}"))?;
            let id = w
                .ready
                .cards
                .list
                .with_untracked(|l| {
                    l.as_ref()
                        .and_then(|l| l.as_ref().ok())
                        .and_then(|cards| cards.get(ix).map(|c| c.id.clone()))
                })
                .ok_or(format!("no card {ix}"))?;
            w.quick_toggle_card(id);
        }
        "ready-panel" => w.quick_select_panel(match arg {
            "add" => cards::Panel::Add,
            "updates" => cards::Panel::Updates,
            "check" => cards::Panel::Check,
            "kits" => cards::Panel::Kits,
            _ => cards::Panel::None,
        }),
        "ready-search" => {
            if w.ready.cards.open_id().is_none() {
                return Err("no card is open".into());
            }
            w.ready.cards.query.set(arg.to_string());
            w.quick_search_cards();
        }
        "ready-pick" => {
            let ix: usize = arg.parse().map_err(|_| format!("not a number: {arg:?}"))?;
            w.ready.cards.pick_hit(ix)?;
        }
        "ready-install-picked" => w.quick_install_selected_hits(),
        "ready-details" => w.ready.cards.toggle_details(),
        "ready-for" => w.ready.cards.toggle_ready_row(arg),
        "ready-add" => {
            let id = cards::ready_id(arg).ok_or(format!("no Ready for row {arg:?}"))?;
            w.quick_add_ready(id, None);
        }
        "ready-more" => w.ready.cards.more_at.set(Some(point(px(420.0), px(260.0)))),
        "ready-new" => w.quick_more_action(cards::More::New),
        "ready-python-form" => w.quick_python_form(InstallTool::Conda),
        "ready-python-name" => w.ready.python_name.set(arg.to_string()),
        "ready-runtime" => {
            let (row, runtime) = match arg {
                "cran" => (RuntimeRow::CranR, NewRuntime::RFromCran),
                "brew" => (RuntimeRow::BrewR, NewRuntime::RFromHomebrew),
                "miniforge" => (RuntimeRow::Miniforge, NewRuntime::Miniforge),
                other => return Err(format!("no runtime {other:?}")),
            };
            w.quick_plan_runtime(row, runtime);
        }
        "ready-cancel" => {
            w.ready.clear_review();
            w.ready.python_form.set(None);
        }
        // sandhill-omicverse's Make… and Repair…: their reviews only.
        "ready-omicverse-make" => w.omicverse_make(),
        "ready-omicverse-repair" => w.quick_fix_omicverse()?,
        "ready-advanced" => w.quick_toggle_advanced(),
        "ready-record" => {
            let q = &w.ready;
            q.record_open.set(!q.record_open.get_untracked());
        }
        "ready-change" => w.ready.environment.toggle_choices(),
        "ready-setup" => w.quick_begin_setup(None, None, None),
        "ready-setup-mode" => w.ready.environment.pick_mode(match arg {
            "own" => sandhill_proto::EnvMode::Own,
            _ => sandhill_proto::EnvMode::Existing,
        }),
        "ready-setup-continue" => {
            if w.ready.environment.at_review() {
                return Err("the check aid never presses Set Up".into());
            }
            w.quick_continue_setup();
        }
        "ready-setup-kit" | "ready-setup-lang" => {
            let (name, state) = arg
                .rsplit_once(' ')
                .ok_or(format!("expected NAME on|off: {arg:?}"))?;
            let on = state == "on";
            if cmd == "ready-setup-kit" {
                w.ready.environment.tick_kit(name, on);
            } else {
                w.ready.environment.tick_language(name == "r", on);
            }
        }
        // Set Up at the review, only in a test home (`checks::may_install`).
        "ready-setup-run" => {
            if !w.ready.environment.at_review() {
                return Err("the set-up isn't at its review".into());
            }
            let folder = w
                .ready
                .environment
                .reviewed_folder()
                .ok_or("the review isn't ready")?;
            crate::checks::may_install(std::path::Path::new(&folder))?;
            w.quick_run_setup();
        }
        // A package review's Install, only for Sandhill's own R and Python
        // in a test home (`checks::may_install`).
        "ready-review-run" => {
            let found = w
                .ready
                .found_now()
                .ok_or("R and Python aren't checked yet")?;
            let own = found
                .own
                .as_ref()
                .filter(|_| found.prefs.mode == Some(sandhill_proto::EnvMode::Own))
                .ok_or("the check aid installs only into Sandhill's own R and Python")?;
            crate::checks::may_install(std::path::Path::new(&own.folder))?;
            if !w
                .ready
                .reviewing
                .with_untracked(|r| matches!(r, Some(QuickReview::Packages(..))))
            {
                return Err("no package review is open".into());
            }
            w.quick_run_review();
        }
        "ready-setup-back" => w.quick_back_setup(),
        "ready-later" => w.quick_leave_setup(false),
        // A device tab's press, without connecting the device.
        "ready-host" => {
            if !w.ready.show_host(arg) {
                return Err("busy".into());
            }
            w.selected_host.set(arg.to_string());
        }
        other => return Err(format!("unknown R and Python command {other:?}")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::Machine;

    /// R and Python where only uv is found, and This Mac's projects read
    /// again by `read-again`.
    #[component]
    fn NewEnvironment() -> impl IntoElement {
        let w = Welcome::new(crate::devices::devices());
        let machines = w.machines;
        machines.update(|m| {
            m.insert(LOCAL.into(), Machine::new(Link::Ready, 1));
        });
        let found = serde_json::json!({
            "packages": [],
            "tools": [{"tool": "uv", "path": "/bin/uv", "version": "0.9"}],
        });
        let found: QuickReadiness = serde_json::from_value(found).unwrap();
        w.ready.readiness.set(Some(Ok(found)));
        w.ready.cards.list.set(Some(Ok(Vec::new())));
        let read_again = move || {
            machines.update(|m| m.get_mut(LOCAL).unwrap().recent = Some(Ok(Vec::new())));
        };
        view()
            .child(text("read-again").on_press(read_again))
            .child(page(&w))
    }

    /// Start an Analysis at Find the study, with R and Python's check
    /// answered by `checked`: no R.
    #[component]
    fn FindTheStudy() -> impl IntoElement {
        use crate::welcome::start_analysis;
        let w = Welcome::new(crate::devices::devices());
        start_analysis::check(&w, "analysis-geo", "").unwrap();
        let ready = w.ready.clone();
        let checked = move || {
            let found = serde_json::json!({"packages": []});
            let found: QuickReadiness = serde_json::from_value(found).unwrap();
            ready.readiness.set(Some(Ok(found)));
        };
        view()
            .child(text("checked").on_press(checked))
            .child(dynamic(move || start_analysis::page(&w)))
    }

    /// The check begins as the page opens and answers seconds later, when
    /// the study's number may have been typed: the buttons beside it stay
    /// (2026-12-27).
    #[test]
    fn look_ups_buttons_stay_as_r_and_python_are_checked() {
        let mut config =
            nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<FindTheStudy>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(900.0), px(900.0));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        let limit = std::time::Duration::from_secs(5);
        app.wait_for_within("id:geo-look-up", limit).unwrap();
        // Back is drawn with Look Up, which is off without a device.
        let back = |app: &nsh_testing::Headless| app.screen().press_target("id:geo-back").unwrap();
        let before = back(&app);
        assert!(before.is_some(), "{:?}", app.screen().texts());
        app.press("text:checked").unwrap();
        app.wait_for_within("id:analysis-get-ready", limit).unwrap();
        app.wait(std::time::Duration::from_millis(100)).unwrap();
        assert_eq!(back(&app), before, "the buttons were made anew");
    }

    /// The form's buttons stay as a device's projects and sessions are read
    /// again: made anew, a press that had begun on one did nothing
    /// (2026-12-27).
    #[test]
    fn the_new_environments_buttons_stay_while_the_device_is_read_again() {
        let mut config =
            nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<NewEnvironment>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(900.0), px(1600.0));
        let mut app = nsh_testing::Headless::start(config).unwrap();
        let limit = std::time::Duration::from_secs(5);
        for step in ["id:env-new-top", "id:python-create"] {
            app.wait_for_within(step, limit).unwrap();
            app.press(step).unwrap();
        }
        app.wait_for_within("id:python-create-go", limit).unwrap();
        let buttons = |app: &nsh_testing::Headless| {
            ["id:python-choose-folder", "id:python-create-go"]
                .map(|button| app.screen().press_target(button).unwrap())
        };
        let before = buttons(&app);
        assert!(
            before.iter().all(Option::is_some),
            "{:?}",
            app.screen().texts()
        );
        app.press("text:read-again").unwrap();
        app.wait(std::time::Duration::from_millis(200)).unwrap();
        assert_eq!(buttons(&app), before, "the buttons were made anew");
    }

    #[test]
    fn closed_record_title_shows_the_count() {
        assert_eq!(record_title(0), "What Sandhill installed · nothing yet");
        assert_eq!(record_title(1), "What Sandhill installed · 1 item");
        assert_eq!(record_title(12), "What Sandhill installed · 12 items");
    }

    #[test]
    fn plots_need_a_new_enough_r_and_its_kernel() {
        let mut found: QuickReadiness = serde_json::from_value(serde_json::json!({
            "r": {"path": "/r", "version": "4.6.2", "new_enough": true},
            "kernel": "ir",
            "packages": [],
        }))
        .unwrap();
        assert!(ready_for_plots(&found));
        found.kernel = None;
        assert!(!ready_for_plots(&found));
        found.r = None;
        assert_eq!(r_line(&found).1, "R isn't installed on this Mac.");
    }
}
