//! Missing packages at the top of a document and under the run that needs
//! them (`app/src/workbench/missing_packages.rs`). The bar over a notebook,
//! Quarto file or script names the packages its code uses that aren't
//! installed, and offers to install them, or the project's own setup when
//! it carries a package file (renv.lock, environment.yml,
//! requirements.txt). A finished run whose error says a package is missing
//! gets Install under it. Either asks first: the review shows what, which
//! tool, which folder and the command, then Cancel or the verb.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, FailureFix, GuidedStepId, InstallPrefs, MissingPackages, PackageAction, PackageChange,
    PackagePlan, QuickInstalling,
};
use serde_json::Value;

use crate::look::{self, palette};
use crate::notebook::Format;
use crate::panes::packages::project::{self, SET_UP_PACKAGES};
use crate::welcome::install_confirm::{self as review, Actions, Review};
use crate::welcome::install_job::{self, Job};
use crate::welcome::widgets::{self, Kind, Size};
use crate::workbench::{Link, Session, Workbench};

/// The window's missing packages: the open document's bar, the installs
/// asked for under errors, and whether Sandhill's own R and Python are
/// chosen (for the lock's note, `crate::locked`).
#[derive(Clone)]
pub struct Missing {
    bar: Signal<Bar>,
    errors: Signal<HashMap<Place, Attempt>>,
    pub own_mode: Signal<bool>,
    next: Rc<Cell<u64>>,
}

impl Missing {
    pub fn new() -> Self {
        Self {
            bar: signal(Bar::default()),
            errors: signal(HashMap::new()),
            own_mode: signal(false),
            next: Rc::default(),
        }
    }

    fn next_id(&self) -> u64 {
        self.next.set(self.next.get() + 1);
        self.next.get()
    }
}

impl Default for Missing {
    fn default() -> Self {
        Self::new()
    }
}

/// The open document's bar.
#[derive(Clone, Debug, Default, PartialEq)]
struct Bar {
    /// The document it is for.
    path: Option<String>,
    dismissed: bool,
    scan: u64,
    kernel: Option<String>,
    session: Option<String>,
    /// Asked in Restricted Mode, where neither R nor Python runs to say
    /// what it has.
    restricted: bool,
    found: Option<Offer>,
    install: Option<Attempt>,
}

#[derive(Clone, Debug, PartialEq)]
struct Offer {
    change: PackageChange,
    prompt: String,
}

impl Offer {
    fn new(found: MissingPackages, format: Format) -> Option<Self> {
        if found.missing.is_empty() {
            return None;
        }
        let mut change = change_for(found, String::new());
        let kind = document_kind(format);
        let names = review::names(&change.packages);
        let (reason, question) = if change.packages.len() == 1 {
            ("it", "isn't installed. Install it?")
        } else {
            ("them", "aren't installed. Install them?")
        };
        change.reason = format!("This {kind} uses {reason}");
        Some(Self {
            change,
            prompt: format!("This {kind} uses {names}, which {question}"),
        })
    }
}

/// Where an install was asked for: the document's bar, a cell's error, a
/// Console run's error, a Guide step's "Missing R packages" line (the
/// project and the step), or Explore a Table's (the project).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Place {
    Document(String),
    Cell(String),
    Run(String),
    Guide(String, GuidedStepId),
    Explore(String),
}

#[derive(Clone, Debug, PartialEq)]
struct Attempt {
    id: u64,
    stage: Stage,
}

#[derive(Clone, Debug, PartialEq)]
enum Stage {
    Checking,
    Review(Review<PackagePlan>),
    Starting,
    /// The job, and what to say once it ends (Install Without Asking).
    Job(Job, Option<String>),
    Installed,
    Message(String),
}

/// A finished run's error that names a missing package: its name and the
/// line that says so. Only error outputs qualify, and only from a run with
/// a session; the daemon parses the name and checks whether it is actually
/// missing before any plan is made.
pub fn missing_error<'a>(
    outputs: &'a [Value],
    finished: bool,
    session: &str,
) -> Option<(&'a str, &'a str)> {
    if !finished || session.is_empty() {
        return None;
    }
    outputs.iter().rev().find_map(|out| {
        if out["output_type"] != "error" {
            return None;
        }
        let name = out["ename"].as_str().unwrap_or_default();
        let value = out["evalue"].as_str().unwrap_or_default();
        if (name == "ModuleNotFoundError" && !value.is_empty())
            || missing_message(name)
            || missing_message(value)
        {
            return Some((name, value));
        }
        out["traceback"]
            .as_array()?
            .iter()
            .rev()
            .filter_map(Value::as_str)
            .find(|line| missing_message(line))
            .map(|line| (name, line))
    })
}

fn missing_message(text: &str) -> bool {
    text.contains("there is no package called")
        || text.contains("ModuleNotFoundError")
        || text.contains("No module named")
        || (text.contains("package ") && text.contains(" required by"))
}

fn document_kind(format: Format) -> &'static str {
    match format {
        Format::Script => "script",
        Format::Quarto => "Quarto file",
        _ => "notebook",
    }
}

fn change_for(found: MissingPackages, reason: String) -> PackageChange {
    let mut packages = Vec::new();
    for item in found.missing {
        if !packages.contains(&item.package) {
            packages.push(item.package);
        }
    }
    PackageChange {
        action: PackageAction::Install,
        target: found.target,
        packages,
        tool: None,
        reason,
    }
}

fn kernel_busy(error: &str) -> bool {
    error.contains("the session is busy running code")
}

/// Whether the open project waits for trust.
fn restricted(wb: &Workbench) -> bool {
    wb.project
        .with_untracked(|p| p.as_ref().is_some_and(|p| !p.trusted))
}

/// In Restricted Mode nothing installs: says so, and returns true.
fn held_back(wb: &Workbench) -> bool {
    if !restricted(wb) {
        return false;
    }
    wb.notice
        .notice(crate::window::restricted_text("install packages"));
    true
}

// ---- Feeding the bar -------------------------------------------------------

