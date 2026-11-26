//! Reading a data file into a live R or Python session, as today's app
//! does it:
//!
//! - **The CSV question** (`app/src/editor/delimited.rs`,
//!   `docs/decisions/files.md`): a CSV or TSV opened from the tree first
//!   asks how. The file's icon, name, then folder · size · kind; two
//!   choices, View as text and Import into a live session (the live R and
//!   Python sessions listed under it, Copy Code and Insert into Document as
//!   links there); one primary button named for the choice. Above 5 MB
//!   with a live session, Import is picked.
//! - **The import card** (`app/src/editor/import_dialog.rs`): the file, the
//!   variable's name and the code it will run, then Copy Code, Insert into
//!   Document, Cancel and Import, which runs the code in the session like
//!   any other run, so it shows in the Console. Variables' Import button
//!   opens the same card ([`open_import`]).
//!
//! Insert into Document puts the code at the caret of the shown script or
//! the notebook's current code cell, as today's (dimmed when there is
//! none).

use std::cell::RefCell;
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{Call, FileBytes, KernelspecInfo, RunStarted, SessionInfo, SessionStatus};

use crate::icons::{file_icon, folder_icon, picture};
use crate::layout::{ConsoleTab, Panel};
use crate::look::{self, palette};
use crate::panes::side::variables::import_code::{
    generated_import_code, importable, imports_for, valid_variable, variable_name,
};
use crate::welcome::widgets::{Kind, Size, button};
use crate::workbench::Workbench;

/// Up to 5 MB a CSV opens as editable text.
pub const TEXT_LIMIT: u64 = 5_000_000;

/// What the question's main button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Text,
    Import,
}

/// Up to 5 MB the text opens editable, so it comes first; above that it is
/// a read-only start, and a live session can read the whole file.
pub fn first_choice(size: Option<u64>, sessions: usize) -> Choice {
    if size.is_some_and(|size| size > TEXT_LIMIT) && sessions > 0 {
        Choice::Import
    } else {
        Choice::Text
    }
}

/// The CSV question, while it is asked.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub path: String,
    pub rel: String,
    pub size: Option<u64>,
    pub sessions: Vec<SessionInfo>,
    pub selected: Option<String>,
    pub choice: Choice,
    pub loading: bool,
    pub error: Option<String>,
}

/// The import card, while it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// Which of the language's imports.
    pub kind: usize,
    pub language: String,
    pub session: Option<String>,
    /// The session's folder, which paths in the code are relative to.
    pub cwd: Option<String>,
    pub file: String,
    pub running: bool,
    pub error: Option<String>,
}

/// The question's and the card's state, kept in the project's workbench.
#[derive(Clone)]
pub struct Imports {
    pub question: Signal<Option<Question>>,
    pub card: Signal<Option<Card>>,
    /// The card's variable name.
    pub name: Signal<String>,
    /// The card's file (or 10x folder): chosen, or typed on a server.
    pub file: Signal<String>,
    /// A CSV to open as text without asking (the question's answer).
    as_text: Rc<RefCell<Option<String>>>,
    /// On a server: Sandhill's own chooser over the project window, in its
    /// file mode asking for the card's file (Juanjose, 2026-11-18), or for the
    /// folder plots are saved in.
    pub chooser: Signal<Option<crate::welcome::folder_dialog::FolderDialog>>,
}

impl Imports {
    pub fn new() -> Self {
        Self {
            question: signal(None),
            card: signal(None),
            name: signal(String::new()),
            file: signal(String::new()),
            as_text: Rc::default(),
            chooser: signal(None),
        }
    }
}

