//! Welcome's Explore a Table (`explore_page`, `quick_open`,
//! `quick_drop_area` and `quick_recent` in
//! `app/src/welcome/start_screen/quick_tools.rs`): Start an Analysis → A
//! table someone gave me, a place to drop tables, what can be made from
//! them, and Recent's Tables you explored. A table opens as a session in
//! Sandhill's own storage (`docs/decisions/devices.md`, Juanjose, 2026-11-19),
//! a project in the main window.

use std::cell::RefCell;
use std::collections::HashMap;

use nsh_core::prelude::*;
use sandhill_link::LOCAL;
use sandhill_proto::{Call, QuickArchiveCounts, QuickArchiveOpened, QuickArchiveSelection};

use super::archive::{ArchivePicker, TABLE_TYPES};
use super::{is_archive, is_table};
use crate::icons::icon;
use crate::look;
use crate::welcome::widgets::{self, Kind, Size, wp};
use crate::welcome::{Page, Welcome};

/// Explore a Table's state on Welcome.
#[derive(Clone, Copy)]
pub struct ExploreState {
    /// Tables being opened.
    pub opening: Signal<bool>,
    pub archive_picker: Signal<Option<ArchivePicker>>,
    /// A recent session whose actions are shown, and one asked about
    /// deleting.
    pub actions: Signal<Option<String>>,
    pub deleting: Signal<Option<String>>,
    /// Lasting work (reading an archive, opening tables) lives under this
    /// owner, not the button's: a page that redraws drops its buttons'
    /// tasks.
    owner: Owner,
}

impl ExploreState {
    pub fn new() -> Self {
        ExploreState {
            opening: signal(false),
            archive_picker: signal_with(None, SignalEquals::Never),
            actions: signal(None),
            deleting: signal(None),
            owner: nsh_core::element::create_root(|| ()).0,
        }
    }
}

impl ExploreState {
    /// Runs `task` for as long as Welcome lives.
    fn task(&self, task: impl std::future::Future<Output = ()> + 'static) {
        self.owner.run(|| {
            spawn(task);
        });
    }
}

impl Default for ExploreState {
    fn default() -> Self {
        Self::new()
    }
}

thread_local! {
    /// Counts to combine once a session's project opens: its folder → the
    /// archive's counts files (`open_quick`'s `counts`).
    static PENDING_COUNTS: RefCell<HashMap<String, QuickArchiveCounts>> =
        RefCell::new(HashMap::new());
    /// Sessions started by New Table… whose project hasn't typed its
    /// first table yet.
    static PENDING_NEW_TABLE: RefCell<std::collections::HashSet<String>> =
        RefCell::new(std::collections::HashSet::new());
    /// Sessions started by a Guide's Explore This Table (Q1150): their
    /// folder → the table's file name and the design the Guide filled in.
    static PENDING_GUIDE: RefCell<HashMap<String, (String, sandhill_proto::MeasureFacts)>> =
        RefCell::new(HashMap::new());
}

/// The design a Guide's Explore This Table left for `folder`'s session,
/// taken once: the table's file name and its facts.
pub fn take_pending_guide(folder: &str) -> Option<(String, sandhill_proto::MeasureFacts)> {
    PENDING_GUIDE.with(|p| p.borrow_mut().remove(folder))
}

/// Holds the design a Guide's Explore This Table filled in, until the
/// session's project opens (`Workbench::explore_from_guide`).
pub fn hold_guide(folder: String, file: String, facts: sandhill_proto::MeasureFacts) {
    PENDING_GUIDE.with(|p| p.borrow_mut().insert(folder, (file, facts)));
}

/// Whether `folder`'s session was started by New Table…, taken once.
pub fn take_pending_new_table(folder: &str) -> bool {
    PENDING_NEW_TABLE.with(|p| p.borrow_mut().remove(folder))
}