/// Follows the open document, its kernel and session, and trust: the bar
/// looks again when one changes. Reads which R and Python are chosen once
/// the daemon is reached and a project opens.
pub fn watch(wb: &Workbench) {
    let w = wb.clone();
    let key = computed(move || {
        let doc = w
            .notebook
            .with(|n| n.as_ref().map(|n| (n.path.clone(), n.format)));
        let kernel = if doc.is_some() {
            w.document_kernel()
        } else {
            None
        };
        let session = match w.session.get() {
            Session::Ready(id) => Some(id),
            _ => None,
        };
        let restricted = w.project.with(|p| p.as_ref().is_some_and(|p| !p.trusted));
        let ready = w.link.with(|l| *l == Link::Ready);
        (doc, kernel, session, restricted, ready)
    });
    let w = wb.clone();
    effect(move || {
        key.get();
        untracked(|| refresh(&w, false));
    });
    let w = wb.clone();
    let reached = computed(move || {
        (
            w.link.with(|l| *l == Link::Ready),
            w.project.with(|p| p.as_ref().map(|p| p.path.clone())),
        )
    });
    let w = wb.clone();
    effect(move || {
        if reached.get().0 {
            untracked(|| crate::locked::read_env_mode(&w));
        }
    });
    // Explore a Table starts work (a run, a plot, a read): what Install
    // said under its last stop goes. Its runs start in many places; each
    // says it is busy.
    let w = wb.clone();
    let working = computed(move || {
        w.quick
            .with(|q| q.as_ref().is_some_and(|q| q.busy.is_some()))
    });
    let w = wb.clone();
    effect(move || {
        if working.get() {
            untracked(|| ran_again(&w, Stop::Explore));
        }
    });
}

/// A session event: a run that finished may free a kernel that was busy
/// when the bar looked.
pub fn event(wb: &Workbench, event: &sandhill_proto::Event) {
    if event.msg_type == sandhill_proto::EVENT_RUN_FINISHED
        || event.msg_type == sandhill_proto::EVENT_SESSION_ENDED
    {
        refresh(wb, false);
    }
}

/// A cell runs again: what was asked under its last error goes.
pub fn cell_ran(wb: &Workbench, cell: &str) {
    let place = Place::Cell(cell.to_string());
    if wb.missing.errors.with_untracked(|e| e.contains_key(&place)) {
        wb.missing.errors.update(|e| {
            e.remove(&place);
        });
    }
}

/// Chunks of the open Quarto page have other ids: what was asked under
/// their errors goes with them, together, so that two can swap.
pub(crate) fn cells_renamed(wb: &Workbench, renames: &HashMap<&str, &str>) {
    let errors = wb.missing.errors;
    let asked =
        |id: &&str| errors.with_untracked(|all| all.contains_key(&Place::Cell((*id).to_owned())));
    if renames.keys().any(asked) {
        errors.update(|all| renamed(all, renames));
    }
}

fn renamed<T>(all: &mut HashMap<Place, T>, renames: &HashMap<&str, &str>) {
    let place = |id: &str| Place::Cell(id.to_string());
    let moved: Vec<_> = (renames.iter())
        .filter_map(|(old, new)| Some((place(new), all.remove(&place(old))?)))
        .collect();
    all.extend(moved);
}

/// Packages were installed (here, from the Packages pane or a project's
/// setup): the package files, the lock and the bar are read again.
pub fn installed(wb: &Workbench) {
    crate::locked::read_env_mode(wb);
    project::read_files(wb, true);
    refresh(wb, true);
}

/// Asks the daemon which packages the open document uses that its kernel
/// doesn't have, when the document, its kernel or session changed since
/// the last look, or the folder was trusted (or with `force`).
pub fn refresh(wb: &Workbench, force: bool) {
    let m = wb.missing.clone();
    let Some((path, format)) = wb
        .notebook
        .with_untracked(|n| n.as_ref().map(|n| (n.path.clone(), n.format)))
    else {
        // The document closed: its bar and its cells' installs go with it,
        // as with today's tab.
        if m.bar.with_untracked(|b| b.path.is_some()) {
            batch(|| {
                m.bar.set(Bar::default());
                m.errors.update(|e| {
                    e.retain(|place, _| {
                        matches!(place, Place::Run(_) | Place::Guide(..) | Place::Explore(_))
                    })
                });
            });
        }
        return;
    };
    if m.bar.with_untracked(|b| b.path.as_deref() != Some(&path)) {
        batch(|| {
            m.bar.set(Bar {
                path: Some(path.clone()),
                ..Bar::default()
            });
            m.errors.update(|e| {
                e.retain(|place, _| {
                    matches!(place, Place::Run(_) | Place::Guide(..) | Place::Explore(_))
                })
            });
        });
    }
    if !matches!(format, Format::Ipynb | Format::Quarto | Format::Script) {
        return;
    }
    project::read_files(wb, false);
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let kernel = untracked(|| wb.document_kernel());
    let restricted = restricted(wb);
    let session = match wb.session.get_untracked() {
        Session::Ready(id) if !restricted => Some(id),
        _ => None,
    };
    let needed = m.bar.with_untracked(|b| {
        let changed = b.kernel != kernel || b.session != session || b.restricted != restricted;
        !b.dismissed && (force || b.scan == 0 || changed)
    });
    if !needed {
        return;
    }
    let id = m.next_id();
    m.bar.update(|b| {
        if b.kernel != kernel {
            b.install = None;
            b.found = None;
        }
        b.scan = id;
        b.kernel.clone_from(&kernel);
        b.session.clone_from(&session);
        b.restricted = restricted;
    });
    let check = daemon.call::<MissingPackages>(Call::MissingPackages {
        path: path.clone(),
        kernel,
        session,
        project: wb.project_path(),
    });
    wb.task(async move {
        let found = check.await;
        let current = m
            .bar
            .with_untracked(|b| b.path.as_deref() == Some(&path) && b.scan == id && !b.dismissed);
        if !current {
            return;
        }
        m.bar.update(|b| {
            if found
                .as_ref()
                .is_err_and(|error| kernel_busy(&format!("{error:#}")))
            {
                // Wait for the run's finish event instead of losing a
                // still-valid offer for this kernel.
                b.scan = 0;
                return;
            }
            b.found = found.ok().and_then(|found| Offer::new(found, format));
            if matches!(b.install.as_ref().map(|a| &a.stage), Some(Stage::Installed)) {
                b.install = None;
            }
        });
    });
}