impl Default for Imports {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether `rel`, a CSV or TSV, opens as text now (the question was
/// answered View as text); otherwise the question is asked and `false`
/// returned. The workbench asks this before opening one.
pub fn opens_as_text(wb: &Workbench, rel: &str) -> bool {
    let answered = wb.imports.as_text.borrow_mut().take();
    if answered.as_deref() == Some(rel) {
        return true;
    }
    ask(wb, rel.to_string());
    false
}

/// A session's name as the Console writes it: "R 4.6.2 · Ark", "Python
/// 3.12 (omicverse)" (`app/src/panes/machine.rs` `session_label`).
pub fn session_label(session: &SessionInfo, specs: &[KernelspecInfo]) -> String {
    let spec = specs.iter().find(|k| k.name == session.kernel);
    sandhill_proto::kernel_label(
        &session.language,
        session
            .language_version
            .as_deref()
            .or_else(|| spec.and_then(|k| k.version.as_deref())),
        spec.and_then(|k| k.env.as_deref()),
        r_engine(session, spec).as_deref(),
    )
}

fn r_engine(session: &SessionInfo, spec: Option<&KernelspecInfo>) -> Option<String> {
    if sandhill_proto::language_label(&session.language) != "R" {
        return None;
    }
    if let Some(engine) = spec.and_then(|k| k.engine.clone()) {
        return Some(engine);
    }
    let name = session.kernel.to_ascii_lowercase();
    let display = spec.map_or(String::new(), |k| k.display_name.to_ascii_lowercase());
    if name.contains("ark") || display.contains("ark") {
        Some("Ark".into())
    } else if display.contains("irkernel")
        || name == "ir"
        || name.starts_with("ir-")
        || name.starts_with("ir_")
        || (name.starts_with("conda-") && name.ends_with("-r"))
    {
        Some("IRkernel".into())
    } else {
        None
    }
}

/// A session in the question's list: its name, "Session 2" when its
/// language has several, where it runs, and "(busy)".
pub fn import_session_label(
    session: &SessionInfo,
    sessions: &[SessionInfo],
    specs: &[KernelspecInfo],
) -> String {
    let mut label = session_label(session, specs);
    let mut total = 0;
    let mut ordinal = 0;
    for candidate in sessions {
        if candidate.language.eq_ignore_ascii_case(&session.language) {
            total += 1;
            if candidate.id == session.id {
                ordinal = total;
            }
        }
    }
    if total > 1 {
        label.push_str(&format!(" · Session {ordinal}"));
    }
    let context = session
        .project
        .as_deref()
        .filter(|project| !project.is_empty())
        .and_then(|project| {
            let name = crate::panes::files::names::base_name(project);
            if session.cwd == project {
                Some(name.to_string())
            } else {
                session
                    .cwd
                    .strip_prefix(&format!("{project}/"))
                    .map(|rel| format!("{name}/{rel}"))
            }
        })
        .unwrap_or_else(|| session.cwd.clone());
    if !context.is_empty() {
        label.push_str(" · ");
        label.push_str(&context);
    }
    if session.pending_runs > 0 {
        label.push_str(" (busy)");
    }
    label
}

/// Sizes as today's Git pane and this question write them: 1024s, one
/// decimal under 10.
pub fn file_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut value = bytes as f64 / 1024.;
    let mut unit = 0;
    while value >= 1024. && unit < units.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    if value < 10. {
        format!("{value:.1} {}", units[unit])
    } else {
        format!("{} {}", value.round(), units[unit])
    }
}

fn tab_separated(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    path.ends_with(".tsv") || path.ends_with(".tab")
}

/// Asks how to open a CSV or TSV: its size and the live sessions first.
pub fn ask(wb: &Workbench, rel: String) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let path = format!("{}/{rel}", project.trim_end_matches('/'));
    wb.imports.question.set(Some(Question {
        path: path.clone(),
        rel: rel.clone(),
        size: None,
        sessions: Vec::new(),
        selected: None,
        choice: Choice::Text,
        loading: true,
        error: None,
    }));
    // The original byte API reports the full size even on daemons whose
    // StatFiles answer predates its size.
    let stat = daemon.call::<FileBytes>(Call::ReadBytes {
        path: path.clone(),
        offset: 0,
        limit: Some(0),
    });
    let sessions = daemon.call::<Vec<SessionInfo>>(Call::ListSessions);
    let question = wb.imports.question;
    wb.task(async move {
        let (stat, sessions) = (stat.await, sessions.await);
        question.update(|q| {
            let Some(q) = q.as_mut().filter(|q| q.path == path) else {
                return;
            };
            q.loading = false;
            match stat {
                Ok(stat) if stat.offset == 0 && stat.data.is_empty() => q.size = Some(stat.size),
                Ok(_) => q.error = Some("Invalid file metadata response".into()),
                Err(err) => q.error = Some(format!("Could not inspect file: {err:#}")),
            }
            match sessions {
                Ok(sessions) => {
                    q.sessions = sessions
                        .into_iter()
                        .filter(|s| {
                            s.status == SessionStatus::Running
                                && matches!(
                                    s.language.to_ascii_lowercase().as_str(),
                                    "r" | "python"
                                )
                        })
                        .collect();
                    q.selected = q.sessions.first().map(|s| s.id.clone());
                }
                Err(err) => q.error = Some(format!("Could not list live sessions: {err:#}")),
            }
            q.choice = first_choice(q.size, q.sessions.len());
        });
    });
}