/// Welcome's New Table… (statistics phase 1, section 1's doors): a
/// session with no table, opened in the main window, which types its
/// first table as the session's own New Table… does.
pub fn new_table(w: &Welcome) {
    let e = w.explore;
    if e.opening.get_untracked() {
        return;
    }
    let Some(daemon) = w.daemon(LOCAL) else {
        w.problem.set(Some(
            "This Mac isn't connected yet. Try again in a moment.".into(),
        ));
        return;
    };
    w.clear_problem();
    e.opening.set(true);
    let generation = w.problem_generation();
    let started = daemon.call::<String>(Call::QuickStart {
        tables: Vec::new(),
        new_table: true,
    });
    let w = w.clone();
    e.task(async move {
        let started = started.await;
        e.opening.set(false);
        match started {
            Ok(folder) => {
                let folder = std::fs::canonicalize(&folder)
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or(folder);
                PENDING_NEW_TABLE.with(|p| p.borrow_mut().insert(folder.clone()));
                crate::shell::open_project(LOCAL, &folder);
            }
            Err(err) => w.report(generation, format!("{err:#}")),
        }
    });
}

/// The counts waiting for `folder`'s session, taken once.
pub fn take_pending_counts(folder: &str) -> Option<QuickArchiveCounts> {
    PENDING_COUNTS.with(|p| p.borrow_mut().remove(folder))
}

/// Opens an explored session's folder in the main window (`open_quick`),
/// with an archive's counts to combine once it has loaded.
pub fn open_quick(folder: String, counts: Option<QuickArchiveCounts>) {
    // The main window keeps a folder on this Mac by its canonical path.
    let folder = std::fs::canonicalize(&folder)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or(folder);
    if let Some(counts) = counts {
        PENDING_COUNTS.with(|p| p.borrow_mut().insert(folder.clone(), counts));
    }
    crate::shell::open_project(LOCAL, &folder);
}

/// Tables or archives chosen, dropped or dragged onto Welcome: Explore a
/// Table opens them (`quick_open`).
pub fn quick_open(w: &Welcome, paths: Vec<String>) {
    let e = w.explore;
    if e.opening.get_untracked() || e.archive_picker.with_untracked(Option::is_some) {
        return;
    }
    // A session saved as one file opens as the session it was (Q1217).
    let had = paths.len();
    let paths = super::one_file::take_session_files(paths);
    if paths.is_empty() && had > 0 {
        return;
    }
    let (tables, archives): (Vec<_>, Vec<_>) = paths
        .into_iter()
        .filter(|p| is_table(p) || is_archive(p))
        .partition(|p| is_table(p));
    if w.page.get_untracked() != Page::Explore {
        w.show_page(Page::Explore);
    }
    w.clear_problem();
    if tables.is_empty() && archives.is_empty() {
        w.problem.set(Some(TABLE_TYPES.into()));
        return;
    }
    if archives.is_empty() {
        open_selected(w, tables, Vec::new(), false);
        return;
    }
    let Some(daemon) = w.daemon(LOCAL) else {
        w.problem.set(Some(
            "This Mac isn't connected yet. Try again in a moment.".into(),
        ));
        return;
    };
    e.opening.set(true);
    let generation = w.problem_generation();
    let w = w.clone();
    e.task(async move {
        let picker = ArchivePicker::read(daemon, tables, archives, false).await;
        e.opening.set(false);
        match picker {
            Ok(picker) => e.archive_picker.set(Some(picker)),
            Err(err) => w.report(generation, format!("Could not read the archive: {err:#}")),
        }
    });
}

fn open_archive_selection(w: &Welcome, combine: bool) {
    let mut picker = None;
    w.explore.archive_picker.update(|p| picker = p.take());
    if let Some(picker) = picker {
        let (tables, archives, _) = picker.into_selection();
        open_selected(w, tables, archives, combine);
    }
}

fn open_selected(
    w: &Welcome,
    tables: Vec<String>,
    archives: Vec<QuickArchiveSelection>,
    combine: bool,
) {
    let Some(daemon) = w.daemon(LOCAL) else {
        w.problem.set(Some(
            "This Mac isn't connected yet. Try again in a moment.".into(),
        ));
        return;
    };
    let e = w.explore;
    e.opening.set(true);
    let generation = w.problem_generation();
    let started = if archives.is_empty() {
        futures_start(&daemon, tables)
    } else {
        let opened = daemon.call::<QuickArchiveOpened>(Call::QuickOpenArchives {
            project: None,
            tables,
            archives,
            combine,
        });
        Box::pin(async move { opened.await.map(|o| (o.folder, o.combine)) })
    };
    let w = w.clone();
    e.task(async move {
        let started = started.await;
        e.opening.set(false);
        match started {
            Ok((folder, counts)) => open_quick(folder, counts),
            Err(err) => w.report(generation, format!("{err:#}")),
        }
    });
}