// ---- Asking and installing ---------------------------------------------

/// Changes the attempt at `place` while it is still attempt `id`. A chunk's
/// goes by `id` alone, as its place changes with the chunk's id.
fn with_attempt(wb: &Workbench, place: &Place, id: u64, f: impl FnOnce(&mut Attempt)) -> bool {
    let m = &wb.missing;
    let mut found = false;
    match place {
        Place::Document(path) => m.bar.update(|b| {
            if b.path.as_deref() == Some(path)
                && let Some(a) = b.install.as_mut().filter(|a| a.id == id)
            {
                f(a);
                found = true;
            }
        }),
        _ => m.errors.update(|e| {
            if let Some(a) = e.values_mut().find(|a| a.id == id) {
                f(a);
                found = true;
            }
        }),
    }
    found
}

fn attempt(wb: &Workbench, place: &Place, id: u64) -> Option<Attempt> {
    let m = &wb.missing;
    match place {
        Place::Document(path) => m.bar.with_untracked(|b| {
            b.install
                .clone()
                .filter(|a| a.id == id && b.path.as_deref() == Some(path))
        }),
        _ => m
            .errors
            .with_untracked(|e| e.values().find(|a| a.id == id).cloned()),
    }
}

/// Starts an attempt at `place`, unless one is there.
fn start_attempt(wb: &Workbench, place: &Place) -> Option<u64> {
    let m = wb.missing.clone();
    let id = m.next_id();
    let fresh = Attempt {
        id,
        stage: Stage::Checking,
    };
    let mut started = false;
    match place {
        Place::Document(path) => m.bar.update(|b| {
            if b.path.as_deref() == Some(path) && b.install.is_none() {
                b.install = Some(fresh);
                started = true;
            }
        }),
        _ => m.errors.update(|e| {
            if !e.contains_key(place) {
                e.insert(place.clone(), fresh);
                started = true;
            }
        }),
    }
    started.then_some(id)
}

/// Cancel or Done: the attempt goes.
fn drop_attempt(wb: &Workbench, place: &Place, id: u64) {
    let m = &wb.missing;
    match place {
        Place::Document(_) => {
            if m.bar
                .with_untracked(|b| b.install.as_ref().is_some_and(|a| a.id == id))
            {
                m.bar.update(|b| b.install = None);
            }
        }
        _ => {
            if m.errors.with_untracked(|e| e.values().any(|a| a.id == id)) {
                m.errors.update(|e| e.retain(|_, a| a.id != id));
            }
        }
    }
}

/// The bar's Install… (or the project's setup).
fn ask_document_install(wb: &Workbench, path: String) {
    let change = wb.missing.bar.with_untracked(|b| {
        b.found
            .as_ref()
            .filter(|_| b.path.as_deref() == Some(&path) && !b.dismissed)
            .map(|offer| offer.change.clone())
    });
    let Some(change) = change else {
        return;
    };
    if untracked(|| project::files_loading(wb, &path)) {
        return;
    }
    if let Some(file) = untracked(|| project::file_for(wb, &path, change.target.language())) {
        project::ask_setup(wb, file, Some(path));
        return;
    }
    if held_back(wb) {
        return;
    }
    let place = Place::Document(path);
    if let Some(id) = start_attempt(wb, &place) {
        plan_install(wb, place, id, change, true);
    }
}

/// Install under an error: the daemon finds the package the error names.
fn ask_error_install(wb: &Workbench, place: Place, session: String, error: String) {
    if held_back(wb) {
        return;
    }
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let Some(id) = start_attempt(wb, &place) else {
        return;
    };
    let check = daemon.call::<MissingPackages>(Call::MissingInError { session, error });
    let w = wb.clone();
    wb.task(async move {
        let checked = check.await;
        if attempt(&w, &place, id).is_none() {
            return;
        }
        let message = match checked {
            Ok(found) if !found.missing.is_empty() => {
                plan_install(
                    &w,
                    place,
                    id,
                    change_for(found, "Needed to run this code".into()),
                    true,
                );
                return;
            }
            Ok(_) => "Sandhill couldn't find a missing package in this error.",
            Err(error) if kernel_busy(&format!("{error:#}")) => {
                "Wait for the current run to finish, then try installing again."
            }
            Err(_) => "Sandhill couldn't check which package this run needs.",
        };
        with_attempt(&w, &place, id, |a| a.stage = Stage::Message(message.into()));
    });
}

// ---- A Guide step's or Explore a Table's missing R packages ------------

/// The R packages in "Missing R packages: emmeans, multcomp." (the first
/// such line of `text`), as R's own `need_packages` writes them.
pub fn named_missing(text: &str) -> Vec<String> {
    let Some((_, rest)) = text
        .lines()
        .find_map(|line| line.split_once("Missing R packages:"))
    else {
        return Vec::new();
    };
    // A package's name has dots but never a space after one.
    let list = rest.split_once(". ").map_or(rest, |(list, _)| list);
    list.trim()
        .trim_end_matches('.')
        .split(',')
        .map(str::trim)
        .filter(|name| {
            name.starts_with(|c: char| c.is_ascii_alphabetic())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
        })
        .map(str::to_owned)
        .collect()
}

/// An R package's name from what an install asked for (a pinned GitHub
/// commit `owner/PubOmixR@…` is PubOmixR).
fn r_name(spec: &str) -> String {
    let base = spec.rsplit('/').next().unwrap_or(spec);
    base.split('@').next().unwrap_or(base).to_string()
}

/// Where a stop's "Missing R packages" line is, in the open project.
#[derive(Clone, Copy)]
enum Stop {
    Guide(GuidedStepId),
    Explore,
}

impl Stop {
    fn place(self, project: String) -> Place {
        match self {
            Self::Guide(step) => Place::Guide(project, step),
            Self::Explore => Place::Explore(project),
        }
    }

    /// Its Install's and its progress's test ids.
    fn test_ids(self) -> (&'static str, &'static str) {
        match self {
            Self::Guide(_) => ("guide-install-packages", "guide-install-progress"),
            Self::Explore => ("explore-install-packages", "explore-install-progress"),
        }
    }
}