/// The question's primary button: open the text, or the import card.
pub fn answer(wb: &Workbench) {
    let Some(q) = wb.imports.question.get_untracked() else {
        return;
    };
    if q.loading {
        return;
    }
    match q.choice {
        Choice::Text => {
            if q.size.is_none() {
                return;
            }
            wb.imports.question.set(None);
            *wb.imports.as_text.borrow_mut() = Some(q.rel.clone());
            wb.open_file(q.rel);
        }
        Choice::Import => {
            let Some(session) = q
                .sessions
                .iter()
                .find(|s| Some(s.id.as_str()) == q.selected.as_deref())
                .cloned()
            else {
                return;
            };
            wb.imports.question.set(None);
            open_import(wb, q.path, Some(session));
        }
    }
}

/// The code the question's links copy: the session's first import, for
/// the file.
fn question_code(q: &Question) -> Option<String> {
    let session = q
        .sessions
        .iter()
        .find(|s| Some(s.id.as_str()) == q.selected.as_deref())?;
    let language = session.language.to_ascii_lowercase();
    let kind = imports_for(&language).first()?;
    Some(generated_import_code(
        &language,
        kind,
        &q.path,
        Some(&session.cwd),
        &variable_name(&q.path),
    ))
}

/// Opens the import card for `path` in `session` (Python or R, live), with
/// the first way to read it that fits.
pub fn open_import(wb: &Workbench, path: String, session: Option<SessionInfo>) {
    let language = session
        .as_ref()
        .map(|s| s.language.to_ascii_lowercase())
        .unwrap_or_else(|| "python".into());
    if session
        .as_ref()
        .is_some_and(|s| s.status != SessionStatus::Running)
        || imports_for(&language).is_empty()
    {
        wb.notice
            .problem("Import requires an existing live R or Python session");
        return;
    }
    let Some(kind) = imports_for(&language)
        .iter()
        .position(|kind| importable(kind, &path))
    else {
        return;
    };
    let (session, cwd) = session.map_or((None, None), |s| (Some(s.id), Some(s.cwd)));
    show_card(
        wb,
        Card {
            kind,
            language,
            session,
            cwd,
            file: path,
            running: false,
            error: None,
        },
    );
}

/// Shows the card for a chosen file, its variable named after it.
fn show_card(wb: &Workbench, card: Card) {
    batch(|| {
        wb.imports.name.set(variable_name(&card.file));
        wb.imports.file.set(card.file.clone());
        wb.imports.card.set(Some(card));
    });
}

/// Whether the way to read takes this file (or, for 10x output, folder).
fn fits(
    kind: &crate::panes::side::variables::import_code::ImportKind,
    file: &str,
    local: bool,
) -> bool {
    importable(kind, file) || (kind.folder && (!local || std::path::Path::new(file).is_dir()))
}

/// Variables' Import: one of the session's ways to read a dataset, then
/// the file asked for as Open Folder asks for a folder (the system's window
/// on this Mac, Sandhill's own chooser in its file mode on a server), then
/// the card.
pub fn choose_file(wb: &Workbench, session: SessionInfo, kind: usize) {
    let language = session.language.to_ascii_lowercase();
    if imports_for(&language).get(kind).is_none() {
        return;
    }
    let card = Card {
        kind,
        language,
        session: Some(session.id.clone()),
        cwd: Some(session.cwd.clone()),
        file: String::new(),
        running: false,
        error: None,
    };
    choose_path(wb, card);
}

/// Asks for the card's file (again, for Choose Another…).
fn choose_path(wb: &Workbench, card: Card) {
    let reads = &imports_for(&card.language)[card.kind];
    if wb.host != sandhill_link::LOCAL {
        let Some(daemon) = wb.daemon() else {
            show_card(wb, card);
            return;
        };
        // As today's: the file the import reads (or a 10x folder), from the
        // session's folder, with the project among the places.
        let title = format!(
            "{} into {}",
            reads.label.trim_end_matches('…'),
            language_name(&card.language)
        );
        let start = card.cwd.clone().or_else(|| wb.project_path());
        let places = wb
            .project_path()
            .into_iter()
            .map(|project| crate::welcome::folder_dialog::Place {
                label: project.rsplit('/').next().unwrap_or(&project).to_string(),
                path: project,
            })
            .collect();
        let chooser = wb.imports.chooser;
        let wb2 = wb.clone();
        let dialog = crate::welcome::folder_dialog::FolderDialog::new(
            daemon,
            title,
            "Choose".into(),
            start,
            places,
            Rc::new(move |picked: Option<String>| {
                chooser.set(None);
                if let Some(file) = picked {
                    show_card(
                        &wb2,
                        Card {
                            file,
                            ..card.clone()
                        },
                    );
                }
            }),
        )
        .files(move |name| importable(reads, name), reads.folder);
        chooser.set(Some(dialog));
        return;
    }
    let dialog = if reads.folder {
        nsh_core::file_dialog::OpenDialog::files_and_folders()
    } else {
        nsh_core::file_dialog::OpenDialog::files()
    };
    let dialog = dialog
        .directory(
            card.cwd
                .clone()
                .or_else(|| wb.project_path())
                .unwrap_or_default(),
        )
        .filter(nsh_core::file_dialog::FileFilter::new(
            reads.label,
            reads.exts.iter().copied(),
        ));
    let answer = crate::checks::pick_paths(dialog);
    let wb2 = wb.clone();
    wb.task(async move {
        if let Ok(Some(paths)) = answer.await
            && let Some(file) = paths.first()
        {
            show_card(
                &wb2,
                Card {
                    file: file.to_string_lossy().into_owned(),
                    error: None,
                    ..card
                },
            );
        }
    });
}