type Started = std::pin::Pin<
    Box<dyn std::future::Future<Output = anyhow::Result<(String, Option<QuickArchiveCounts>)>>>,
>;

fn futures_start(daemon: &crate::daemon::Daemon, tables: Vec<String>) -> Started {
    let started = daemon.call::<String>(Call::QuickStart {
        tables,
        new_table: false,
    });
    Box::pin(async move { started.await.map(|folder| (folder, None)) })
}

/// Explore a Table's Choose Tables… (also the check aid's
/// `welcome explore-choose`, after a `pick`).
pub fn choose_tables(w: &Welcome) {
    let e = w.explore;
    let w = w.clone();
    e.task(async move {
        let dialog = nsh_core::file_dialog::OpenDialog::files()
            .multiple(true)
            .button_label("Open");
        let Ok(Some(paths)) = crate::checks::pick_paths(dialog).await else {
            return;
        };
        let tables = paths
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        quick_open(&w, tables);
    });
}

fn delete(w: &Welcome, path: String) {
    let Some(daemon) = w.daemon(LOCAL) else {
        return;
    };
    w.problem.set(None);
    let generation = w.problem_generation();
    let deleted = daemon.call::<sandhill_proto::Deleted>(Call::DeletePath {
        path: path.clone(),
        trash: true,
    });
    let e = w.explore;
    let w = w.clone();
    e.task(async move {
        let deleted = deleted.await;
        w.explore.deleting.set(None);
        match deleted {
            Ok(_) => {
                crate::settings::forget_quick_session(&path);
                w.bump();
            }
            Err(err) => w.report(generation, format!("Could not delete {path}: {err:#}")),
        }
    });
}

fn offer_row(title: &str, detail: &str) -> AnyElement {
    widgets::settings_row(title, Some(detail)).into_element()
}

/// Start → Explore a Table: a place to drop tables, and what can be made
/// from them.
pub fn page(w: &Welcome) -> AnyElement {
    let back = w.clone();
    let (title, line) = (
        "Explore a Table",
        "Look at a table of results, counts or enrichment terms and make the usual plots, or type your own measurements and compare groups, without setting up a project.",
    );
    let mut page = view()
        .w_full()
        .gap(px(look::GAP_12))
        .child(widgets::page_head(title, line));
    if let Some(line) = not_ready_line(w) {
        page = page.child(line);
    }
    page.child(drop_area(w))
        .child(widgets::settings_group(
            "Make Plots",
            vec![
                offer_row(
                    "From differential expression results",
                    "Volcano and MA plots, genes up and down, a top genes table and a heatmap.",
                ),
                offer_row(
                    "From counts or normalized expression",
                    "Library sizes, PCA, sample correlation, a heatmap of variable genes and one gene by group.",
                ),
                offer_row(
                    "From enrichment results",
                    "Dot and bar plots of the most significant terms.",
                ),
            ],
        ))
        .child(widgets::settings_group(
            "Compare Groups",
            vec![offer_row(
                "From your own measurements",
                "Type or paste a small table with New Table…: Sandhill asks what one row is, picks the test, draws every value and writes the methods.",
            )],
        ))
        .child(widgets::settings_group(
            "Find Changed Genes",
            vec![offer_row(
                "From raw counts and sample factors",
                "Compare groups with DESeq2, edgeR or limma-voom. Add a sample sheet or enter the factors yourself.",
            )],
        ))
        .child(widgets::settings_group(
            "Find Enriched Pathways",
            vec![offer_row(
                "From differential expression results",
                "Over-representation or GSEA on GO, KEGG, Reactome, WikiPathways, transcription factor targets or your own gene sets, human or mouse, with PubOmixR.",
            )],
        ))
        .child(
            view().flex_row().child(
                widgets::button("Back", None, Kind::Plain, Size::Row)
                    .on_press(move || back.show_page(Page::Analysis)),
            ),
        )
        .into_element()
}