/// Install beside a stop's line: R is asked again which of `packages` it
/// lacks and where they would go (the session `session` that ran it, else
/// the project's R), then the usual review, then the job. `reason` goes
/// in Sandhill's record.
fn ask_r_install(
    wb: &Workbench,
    stop: Stop,
    reason: String,
    session: Option<String>,
    packages: Vec<String>,
) {
    if held_back(wb) {
        return;
    }
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let place = stop.place(project.clone());
    let Some(id) = start_attempt(wb, &place) else {
        return;
    };
    let check = daemon.call::<MissingPackages>(Call::MissingGuidePackages {
        project,
        session,
        packages,
    });
    let w = wb.clone();
    wb.task(async move {
        let checked = check.await;
        if attempt(&w, &place, id).is_none() {
            return;
        }
        let message = match checked {
            Ok(found) if !found.missing.is_empty() => {
                plan_install(&w, place, id, change_for(found, reason), true);
                return;
            }
            // R lists them, yet the run couldn't load them (a package
            // they need is missing, or they were built for another R):
            // installing again wouldn't help, so the line stays.
            Ok(_) => {
                "R lists these packages as installed, but they couldn't be loaded. Run it again; if it stops here again, open R and Python to check them."
                    .to_string()
            }
            Err(error) if kernel_busy(&format!("{error:#}")) => {
                "Wait for the current run to finish, then try installing again.".to_string()
            }
            Err(error) => format!("Sandhill couldn't ask R about these packages. {error:#}"),
        };
        with_attempt(&w, &place, id, |a| a.stage = Stage::Message(message));
    });
}

/// The packages a stop named are there now: its "Missing R packages" line
/// goes, so it can run again. Only while the stop names nothing else, so
/// a newer stop stays.
fn now_there(wb: &Workbench, place: &Place, installed: &[String]) {
    let (Place::Guide(project, _) | Place::Explore(project)) = place else {
        return;
    };
    if wb.project_path().as_deref() != Some(project) {
        return;
    }
    let covered =
        |names: &[String]| !names.is_empty() && names.iter().all(|n| installed.contains(n));
    // A Guide keeps the names; Explore a Table has only the words.
    if wb
        .with_quick_untracked(|q| {
            q.error.as_deref().is_some_and(|error| {
                if q.missing_packages.is_empty() {
                    covered(&named_missing(error))
                } else {
                    covered(&q.missing_packages)
                }
            })
        })
        .unwrap_or(false)
    {
        wb.update_quick(|q| {
            q.error = None;
            q.missing_packages.clear();
            q.problem = None;
        });
    }
    if matches!(place, Place::Guide(_, GuidedStepId::CompareGroups)) {
        wb.images_compare_packages_there(installed);
    }
}

/// It runs again: what Install said under its last stop goes, unless an
/// install is still under way.
fn ran_again(wb: &Workbench, stop: Stop) {
    let Some(project) = wb.project_path() else {
        return;
    };
    let place = stop.place(project);
    let ended = wb.missing.errors.with_untracked(|e| {
        e.get(&place).is_some_and(|a| match &a.stage {
            Stage::Job(job, _) => job.finished.is_some(),
            Stage::Installed | Stage::Message(_) | Stage::Review(_) => true,
            Stage::Checking | Stage::Starting => false,
        })
    });
    if ended {
        wb.missing.errors.update(|e| {
            e.remove(&place);
        });
    }
}

/// A Guide step runs again (`ran_again`).
pub fn guide_ran(wb: &Workbench, step: GuidedStepId) {
    ran_again(wb, Stop::Guide(step));
}

/// Install, while no install was asked for here (tracked).
fn r_button(
    wb: &Workbench,
    stop: Stop,
    reason: String,
    session: Option<String>,
    packages: Vec<String>,
) -> AnyElement {
    let w = wb.clone();
    dynamic(move || {
        let project = w
            .project
            .with(|p| p.as_ref().filter(|p| p.trusted).map(|p| p.path.clone()))?;
        let place = stop.place(project);
        if packages.is_empty() || w.missing.errors.with(|e| e.contains_key(&place)) {
            return None;
        }
        let (w, reason, session, packages) =
            (w.clone(), reason.clone(), session.clone(), packages.clone());
        Some(
            widgets::button("Install", None, Kind::Plain, Size::Row)
                .test_id(stop.test_ids().0)
                .flex_shrink_0()
                .on_press(move || {
                    ask_r_install(&w, stop, reason.clone(), session.clone(), packages.clone())
                }),
        )
    })
    .into_element()
}

/// Under the line: the install asked for there, as it goes, and how it
/// ended (tracked); nothing otherwise.
fn r_progress(wb: &Workbench, stop: Stop) -> AnyElement {
    let w = wb.clone();
    dynamic(move || {
        let project = w.project.with(|p| p.as_ref().map(|p| p.path.clone()))?;
        let place = stop.place(project);
        let a = w.missing.errors.with(|e| e.get(&place).cloned())?;
        Some(inline_install(&w, &place, &a).test_id(stop.test_ids().1))
    })
    .into_element()
}

/// Beside a Guide step's "Missing R packages" line: Install, while no
/// install was asked for here (tracked). `packages` are the names the
/// step gave; `session` is the Guide's R session, none when the step's
/// R runs as a job (the image Guide's Compare groups); `label` names the
/// step for Sandhill's record.
pub fn guide_button(
    wb: &Workbench,
    step: GuidedStepId,
    label: &str,
    session: Option<String>,
    packages: Vec<String>,
) -> AnyElement {
    let reason = format!("Needed by {label} in the Guide");
    r_button(wb, Stop::Guide(step), reason, session, packages)
}

/// Under a Guide step's "Missing R packages" line (`r_progress`).
pub fn guide_progress(wb: &Workbench, step: GuidedStepId) -> AnyElement {
    r_progress(wb, Stop::Guide(step))
}

/// Beside Explore a Table's "Missing R packages" line: Install, with the
/// names its words give and the session that ran it (tracked).
pub fn explore_button(wb: &Workbench, session: Option<String>, error: &str) -> AnyElement {
    let reason = "Needed by Explore a Table".to_string();
    r_button(wb, Stop::Explore, reason, session, named_missing(error))
}