/// What the card would run now for `file`, and whether the name is a bad
/// one.
pub fn import_code(card: &Card, file: &str, typed: &str) -> (String, bool) {
    let kind = &imports_for(&card.language)[card.kind];
    let typed = typed.trim().to_string();
    let named = kind.named(file);
    let bad = named && !typed.is_empty() && !valid_variable(&typed, &card.language);
    let name = if typed.is_empty() {
        "data".to_string()
    } else {
        typed
    };
    (
        generated_import_code(&card.language, kind, file, card.cwd.as_deref(), &name),
        bad,
    )
}

/// Import: runs the code in the session, once it is free.
pub fn run_import(wb: &Workbench) {
    if !wb.trusted() {
        wb.notice
            .notice(crate::window::restricted_text("import data"));
        wb.asking_trust.set(true);
        return;
    }
    let (Some(daemon), Some(card)) = (wb.daemon(), wb.imports.card.get_untracked()) else {
        return;
    };
    let file = wb.imports.file.get_untracked();
    let local = wb.host == sandhill_link::LOCAL;
    if file.trim().is_empty() || !fits(&imports_for(&card.language)[card.kind], &file, local) {
        return;
    }
    let (code, bad) = import_code(&card, file.trim(), &wb.imports.name.get_untracked());
    if bad || card.running {
        return;
    }
    let Some(session) = card.session.clone() else {
        return;
    };
    wb.imports.card.update(|c| {
        if let Some(c) = c {
            c.running = true;
            c.error = None;
        }
    });
    let cards = wb.imports.card;
    let workbench = wb.clone();
    wb.task(async move {
        let started = async {
            let sessions = daemon.call::<Vec<SessionInfo>>(Call::ListSessions).await?;
            let live = sessions
                .iter()
                .find(|s| s.id == session && s.status == SessionStatus::Running)
                .ok_or_else(|| {
                    anyhow::anyhow!("The selected session has ended; choose a live session")
                })?;
            if live.pending_runs > 0 {
                anyhow::bail!("The selected session is busy; wait for it to finish and try again");
            }
            daemon
                .call_in_order::<RunStarted>(Call::Execute {
                    session: session.clone(),
                    code,
                    cell: None,
                    quiet: false,
                    by: None,
                })
                .await
        }
        .await;
        match started {
            Ok(_) => {
                // The kernel may report an error after it accepts the run.
                let layout = workbench.layout;
                layout.reveal_middle();
                layout.show_console.set(true);
                layout.reveal(Panel::Console);
                workbench.bottom.tab.set(ConsoleTab::Console);
                workbench
                    .bottom
                    .console
                    .follow_document(&workbench, session);
                cards.set(None);
            }
            Err(err) => cards.update(|c| {
                if let Some(c) = c {
                    c.running = false;
                    c.error = Some(format!("Could not import: {err:#}"));
                }
            }),
        }
    });
}

// ---- The cards ----------------------------------------------------------

/// The question and the card, over the project when asked.
pub fn cards(wb: &Workbench) -> AnyElement {
    let (question, card) = (wb.imports.question, wb.imports.card);
    let chooser = wb.imports.chooser;
    let (q_wb, c_wb) = (wb.clone(), wb.clone());
    view()
        .absolute()
        .inset_0()
        .style_when(
            move || {
                question.with(Option::is_none)
                    && card.with(Option::is_none)
                    && chooser.with(Option::is_none)
            },
            |s| s.hidden(),
        )
        .child(dynamic(move || {
            chooser
                .get()
                .map(|d| crate::welcome::folder_dialog::card(&d))
        }))
        .child(when(
            move || question.with(Option::is_some),
            move || backdrop(q_wb.imports.question, question_card(&q_wb)),
        ))
        .child(when(
            move || card.with(Option::is_some),
            move || backdrop(c_wb.imports.card, import_card(&c_wb)),
        ))
        .into_element()
}