/// The warning at the page's top when this Mac lacks what the plots need,
/// with the check started as the page shows.
fn not_ready_line(w: &Welcome) -> Option<View> {
    untracked(|| crate::welcome::ready::check(w));
    let w = w.clone();
    Some(view().child(dynamic(move || {
        let p = wp();
        let show = w.clone();
        crate::welcome::ready::not_ready(&w).then(|| {
            view()
                .flex_row()
                .items_center()
                .px(px(look::PANE_PAD_X))
                .gap(px(look::GAP_8))
                .child(
                    widgets::line("This Mac needs a few things before tables can be explored.")
                        .text_color(p.warn)
                        .flex_1(),
                )
                .child(
                    widgets::button("Open R and Python", None, Kind::Plain, Size::Row)
                        .on_press(move || crate::welcome::ready::show_explore_r(&show)),
                )
        })
    })))
}

/// The dashed box to drop a table on, or the archive checklist.
fn drop_area(w: &Welcome) -> AnyElement {
    let w = w.clone();
    dynamic(move || {
        let p = wp();
        let e = w.explore;
        if let Some(picker) = e.archive_picker.get() {
            let (open, combine) = (w.clone(), w.clone());
            return super::view::archive_view(
                &picker,
                move |a, m, on| {
                    e.archive_picker.update(|p| {
                        if let Some(p) = p {
                            p.tick(a, m, on)
                        }
                    })
                },
                move |on| {
                    e.archive_picker.update(|p| {
                        if let Some(p) = p {
                            p.tick_all(on)
                        }
                    })
                },
                move || e.archive_picker.set(None),
                move || open_archive_selection(&open, false),
                move || open_archive_selection(&combine, true),
            )
            .w_full()
            .p(px(look::PANE_PAD_X))
            .rounded(px(look::RADIUS))
            .border_1()
            .border_color(widgets::box_line())
            .into_element();
        }
        let opening = e.opening.get();
        let (drop, choose, new) = (w.clone(), w.clone(), w.clone());
        let hovered = signal(false);
        view()
            .w_full()
            .items_center()
            .gap(px(look::GAP_8))
            .py(px(28.0))
            .rounded(px(look::RADIUS))
            .border_2()
            .border_dashed()
            .border_color(widgets::box_line())
            .bg(move || {
                if hovered.get() {
                    look::accent_a(0.12)
                } else {
                    AdaptiveColor::new(transparent_black(), transparent_black())
                }
            })
            .on_file_drag_enter(move |_: &FileDragEvent| hovered.set(true))
            .on_file_drag_leave(move || hovered.set(false))
            .on_file_drop(move |ev: &FileDropEvent| {
                hovered.set(false);
                let tables = ev
                    .uris
                    .iter()
                    .filter_map(|uri| crate::welcome::file_url_path(uri))
                    .collect();
                quick_open(&drop, tables);
            })
            .child(icon("table", look::icon_large, p.muted))
            .child(widgets::line(if opening {
                "Opening files…"
            } else {
                "Drop a table or archive here"
            }))
            .child(widgets::small(
                "CSV, TSV, text and Excel, including gzip, ZIP and TAR, and sessions saved as one file",
                p.muted,
            ))
            .child(
                view()
                    .flex_row()
                    .gap(px(look::GAP_8))
                    .child(widgets::enabled(
                        widgets::button("Choose a File…", None, Kind::Plain, Size::Row)
                            .on_press(move || choose_tables(&choose)),
                        !opening,
                    ))
                    .child(widgets::enabled(
                        widgets::button("New Table…", None, Kind::Plain, Size::Row)
                            .test_id("explore-new-table")
                            .on_press(move || new_table(&new)),
                        !opening,
                    )),
            )
            .into_element()
    })
    .into_element()
}