/// Under Explore a Table's stop (`r_progress`).
pub fn explore_progress(wb: &Workbench) -> AnyElement {
    r_progress(wb, Stop::Explore)
}

/// The check aid's `guide install-…` commands (`guide::checks`), each doing
/// what its click does in the open step `step`: `install-packages` (Install
/// beside the line, with the names and session the page gives it),
/// `install-review` (the review's Install), `install-done` (Done) and
/// `install-state` (logs where the attempt is: at the review, the folder
/// and each package's source).
pub fn guide_check(wb: &Workbench, step: GuidedStepId, cmd: &str) -> Result<String, String> {
    check_at(wb, Stop::Guide(step), cmd)
}

/// The same for Explore a Table: `quick install-packages`,
/// `install-review`, `install-done`, `install-state` (`quick::checks`).
pub fn explore_check(wb: &Workbench, cmd: &str) -> Result<String, String> {
    check_at(wb, Stop::Explore, cmd)
}

fn check_at(wb: &Workbench, stop: Stop, cmd: &str) -> Result<String, String> {
    let project = wb.project_path().ok_or("no project is open")?;
    let place = stop.place(project);
    let now = attempt_at(wb, &place);
    match cmd {
        "install-packages" => {
            let (kind, session, mut packages, error) = wb
                .with_quick_untracked(|q| {
                    (
                        q.analysis.as_ref().map(|a| a.kind).unwrap_or_default(),
                        q.loaded_in.clone(),
                        q.missing_packages.clone(),
                        q.error.clone().unwrap_or_default(),
                    )
                })
                .ok_or("no table or guided analysis is open")?;
            let mut session = session;
            let reason = match stop {
                Stop::Guide(step) => {
                    if packages.is_empty() && step == GuidedStepId::CompareGroups {
                        // The image Guide's stop, read from its log; no session.
                        packages = wb.images_compare_missing();
                        session = None;
                    }
                    format!("Needed by {} in the Guide", step.label_in(kind))
                }
                Stop::Explore => {
                    packages = named_missing(&error);
                    "Needed by Explore a Table".into()
                }
            };
            if packages.is_empty() {
                return Err("no missing R packages are named here".into());
            }
            ask_r_install(wb, stop, reason, session, packages);
        }
        "install-review" => match now.map(|a| a.stage) {
            Some(Stage::Review(Review::Ready(plan))) if review::runnable(&plan) => {
                let id = attempt_at(wb, &place).map(|a| a.id).unwrap_or_default();
                run_install(wb, place, id, plan, false);
            }
            other => return Err(format!("no review ready to run: {other:?}")),
        },
        "install-done" => {
            let id = now.map(|a| a.id).ok_or("no install was asked for here")?;
            drop_attempt(wb, &place, id);
        }
        "install-state" => {
            return Ok(match now.map(|a| a.stage) {
                None => "none".into(),
                Some(Stage::Checking) => "checking".into(),
                Some(Stage::Starting) => "starting".into(),
                Some(Stage::Review(Review::Planning)) => "planning".into(),
                Some(Stage::Review(Review::Error(error))) => format!("review error: {error}"),
                Some(Stage::Review(Review::Ready(plan))) => format!(
                    "review: into {} with {:?}: {}{}",
                    plan.folder,
                    plan.change.tool,
                    plan.packages
                        .iter()
                        .map(|p| format!("{} from {}", p.name, p.source))
                        .collect::<Vec<_>>()
                        .join(", "),
                    plan.refused
                        .map(|why| format!(" (refused: {why})"))
                        .unwrap_or_default(),
                ),
                Some(Stage::Job(job, _)) => format!("job: finished {:?}", job.finished),
                Some(Stage::Installed) => "installed".into(),
                Some(Stage::Message(message)) => format!("message: {message}"),
            });
        }
        other => return Err(format!("no install command {other}")),
    }
    Ok(String::new())
}

fn attempt_at(wb: &Workbench, place: &Place) -> Option<Attempt> {
    wb.missing.errors.with_untracked(|e| e.get(place).cloned())
}

/// Works out the install, shown before it runs; it runs at once when
/// Install Without Asking applies (`with_saved_choice`).
fn plan_install(
    wb: &Workbench,
    place: Place,
    id: u64,
    mut change: PackageChange,
    with_saved_choice: bool,
) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    if !with_attempt(wb, &place, id, |a| {
        a.stage = Stage::Review(Review::Planning)
    }) {
        return;
    }
    let w = wb.clone();
    wb.task(async move {
        let automatic = if with_saved_choice {
            let prefs = daemon
                .call::<InstallPrefs>(Call::InstallPrefs)
                .await
                .unwrap_or_default();
            review::automatic_tool(&change, &prefs)
        } else {
            None
        };
        if automatic.is_some() {
            change.tool = automatic;
        }
        let target = automatic.map(|_| change.target.clone());
        let planned = daemon
            .call::<PackagePlan>(Call::PlanPackages { change })
            .await;
        if attempt(&w, &place, id).is_none() {
            return;
        }
        if let (Some(tool), Ok(plan)) = (automatic, &planned)
            && plan.change.tool == Some(tool)
            && target.as_ref() == Some(&plan.change.target)
            && review::runnable(plan)
        {
            run_install(&w, place, id, plan.clone(), true);
            return;
        }
        with_attempt(&w, &place, id, |a| a.stage = Stage::Review(planned.into()));
    });
}