/// The shade over the window; a click on it, or Escape, closes the card.
fn backdrop<T: Clone + 'static>(open: Signal<Option<T>>, card: View) -> View {
    let p = palette();
    on_key("escape", move |_| open.set(None));
    view()
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .bg(p.shadow.opacity(0.35))
        .on_press(move || open.set(None))
        .child(
            card.rounded(px(look::RADIUS))
                .bg(p.panel)
                .border_1()
                .border_color(p.glass_edge)
                .shadow_lg()
                .text_color(p.text)
                .text_size(move || px(look::small()))
                // A press inside stays inside.
                .on_press(|| {}),
        )
}

fn link(label: &str, enabled: bool) -> View {
    let p = palette();
    view().child(
        text(label.to_string())
            .text_size(move || px(look::small()))
            .text_color(if enabled { p.accent } else { p.faint }),
    )
}

/// One choice of the question: a radio mark, a title, one line.
fn option(id: &str, picked: bool, enabled: bool, title: &str, detail: String) -> View {
    let p = palette();
    let mut row = view()
        .w_full()
        .p(px(look::GAP_8))
        .gap(px(look::GAP_2))
        .rounded(px(look::CONTROL_RADIUS))
        .border_1()
        .border_color(if picked { p.accent } else { p.line })
        .test_id(id)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(
                    view()
                        .size(px(12.0))
                        .flex_none()
                        .rounded_full()
                        .border_1()
                        .border_color(if picked { p.accent } else { p.muted })
                        .bg(if picked {
                            p.accent
                        } else {
                            AdaptiveColor::new(transparent_black(), transparent_black())
                        }),
                )
                .child(text(title.to_string()).text_color(p.text)),
        )
        .child(text(detail).pl(px(16.0)).text_color(p.muted));
    if enabled {
        row = row
            .cursor_pointer()
            .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)));
    } else {
        row = row.opacity(0.5);
    }
    row
}

fn question_card(wb: &Workbench) -> View {
    let question = wb.imports.question;
    let wb = wb.clone();
    view()
        .w(px(520.0))
        .max_h(relative(0.9))
        .p(px(20.0))
        .gap(px(look::GAP_12))
        .test_id("csv-question")
        .child(dynamic(move || {
            question
                .get()
                .map(|q| question_body(&wb, &q))
                .unwrap_or_else(view)
        }))
}