/// Recent → Tables you explored: each kept session folder, or "Not found".
pub fn recent(w: &Welcome) -> Option<View> {
    let sessions = crate::settings::quick_sessions();
    if sessions.is_empty() {
        return None;
    }
    let p = wp();
    let e = w.explore;
    let actions = e.actions.get();
    let deleting = e.deleting.get();
    let count = sessions.len();
    let mut list = widgets::list_box();
    for (i, path) in sessions.into_iter().enumerate() {
        // Explored tables are on this Mac, which the app shares with its
        // daemon. Only kept sessions are listed: their folder's own name is
        // the one the user gave.
        let found = std::path::Path::new(&path).is_dir();
        let name = crate::panes::files::names::base_name(&path).to_string();
        let folder = std::path::Path::new(&path)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (open, more, forget) = (path.clone(), path.clone(), path.clone());
        let forget_w = w.clone();
        let mut row = view()
            .flex_row()
            .items_center()
            .group()
            .w_full()
            .min_h(move || px(look::row()))
            .px(px(look::PANE_PAD_X))
            .py(px(look::GAP_6))
            .gap(px(look::GAP_8))
            .rounded(px(look::CONTROL_RADIUS))
            .test_id(&format!("explored-{path}"))
            .child(icon("table", look::icon, p.muted))
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(look::GAP_2))
                    .child(widgets::line(name.clone()))
                    .child(widgets::small(
                        if found {
                            folder
                        } else {
                            "Not found: moved or deleted".into()
                        },
                        p.muted,
                    )),
            )
            .child(
                crate::welcome::projects::row_button("more", false, false, "More").on_press(
                    move || {
                        e.actions.update(|a| {
                            *a = if a.as_deref() == Some(&more) {
                                None
                            } else {
                                Some(more.clone())
                            }
                        });
                        e.deleting.set(None);
                    },
                ),
            )
            .child(
                crate::welcome::projects::row_close(!found, "Remove from this list").on_press(
                    move || {
                        crate::settings::forget_quick_session(&forget);
                        e.actions.set(None);
                        e.deleting.set(None);
                        forget_w.bump();
                    },
                ),
            );
        if found {
            row = row
                .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
                .on_press(move || open_quick(open.clone(), None));
        }
        let mut item = view().w_full().child(row);
        if deleting.as_deref() == Some(&path) {
            let (yes, delete_path) = (w.clone(), path.clone());
            let escape = e.deleting;
            look::on_escape(move || escape.set(None));
            item = item.child(
                view()
                    .flex_row()
                    .items_center()
                    .bg(wp().ink(look::ROW_HOVER))
                    .px(px(look::PANE_PAD_X))
                    .pb(px(look::GAP_8))
                    .gap(px(look::GAP_8))
                    .child(widgets::line(format!("Delete {name}?")).flex_1())
                    .child(
                        widgets::button("Cancel", None, Kind::Plain, Size::Row)
                            .on_press(move || e.deleting.set(None)),
                    )
                    .child(
                        widgets::button("Delete", None, Kind::Danger, Size::Row)
                            .on_press(move || delete(&yes, delete_path.clone())),
                    ),
            );
        } else if actions.as_deref() == Some(&path) {
            let (reveal, project, forget, ask) =
                (path.clone(), path.clone(), path.clone(), path.clone());
            let forget_w = w.clone();
            let mut buttons = view()
                .flex_row()
                .flex_wrap()
                .px(px(look::PANE_PAD_X))
                .pb(px(look::GAP_8))
                .gap(px(look::GAP_8));
            if found {
                buttons = buttons
                    .child(
                        widgets::button("Show in Finder", None, Kind::Plain, Size::Row).on_press(
                            move || {
                                let path = reveal.clone();
                                e.task(async move {
                                    let _ = reveal_path(std::path::PathBuf::from(path)).await;
                                });
                            },
                        ),
                    )
                    .child(
                        widgets::button("Open as Project", None, Kind::Plain, Size::Row)
                            .on_press(move || crate::shell::open_project(LOCAL, &project)),
                    );
            }
            buttons = buttons.child(
                widgets::button("Remove from List", None, Kind::Plain, Size::Row).on_press(
                    move || {
                        crate::settings::forget_quick_session(&forget);
                        e.actions.set(None);
                        forget_w.bump();
                    },
                ),
            );
            if found {
                buttons = buttons.child(
                    widgets::button("Delete…", None, Kind::Plain, Size::Row).on_press(move || {
                        e.deleting.set(Some(ask.clone()));
                        e.actions.set(None);
                    }),
                );
            }
            item = item.child(buttons);
        }
        if i + 1 < count {
            item = item.child(
                view()
                    .h(px(1.0))
                    .mx(px(look::PANE_PAD_X))
                    .bg(widgets::box_line()),
            );
        }
        list = list.child(item);
    }
    Some(
        view()
            .gap(px(look::GAP_6))
            .child(widgets::group_title("Tables you explored"))
            .child(list),
    )
}