/// Runs the reviewed install as a job, followed under the bar or error.
fn run_install(wb: &Workbench, place: Place, id: u64, plan: PackagePlan, automatic: bool) {
    if held_back(wb) {
        return;
    }
    let Some(daemon) = wb.daemon() else {
        return;
    };
    if !with_attempt(wb, &place, id, |a| a.stage = Stage::Starting) {
        return;
    }
    let change = plan.change.clone();
    let change_names: Vec<String> = change.packages.iter().map(|p| r_name(p)).collect();
    let title = review::progress_title(&change);
    let notice = automatic.then(|| review::auto_notice(&plan));
    let started = daemon.call::<QuickInstalling>(Call::RunPackages {
        change: change.clone(),
    });
    let w = wb.clone();
    wb.task(async move {
        let started = match started.await {
            Ok(started) => started,
            Err(_) => {
                with_attempt(&w, &place, id, |a| {
                    a.stage = Stage::Message("Couldn't start the install.".into())
                });
                return;
            }
        };
        let mut job = Job::new(started.job, Some(started.log), title);
        job.change = Some(change);
        if !with_attempt(&w, &place, id, |a| {
            a.stage = Stage::Job(job.clone(), notice)
        }) {
            return;
        }
        let (follow, job_id) = (w.clone(), job.id.clone());
        install_job::watch(daemon, &job, move |status| {
            let mut worked = None;
            let found = with_attempt(&follow, &place, id, |a| {
                let Stage::Job(job, notice) = &mut a.stage else {
                    return;
                };
                if job.id != job_id {
                    return;
                }
                job.update(status);
                if job.finished == Some(true) {
                    worked = Some(notice.take());
                    a.stage = Stage::Installed;
                }
            });
            if let Some(notice) = worked {
                if let Some(notice) = notice {
                    follow.notice.notice(notice);
                }
                crate::panes::packages::refresh(&follow);
                installed(&follow);
                now_there(&follow, &place, &change_names);
            }
            found
        })
        .await;
    });
}

/// The fix a failed job offers.
fn job_fix(wb: &Workbench, place: Place, id: u64, fix: FailureFix) {
    match fix {
        FailureFix::InstallDeveloperTools => {
            let Some(daemon) = wb.daemon() else {
                return;
            };
            let w = wb.clone();
            wb.task(install_job::request_developer_tools(daemon, move |state| {
                with_attempt(&w, &place, id, |a| {
                    if let Stage::Job(job, _) = &mut a.stage {
                        job.developer_tools = Some(state);
                    }
                });
            }));
        }
        FailureFix::OtherTool { tool, change } => {
            let alternative = attempt(wb, &place, id).and_then(|a| match a.stage {
                Stage::Job(job, _) => job.alternative(tool, change),
                _ => None,
            });
            if let Some(change) = alternative {
                plan_install(wb, place, id, change, false);
            }
        }
        FailureFix::FreeUpSpace => crate::welcome::show_device_resources(&wb.host),
    }
}

// ---- Drawing ---------------------------------------------------------------

/// One line of an attempt; padded except in a Guide step, whose page has
/// its own margins.
fn inline_line(s: &str, color: AdaptiveColor, pad: bool) -> View {
    let v = view().min_w(px(0.0));
    if pad {
        v.px(px(look::PANE_PAD_X)).py(px(look::PANE_PAD_Y))
    } else {
        v
    }
    .child(
        text(s.to_string())
            .text_size(move || px(look::small()))
            .text_color(color),
    )
}

fn done_button(wb: &Workbench, place: &Place, id: u64) -> View {
    let (w, place) = (wb.clone(), place.clone());
    widgets::button("Done", None, Kind::Plain, Size::Row)
        .test_id("missing-done")
        .on_press(move || drop_attempt(&w, &place, id))
}

/// An attempt as it goes: checking, the review, the job, and its end.
fn inline_install(wb: &Workbench, place: &Place, a: &Attempt) -> View {
    let p = palette();
    let id = a.id;
    let guide = matches!(place, Place::Guide(..) | Place::Explore(_));
    match &a.stage {
        Stage::Checking if guide => {
            inline_line("Asking R where these packages would go…", p.muted, false)
        }
        Stage::Checking => inline_line("Checking which package is missing…", p.muted, true),
        Stage::Starting => inline_line("Starting the install…", p.muted, !guide),
        Stage::Message(message) => {
            let mut done = view().flex_row().child(done_button(wb, place, id));
            if !guide {
                done = done.px(px(look::PANE_PAD_X)).pb(px(look::PANE_PAD_Y));
            }
            view()
                .gap(px(if guide { look::GAP_6 } else { 0.0 }))
                .child(inline_line(message, p.err, !guide))
                .child(done)
        }
        Stage::Review(planned) => {
            let (cancel, run, pick) = (
                (wb.clone(), place.clone()),
                (wb.clone(), place.clone()),
                (wb.clone(), place.clone()),
            );
            let space = wb.host.clone();
            let actions = Actions {
                cancel: Rc::new(move || drop_attempt(&cancel.0, &cancel.1, id)),
                run: Rc::new(move || {
                    if let Some(Attempt {
                        stage: Stage::Review(Review::Ready(plan)),
                        ..
                    }) = attempt(&run.0, &run.1, id)
                        && review::runnable(&plan)
                    {
                        run_install(&run.0, run.1.clone(), id, plan, false);
                    }
                }),
                space: Rc::new(move || crate::welcome::show_device_resources(&space)),
                pick: Rc::new(move |_, choice| {
                    if let Some(Attempt {
                        stage: Stage::Review(Review::Ready(plan)),
                        ..
                    }) = attempt(&pick.0, &pick.1, id)
                    {
                        let mut change = plan.change.clone();
                        choice.apply(&mut change);
                        if change != plan.change {
                            plan_install(&pick.0, pick.1.clone(), id, change, false);
                        }
                    }
                }),
            };
            review::packages(std::slice::from_ref(planned), &[], &[], &actions)
                .test_id("missing-review")
        }
        Stage::Installed => inline_line(
            match place {
                Place::Document(_) => "Installed.",
                Place::Cell(_) => "Installed. Run the cell again.",
                Place::Run(_) => "Installed. Run it again.",
                Place::Guide(_, step) if wb.guided_draws_missing(*step) => {
                    "Installed. Draw the missing figures now."
                }
                Place::Guide(..) => "Installed. Run the step again.",
                Place::Explore(_) => "Installed. Run it again.",
            },
            p.text,
            !guide,
        ),
        Stage::Job(job, _) => {
            let toggle_at = (wb.clone(), place.clone());
            let toggle: Rc<dyn Fn()> = Rc::new(move || {
                with_attempt(&toggle_at.0, &toggle_at.1, id, |a| {
                    if let Stage::Job(job, _) = &mut a.stage {
                        job.details = !job.details;
                    }
                });
            });
            let fix_at = (wb.clone(), place.clone());
            let fix = install_job::fix_button(
                job,
                job.fix(),
                Rc::new(move |fix| job_fix(&fix_at.0, fix_at.1.clone(), id, fix)),
            );
            let mut v = install_job::job_view(job, toggle, fix);
            if job.finished == Some(false) {
                v = v.child(
                    view()
                        .flex_row()
                        .justify_end()
                        .child(done_button(wb, place, id)),
                );
            }
            v
        }
    }
}