fn question_body(wb: &Workbench, q: &Question) -> View {
    let p = palette();
    let question = wb.imports.question;
    let text_ok = !q.loading && q.size.is_some();
    let import_ok = !q.loading && q.selected.is_some();
    let name = crate::panes::files::names::base_name(&q.rel).to_string();
    let mut facts = Vec::new();
    if let Some((folder, _)) = q.rel.rsplit_once('/') {
        facts.push(folder.to_string());
    }
    facts.push(match q.size {
        Some(size) => file_size(size),
        None if q.loading => "Checking…".into(),
        None => "Size unavailable".into(),
    });
    facts.push(
        if tab_separated(&q.path) {
            "Tab-separated"
        } else {
            "Comma-separated"
        }
        .into(),
    );
    let large = q.size.is_some_and(|size| size > TEXT_LIMIT);
    let no_sessions = !q.loading && q.sessions.is_empty();
    let choose = move |choice: Choice| {
        question.update(|q| {
            if let Some(q) = q
                && (choice == Choice::Text || !q.sessions.is_empty())
            {
                q.choice = choice;
            }
        })
    };
    let mut body = view()
        .gap(px(look::GAP_12))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .pb(px(look::GAP_4))
                .child(picture(&file_icon(&q.path), look::ICON_LARGE))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            text(name)
                                .text_size(move || px(look::title()))
                                .font_weight(FontWeight::SEMIBOLD)
                                .number_of_lines(1),
                        )
                        .child(
                            text(facts.join(" · "))
                                .text_color(p.muted)
                                .number_of_lines(1),
                        ),
                ),
        )
        .child(
            option(
                "csv-choose-text",
                q.choice == Choice::Text,
                true,
                "View as text",
                if large {
                    "First 5 MB, read-only.".into()
                } else {
                    "Edit the file.".into()
                },
            )
            .on_press(move || choose(Choice::Text)),
        );
    let mut import = option(
        "csv-choose-import",
        q.choice == Choice::Import,
        !no_sessions,
        "Import into a live session",
        if no_sessions {
            "No live R or Python session. Start one in the Console first.".into()
        } else {
            "Reads the whole file into R or Python.".into()
        },
    );
    if !no_sessions {
        import = import.on_press(move || choose(Choice::Import));
    }
    if q.choice == Choice::Import {
        let specs = wb.kernels.get_untracked();
        let mut list = view().pl(px(20.0)).pt(px(look::GAP_6)).gap(px(look::GAP_2));
        for session in &q.sessions {
            let id = session.id.clone();
            let selected = q.selected.as_deref() == Some(id.as_str());
            let mark = if session.language.eq_ignore_ascii_case("r") {
                "lang/r"
            } else {
                "lang/python"
            };
            list = list.child(
                view()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .min_w(px(0.0))
                    .h(move || px(look::row()))
                    .px(px(look::GAP_8))
                    .gap(px(look::GAP_4))
                    .rounded(px(look::CONTROL_RADIUS))
                    .cursor_pointer()
                    .bg(if selected {
                        p.accent_a(0.15)
                    } else {
                        AdaptiveColor::new(transparent_black(), transparent_black())
                    })
                    .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                    .on_press(move || {
                        question.update(|q| {
                            if let Some(q) = q {
                                q.selected = Some(id.clone());
                            }
                        })
                    })
                    .child(picture(mark, look::ICON))
                    .child(
                        text(import_session_label(session, &q.sessions, &specs))
                            .flex_1()
                            .min_w(px(0.0))
                            .number_of_lines(1),
                    ),
            );
        }
        let code = question_code(q);
        let insert_code = code.clone();
        import = import.child(scroll().max_h(px(180.0)).child(list)).child(
            view()
                .flex_row()
                .pl(px(20.0))
                .pt(px(look::GAP_4))
                .gap(px(look::GAP_8))
                .child(
                    link("Copy Code", import_ok)
                        .test_id("csv-copy")
                        .cursor_pointer()
                        .on_press({
                            let wb = wb.clone();
                            move || {
                                if let Some(code) = code.clone() {
                                    drop(set_clipboard(code));
                                    wb.notice.notice("Copied import code.");
                                }
                            }
                        }),
                )
                .child({
                    let insertable = import_ok && wb.insertion_editor().is_some();
                    let (wb, code) = (wb.clone(), insert_code);
                    link("Insert into Document", insertable)
                        .test_id("csv-insert")
                        .style_when(move || insertable, |s| s.cursor_pointer())
                        .on_press(move || {
                            if insertable
                                && let Some(code) = code.clone()
                                && wb.insert_into_document(&code)
                            {
                                wb.imports.question.set(None);
                            }
                        })
                }),
        );
    }
    body = body.child(import);
    if let Some(error) = &q.error {
        body = body.child(text(error.clone()).text_color(p.err));
    }
    let (primary, primary_ok) = match q.choice {
        Choice::Text => ("Open Text", text_ok),
        Choice::Import => ("Import…", import_ok),
    };
    let go = wb.clone();
    let mut primary_button = button(primary, None, Kind::Primary, Size::Card).test_id("csv-open");
    if primary_ok {
        primary_button = primary_button.on_press(move || answer(&go));
    } else {
        primary_button = primary_button.opacity(0.5);
    }
    body.child(
        view()
            .flex_row()
            .pt(px(look::GAP_6))
            .justify_end()
            .gap(px(look::GAP_8))
            .child(
                button("Cancel", None, Kind::Plain, Size::Card)
                    .test_id("csv-cancel")
                    .on_press(move || question.set(None)),
            )
            .child(primary_button),
    )
}

fn language_name(language: &str) -> &'static str {
    if language == "r" { "R" } else { "Python" }
}

/// The chosen file, the variable's name and the code.
fn import_card(wb: &Workbench) -> View {
    let card = wb.imports.card;
    let wb = wb.clone();
    view()
        .w(px(560.0))
        .max_w(relative(0.9))
        .max_h(relative(0.9))
        .p(px(20.0))
        .test_id("import-card")
        .child(dynamic(move || {
            card.get().map(|c| card_body(&wb, &c)).unwrap_or_else(view)
        }))
}

fn card_body(wb: &Workbench, c: &Card) -> View {
    let p = palette();
    let kind = &imports_for(&c.language)[c.kind];
    let name = wb.imports.name;
    let file = wb.imports.file;
    let local = wb.host == sandhill_link::LOCAL;
    let restricted = !wb.trusted();
    let card_now = c.clone();
    let code = computed(move || import_code(&card_now, file.get().trim(), &name.get()));
    let reads = kind;
    let fitting = computed(move || {
        let f = file.get();
        !f.trim().is_empty() && fits(reads, f.trim(), local)
    });
    let named = kind.named(&c.file) || c.file.is_empty();
    let again = (wb.clone(), c.clone());
    let file_row = if local {
        let shown = c.file.clone();
        let file_name = shown
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string();
        let mark = if !importable(kind, &shown) {
            folder_icon(&file_name)
        } else {
            file_icon(&file_name)
        };
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(look::GAP_4))
                    .child(picture(&mark, look::ICON))
                    .child(
                        text(shown)
                            .flex_1()
                            .min_w(px(0.0))
                            .font_family(look::mono_family)
                            .text_color(p.muted)
                            .number_of_lines(1)
                            .text_overflow(nsh_core::EllipsizeMode::Middle),
                    ),
            )
            .child(
                button("Choose Another…", None, Kind::Plain, Size::Row)
                    .test_id("import-change")
                    .on_press(move || {
                        let (wb, card) = (again.0.clone(), again.1.clone());
                        wb.imports.card.set(None);
                        choose_path(&wb, card);
                    }),
            )
    } else {
        view().flex_row().items_center().gap(px(look::GAP_8)).child(
            crate::welcome::widgets::field(file, "File or folder on the server")
                .flex_1()
                .test_id("import-path"),
        )
    };
    let exts = kind
        .exts
        .iter()
        .filter(|ext| **ext != "gz")
        .map(|ext| format!(".{ext}"))
        .collect::<Vec<_>>()
        .join(", ");
    let wrong = format!(
        "{} doesn't read this. Choose a {exts} file{}.",
        kind.function,
        if kind.folder {
            ", or a folder of 10x output"
        } else {
            ""
        },
    );
    let mut body = view()
        .gap(px(look::GAP_12))
        .child(
            text(format!(
                "{} into {}",
                kind.label.trim_end_matches('…'),
                language_name(&c.language)
            ))
            .text_size(move || px(look::title()))
            .font_weight(FontWeight::SEMIBOLD),
        )
        .child(file_row)
        .child(when(
            move || !fitting.get() && !file.get().trim().is_empty(),
            move || text(wrong.clone()).text_color(p.err),
        ));
    if named {
        let language = c.language.clone();
        body = body
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_8))
                    .child(text("Name").w(px(50.0)).text_color(p.muted))
                    .child(
                        crate::welcome::widgets::field(name, "data")
                            .flex_1()
                            .test_id("import-name"),
                    ),
            )
            .child(when(
                move || code.get().1,
                move || {
                    text(format!(
                        "That isn't a {} variable name",
                        language_name(&language)
                    ))
                    .text_color(p.err)
                },
            ))
            .child(
                text("Existing variables are protected. Choose a new name if this name is already in use.")
                    .text_color(p.muted),
            );
    } else {
        body = body.child(
            text("Loading R data can replace existing variables with the same names.")
                .text_color(p.warn),
        );
    }
    body = body.child(
        view()
            .p(px(look::GAP_8))
            .rounded(px(look::CODE_RADIUS))
            .bg(p.chunk)
            .child(
                text(move || code.get().0)
                    .font_family(look::mono_family)
                    .text_size(move || px(look::code()))
                    .select_text(),
            ),
    );
    if let Some(err) = &c.error {
        body = body.child(text(err.clone()).text_color(p.err));
    }
    if restricted || c.session.is_none() {
        body = body.child(
            text(if restricted {
                crate::window::restricted_text("import data")
            } else {
                "Select a live Python session in the Console, then reopen this import.".into()
            })
            .text_color(p.muted),
        );
    }
    let running = c.running;
    let no_session = c.session.is_none();
    let copy_wb = wb.clone();
    let insert_wb = wb.clone();
    let run_wb = wb.clone();
    let card = wb.imports.card;
    let disabled = move |b: View, off: bool| if off { b.opacity(0.5) } else { b };
    body.child(
        view()
            .flex_row()
            .justify_end()
            .gap(px(look::GAP_8))
            .child(dynamic(move || {
                let blocked = code.get().1 || running || !fitting.get();
                let copy = copy_wb.clone();
                let mut copy_button =
                    disabled(button("Copy Code", None, Kind::Plain, Size::Row), blocked)
                        .test_id("import-copy");
                if !blocked {
                    copy_button = copy_button.on_press(move || {
                        drop(set_clipboard(code.get_untracked().0));
                        copy.notice.notice("Copied import code.");
                    });
                }
                let off = blocked || restricted || no_session;
                let run = run_wb.clone();
                let mut import_button =
                    disabled(button("Import", None, Kind::Primary, Size::Row), off)
                        .test_id("import-run");
                if !off {
                    import_button = import_button.on_press(move || run_import(&run));
                }
                view()
                    .flex_row()
                    .gap(px(look::GAP_8))
                    .child(copy_button)
                    .child({
                        let insert_wb = insert_wb.clone();
                        let off = blocked || insert_wb.insertion_editor().is_none();
                        let mut insert = disabled(
                            button("Insert into Document", None, Kind::Plain, Size::Row),
                            off,
                        )
                        .test_id("import-insert");
                        if !off {
                            insert = insert.on_press(move || {
                                if insert_wb.insert_into_document(&code.get_untracked().0) {
                                    insert_wb.imports.card.set(None);
                                }
                            });
                        }
                        insert
                    })
                    .child(
                        button("Cancel", None, Kind::Plain, Size::Row)
                            .test_id("import-cancel")
                            .on_press(move || card.set(None)),
                    )
                    .child(import_button)
            })),
    )
}