/// The bar at the top of the open document: what its code uses that isn't
/// installed, with Not Now and Install… (or the project's setup).
pub fn bar(wb: &Workbench, pane_height: Signal<Points>) -> AnyElement {
    let w = wb.clone();
    dynamic(move || bar_view(&w, pane_height)).into_element()
}

/// Whether the bar shows over the open document (tracked).
pub fn bar_shown(wb: &Workbench) -> bool {
    let Some(path) = wb.notebook.with(|n| n.as_ref().map(|n| n.path.clone())) else {
        return false;
    };
    project::document_shown(wb, &path)
        || wb.missing.bar.with(|b| {
            b.path.as_deref() == Some(&path)
                && !b.dismissed
                && (b.found.is_some() || b.install.is_some())
        })
}

fn bar_view(wb: &Workbench, pane_height: Signal<Points>) -> Option<View> {
    let p = palette();
    let path = wb.notebook.with(|n| n.as_ref().map(|n| n.path.clone()))?;
    let setup = project::document_view(wb, &path);
    let bar = wb.missing.bar.get();
    let visible = bar.path.as_deref() == Some(&path)
        && !bar.dismissed
        && (bar.found.is_some() || bar.install.is_some());
    if setup.is_none() && !visible {
        return None;
    }
    let review = setup.or_else(|| {
        bar.install
            .as_ref()
            .map(|attempt| inline_install(wb, &Place::Document(path.clone()), attempt))
    });
    Some(
        view()
            .test_id("document-missing-packages")
            .border_b(px(0.5))
            .border_b_color(p.line)
            .child(if let Some(review) = review {
                // The header sizes to its children. Cap long reviews against
                // the editor pane's height, not a percentage of the header.
                scroll()
                    .max_h(move || pane_height.get() * 0.6)
                    .child(review)
                    .into_element()
            } else {
                offer_row(wb, &path, bar.found.as_ref()?).into_element()
            }),
    )
}

fn offer_row(wb: &Workbench, path: &str, offer: &Offer) -> View {
    let p = palette();
    let file = project::file_for(wb, path, offer.change.target.language());
    let checking = project::files_loading(wb, path);
    let busy = wb.packages.project.active();
    let prompt = match &file {
        Some(file) => format!(
            "Some packages this document needs are missing. Set up the versions saved in {file}?"
        ),
        None if checking => "Checking whether this project carries a package file…".into(),
        None => offer.prompt.clone(),
    };
    let (dismiss, install) = (
        (wb.clone(), path.to_string()),
        (wb.clone(), path.to_string()),
    );
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_6))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .child(
            text(prompt)
                .min_w(px(0.0))
                .text_size(move || px(look::small()))
                .text_color(p.text),
        )
        .child(
            view()
                .flex_row()
                .flex_shrink_0()
                .gap(px(look::GAP_6))
                .child(
                    widgets::button("Not Now", None, Kind::Plain, Size::Row)
                        .test_id("missing-not-now")
                        .on_press(move || {
                            let (w, path) = &dismiss;
                            w.missing.bar.update(|b| {
                                if b.path.as_deref() == Some(path.as_str()) {
                                    b.dismissed = true;
                                    b.found = None;
                                }
                            });
                        }),
                )
                .child(widgets::enabled(
                    widgets::button(
                        if file.is_some() {
                            SET_UP_PACKAGES
                        } else {
                            "Install…"
                        },
                        None,
                        Kind::Primary,
                        Size::Row,
                    )
                    .test_id("missing-install")
                    .on_press(move || ask_document_install(&install.0, install.1.clone())),
                    !(checking || (file.is_some() && busy)),
                )),
        )
}

/// Under a finished run's error: the install asked for, the lock's note, or
/// Install when the error names a missing package (tracked). `place` is
/// the cell or the Console run.
fn error_actions(wb: &Workbench, place: &Place, state: &ErrorState) -> Option<View> {
    let attempt = wb.missing.errors.with(|e| e.get(place).cloned());
    if let Some(a) = attempt {
        return Some(inline_install(wb, place, &a));
    }
    if state.locked && wb.missing.own_mode.get() {
        return Some(crate::locked::note(wb));
    }
    let (session, error) = state.missing.clone()?;
    if wb.project.with(|p| p.as_ref().is_some_and(|p| !p.trusted)) {
        return None;
    }
    let (w, place) = (wb.clone(), place.clone());
    let cell = matches!(place, Place::Cell(_));
    let mut row = view().flex_row().gap(px(look::GAP_6));
    if cell {
        row = row.px(px(look::PANE_PAD_X)).pb(px(look::PANE_PAD_Y));
    }
    Some(
        row.child(
            widgets::button("Install", None, Kind::Plain, Size::Row)
                .test_id("install-error-package")
                .on_press(move || {
                    ask_error_install(&w, place.clone(), session.clone(), error.clone())
                }),
        ),
    )
}

/// What a run's outputs say, worked out once per change.
#[derive(Clone, Debug, Default, PartialEq)]
struct ErrorState {
    /// The session and "name: message" of a missing package's error.
    missing: Option<(String, String)>,
    locked: bool,
}

fn error_state(outputs: &[Value], finished: bool, session: &str) -> ErrorState {
    ErrorState {
        missing: missing_error(outputs, finished, session)
            .map(|(name, value)| (session.to_string(), format!("{name}: {value}"))),
        locked: crate::locked::locked_error(outputs, finished),
    }
}