/// The check aid's commands (`src/checks.rs`):
///
/// - `csv-choose text|import`, `csv-session N` (from 1), `csv-open` (the
///   primary button), `csv-cancel`, `csv-state` (log the question);
/// - `import-name NAME`, `import-file PATH` (a server's typed path),
///   `import-run`, `import-cancel`, `import-state`;
/// - `import-start N`: Variables' Import menu's way N (from 1), for the
///   Console's session.
pub(crate) fn checks(
    wb: &Workbench,
    command: &str,
    arg: &str,
) -> Option<Result<Option<String>, String>> {
    let question = wb.imports.question;
    let run = || -> Result<Option<String>, String> {
        match command {
            "csv-choose" => question.update(|q| {
                if let Some(q) = q {
                    q.choice = if arg == "import" {
                        Choice::Import
                    } else {
                        Choice::Text
                    };
                }
            }),
            "csv-session" => {
                let n: usize = arg.parse().unwrap_or(1);
                question.update(|q| {
                    if let Some(q) = q {
                        q.selected = q.sessions.get(n.saturating_sub(1)).map(|s| s.id.clone());
                    }
                });
            }
            "csv-open" => answer(wb),
            "csv-cancel" => question.set(None),
            // The Import choice's Insert into Document link.
            "csv-insert" => {
                let code = question
                    .with_untracked(|q| q.as_ref().and_then(question_code))
                    .ok_or("no import code")?;
                if !wb.insert_into_document(&code) {
                    return Err("nowhere to insert".into());
                }
                question.set(None);
            }
            "csv-state" => {
                let said = question.get_untracked().map(|q| {
                    format!(
                        "{} {:?} size={:?} sessions={} choice={:?}{}",
                        q.rel,
                        q.loading,
                        q.size,
                        q.sessions.len(),
                        q.choice,
                        q.error.map(|e| format!(" error={e}")).unwrap_or_default()
                    )
                });
                return Ok(Some(format!(
                    "csv-state: {}",
                    said.unwrap_or_else(|| "not asked".into())
                )));
            }
            "import-name" => wb.imports.name.set(arg.to_string()),
            "import-file" => wb.imports.file.set(arg.to_string()),
            "import-start" => {
                let n: usize = arg.parse().unwrap_or(1);
                let session = wb
                    .bottom
                    .console
                    .kernel()
                    .and_then(|(id, _)| wb.bottom.console.session_info(&id))
                    .ok_or("no Console session")?;
                choose_file(wb, session, n.saturating_sub(1));
            }
            "import-run" => run_import(wb),
            "import-cancel" => wb.imports.card.set(None),
            "import-state" => {
                let said = wb.imports.card.get_untracked().map(|c| {
                    let (code, bad) = import_code(
                        &c,
                        &wb.imports.file.get_untracked(),
                        &wb.imports.name.get_untracked(),
                    );
                    format!(
                        "{} running={} bad={bad}{} code={}",
                        wb.imports.file.get_untracked(),
                        c.running,
                        c.error.map(|e| format!(" error={e}")).unwrap_or_default(),
                        code.replace('\n', "⏎")
                    )
                });
                return Ok(Some(format!(
                    "import-state: {}",
                    said.unwrap_or_else(|| "closed".into())
                )));
            }
            _ => return Err(format!("unknown command {command:?}")),
        }
        Ok(None)
    };
    (command.starts_with("csv-") || command.starts_with("import-")).then(run)
}

#[cfg(test)]
mod tests {
    use super::{Choice, file_size, first_choice};

    #[test]
    fn a_big_file_with_a_live_session_is_imported_first() {
        assert_eq!(first_choice(Some(10), 1), Choice::Text);
        assert_eq!(first_choice(Some(6_000_000), 0), Choice::Text);
        assert_eq!(first_choice(Some(6_000_000), 2), Choice::Import);
        assert_eq!(first_choice(None, 2), Choice::Text);
    }

    #[test]
    fn writes_sizes() {
        assert_eq!(file_size(27), "27 B");
        assert_eq!(file_size(2048), "2.0 KB");
        assert_eq!(file_size(30 * 1024 * 1024), "30 MB");
    }
}