/// Under a notebook cell's outputs.
pub fn cell_error(wb: &Workbench, cell: &str) -> AnyElement {
    let runs = wb.cell_runs;
    let id = cell.to_string();
    let state = computed(move || {
        runs.with(|r| {
            r.get(&id)
                .map(|run| error_state(&run.outputs, run.finished, &run.session))
                .unwrap_or_default()
        })
    });
    let (w, place) = (wb.clone(), Place::Cell(cell.to_string()));
    dynamic(move || error_actions(&w, &place, &state.get())).into_element()
}

/// Under a Console run's outputs: `run` reads whether it finished and its
/// outputs (tracked); `session` is the Console's.
pub fn console_error(
    wb: &Workbench,
    run_id: &str,
    session: Option<String>,
    run: impl Fn() -> (bool, Vec<Value>) + 'static,
) -> AnyElement {
    let session = session.unwrap_or_default();
    let state = computed(move || {
        let (finished, outputs) = run();
        error_state(&outputs, finished, &session)
    });
    let (w, place) = (wb.clone(), Place::Run(run_id.to_string()));
    dynamic(move || error_actions(&w, &place, &state.get())).into_element()
}

#[cfg(test)]
mod tests {
    use super::{Format, HashMap, Offer, Place, missing_error, named_missing, r_name, renamed};
    use sandhill_proto::{InstallTarget, MissingPackage, MissingPackages};
    use serde_json::json;

    #[test]
    fn an_install_goes_with_its_chunk_when_ids_move() {
        let cell = |id: &str| Place::Cell(id.to_string());
        let mut all = HashMap::from([
            (cell("chunk-2"), "Seurat"),
            (cell("chunk-3"), "DESeq2"),
            (cell("read"), "Matrix"),
            (Place::Document("chunk-2".into()), "the bar's"),
        ]);
        // A chunk went in above the first; then the two change places.
        renamed(
            &mut all,
            &HashMap::from([("chunk-2", "chunk-3"), ("chunk-3", "chunk-4")]),
        );
        assert_eq!(all.get(&cell("chunk-3")), Some(&"Seurat"));
        assert_eq!(all.get(&cell("chunk-4")), Some(&"DESeq2"));
        assert_eq!(all.get(&cell("chunk-2")), None);
        renamed(
            &mut all,
            &HashMap::from([("chunk-3", "chunk-4"), ("chunk-4", "chunk-3")]),
        );
        assert_eq!(all.get(&cell("chunk-4")), Some(&"Seurat"));
        assert_eq!(all.get(&cell("chunk-3")), Some(&"DESeq2"));
        assert_eq!(all.get(&cell("read")), Some(&"Matrix"));
        assert_eq!(
            all.get(&Place::Document("chunk-2".into())),
            Some(&"the bar's")
        );
    }

    #[test]
    fn document_prompt_names_installable_packages_in_order() {
        let offer = |names: &[(&str, &str)], format| {
            Offer::new(
                MissingPackages {
                    language: "python".into(),
                    target: InstallTarget::Python {
                        prefix: "/example".into(),
                        python: "/example/bin/python".into(),
                    },
                    kernel: "python".into(),
                    missing: names
                        .iter()
                        .map(|(import, package)| MissingPackage {
                            import: (*import).into(),
                            package: (*package).into(),
                        })
                        .collect(),
                },
                format,
            )
        };
        let one = offer(&[("sklearn", "scikit-learn")], Format::Script).unwrap();
        assert_eq!(
            one.prompt,
            "This script uses scikit-learn, which isn't installed. Install it?"
        );
        assert_eq!(one.change.reason, "This script uses it");

        let many = offer(
            &[
                ("sklearn", "scikit-learn"),
                ("other", "scikit-learn"),
                ("PIL", "pillow"),
            ],
            Format::Quarto,
        )
        .unwrap();
        assert_eq!(many.change.packages, ["scikit-learn", "pillow"]);
        assert_eq!(
            many.prompt,
            "This Quarto file uses scikit-learn and pillow, which aren't installed. Install them?"
        );
        assert!(offer(&[], Format::Ipynb).is_none());
    }

    #[test]
    fn only_finished_errors_with_a_session_offer_install() {
        let python = json!({
            "output_type": "error", "ename": "ModuleNotFoundError",
            "evalue": "No module named 'sklearn.metrics'",
        });
        let r = json!({
            "output_type": "error", "ename": "Error", "evalue": "",
            "traceback": ["Error in library(Seurat): there is no package called ‘Seurat’"],
        });
        let mut outputs = vec![python];
        assert_eq!(
            missing_error(&outputs, true, "kernel"),
            Some(("ModuleNotFoundError", "No module named 'sklearn.metrics'"))
        );
        outputs = vec![r];
        assert!(
            missing_error(&outputs, true, "kernel")
                .unwrap()
                .1
                .contains("Seurat")
        );
        outputs = vec![json!({
            "output_type": "stream", "name": "stderr",
            "text": "ModuleNotFoundError: No module named 'sklearn'",
        })];
        assert!(missing_error(&outputs, true, "kernel").is_none());
        outputs = vec![json!({"output_type": "error", "ename": "KeyError", "evalue": "x"})];
        assert!(missing_error(&outputs, true, "kernel").is_none());
        outputs[0]["ename"] = json!("ModuleNotFoundError");
        assert!(missing_error(&outputs, false, "kernel").is_none());
        assert!(missing_error(&outputs, true, "").is_none());
    }

    #[test]
    fn a_guide_stop_names_its_missing_r_packages() {
        assert_eq!(
            named_missing("Error: Missing R packages: emmeans, multcomp."),
            ["emmeans", "multcomp"]
        );
        // A name with dots, the line going on, another line before it.
        assert_eq!(
            named_missing(
                "Reading the table\nMissing R packages: org.Hs.eg.db, fgsea. Open R and Python on this device."
            ),
            ["org.Hs.eg.db", "fgsea"]
        );
        assert!(named_missing("R couldn't compare the samples.").is_empty());
        assert!(named_missing("Missing R packages: x\"); quit(\"").is_empty());
        assert_eq!(
            r_name("vascbio/PubOmixR@d5b62566325915d99e1732c897c936e3f88728b9"),
            "PubOmixR"
        );
        assert_eq!(r_name("fgsea"), "fgsea");
    }
}
