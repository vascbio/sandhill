//! The Packages pane (`app/src/panes/packages.rs`, as the Tauri app's
//! `PackagesPane.tsx` has it): what's installed for the Console's session's
//! language (R's libraries, or the Python environment), with what's
//! attached or imported first. A click opens a package's help. Installing,
//! updating and removing first show what changes, with which tool, in
//! which folder and the exact command (`welcome/install_confirm.rs`), then
//! run as a job (`welcome/install_job.rs`), and the list is read again
//! after. Updates are checked when asked, as that reaches the repositories
//! from the session: CRAN and Bioconductor for R, PyPI and conda's channels
//! for Python.
//!
//! Also here: the offer of IRkernel to R installations without it
//! (`irkernel.rs`), and a project's package files in its settings
//! (`project.rs`).

pub mod irkernel;
pub mod project;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, EVENT_RUN_FINISHED, EVENT_RUN_STARTED, Event, FailureFix, InstallPrefs, InstallTarget,
    InstallTool, Package, PackageAction, PackageChange, PackagePlan, PackageUpdate, PackageUpdates,
    Packages as Listed, QuickInstalling,
};

use crate::icons::icon;
use crate::layout::{LeftTab, RightTab};
use crate::look::{self, Off as _, palette};
use crate::welcome::install_confirm::{self as review, Actions, Choice, Review};
use crate::welcome::install_job::{self, Job};
use crate::welcome::widgets::{self, Kind, Size};
use crate::workbench::Workbench;

/// How long after a run finishes the list is read again.
const REFRESH: Duration = Duration::from_millis(250);
/// What the daemon says when the session runs other code.
const BUSY: &str = "the session is busy running code";

/// The pane's changes, the libraries an install can go into, and what
/// can't be changed here, in plain words.
type PaneChanges = (Vec<PackageChange>, Vec<String>, Vec<String>);

fn filter_height() -> f32 {
    look::control_card() + 2. * look::PANE_PAD_Y
}

/// Changes shown before they run: one per R library for an update, else
/// one.
#[derive(Clone, Debug, PartialEq)]
struct PaneReview {
    plans: Vec<Review<PackagePlan>>,
    /// The answer each plan waits for: a later one replaces it.
    ids: Vec<u64>,
    /// Packages that can't change here, in plain words.
    skipped: Vec<String>,
    /// The package whose row it shows under; none: at the top.
    row: Option<String>,
    /// The R libraries a single change can go into.
    libraries: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct PaneJob {
    job: Job,
    /// Said once it ends: what Install Without Asking did, that the
    /// session must restart to use an updated module, or what didn't run
    /// after it failed.
    notice: Option<String>,
}

/// What opening a package's help asks for (today's `HelpRequest`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelpTopic {
    /// The function or topic; empty to list a package's topics.
    pub topic: String,
    pub package: Option<String>,
}

/// The pane's state, kept in the project's workbench.
#[derive(Clone)]
pub struct Packages {
    filter: Signal<String>,
    names: Signal<String>,
    /// The session the list is for, and its language.
    session: Signal<Option<String>>,
    language: Signal<String>,
    listed: Signal<Option<Listed>>,
    error: Signal<Option<String>>,
    /// The list needs reading again once the pane shows.
    stale: Signal<bool>,
    loading: Signal<bool>,
    installing: Signal<bool>,
    invalid: Signal<bool>,
    /// What checking for updates found, or why it couldn't.
    updates: Signal<Option<Result<PackageUpdates, String>>>,
    checking: Signal<bool>,
    /// The changes being shown before they run.
    review: Signal<Option<PaneReview>>,
    starting: Signal<bool>,
    job: Signal<Option<PaneJob>>,
    job_error: Signal<Option<String>>,
    /// Planned changes that run after the job, one after another.
    queue: Rc<RefCell<Vec<PackagePlan>>>,
    plan_id: Rc<Cell<u64>>,
    generation: Rc<Cell<u64>>,
    /// Runs the Console's user started (not Sandhill's quiet ones): the
    /// list is read again when one finishes.
    runs: Rc<RefCell<HashSet<String>>>,
    /// The IRkernel offer.
    pub irkernel: irkernel::Offers,
    /// The project's package files, in its settings.
    pub project: project::ProjectPackages,
}

impl Packages {
    pub fn new() -> Self {
        Self {
            filter: signal(String::new()),
            names: signal(String::new()),
            session: signal(None),
            language: signal(String::new()),
            listed: signal(None),
            error: signal(None),
            stale: signal(true),
            loading: signal(false),
            installing: signal(false),
            invalid: signal(false),
            updates: signal(None),
            checking: signal(false),
            review: signal(None),
            starting: signal(false),
            job: signal(None),
            job_error: signal(None),
            queue: Rc::default(),
            plan_id: Rc::default(),
            generation: Rc::default(),
            runs: Rc::default(),
            irkernel: irkernel::Offers::new(),
            project: project::ProjectPackages::new(),
        }
    }

    fn python(&self) -> bool {
        is_python(&self.language.get_untracked())
    }

    fn language_name(&self) -> &'static str {
        if self.python() { "Python" } else { "R" }
    }

    fn next_plan(&self) -> u64 {
        self.plan_id.set(self.plan_id.get() + 1);
        self.plan_id.get()
    }

    /// The Console's session changed: the list is for the new one.
    fn follow(&self, current: Option<(String, String)>) {
        let (id, language) = match current {
            Some((id, language)) => (Some(id), language),
            None => (None, String::new()),
        };
        if id == self.session.get_untracked() {
            return;
        }
        self.generation.set(self.generation.get() + 1);
        self.plan_id.set(self.plan_id.get() + 1);
        batch(|| {
            self.session.set(id);
            self.language.set(language);
            self.listed.set(None);
            self.error.set(None);
            self.updates.set(None);
            self.review.set(None);
            self.job_error.set(None);
            if self
                .job
                .with_untracked(|j| j.as_ref().is_some_and(|j| j.job.finished.is_some()))
            {
                self.job.set(None);
            }
            self.stale.set(true);
        });
    }

    fn busy(&self) -> bool {
        self.starting.get_untracked()
            || self
                .job
                .with_untracked(|j| j.as_ref().is_some_and(|j| j.job.finished.is_none()))
    }

    /// Whether a job is starting or running (tracked).
    fn busy_tracked(&self) -> bool {
        self.starting.get()
            || self
                .job
                .with(|j| j.as_ref().is_some_and(|j| j.job.finished.is_none()))
    }
}

impl Default for Packages {
    fn default() -> Self {
        Self::new()
    }
}

fn is_python(language: &str) -> bool {
    language.to_ascii_lowercase().starts_with("python")
}

/// What a package's row says of it: attached (or imported), or loaded.
pub fn package_status(pkg: &Package, language: &str) -> &'static str {
    if pkg.attached {
        if language.eq_ignore_ascii_case("r") {
            "attached"
        } else {
            "imported"
        }
    } else if pkg.loaded {
        "loaded"
    } else {
        ""
    }
}

/// Packages whose name or title has `text`, names first.
pub fn filter_packages<'a>(packages: &'a [Package], text: &str) -> Vec<&'a Package> {
    let q = text.trim().to_lowercase();
    if q.is_empty() {
        return packages.iter().collect();
    }
    let named = |p: &Package| p.name.to_lowercase().contains(&q);
    let mut out: Vec<&Package> = packages.iter().filter(|p| named(p)).collect();
    out.extend(
        packages
            .iter()
            .filter(|p| !named(p) && p.title.to_lowercase().contains(&q)),
    );
    out
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// A pip requirement: `name`, `name[extra,other]`, then version clauses
/// like `>=1.10,<2`.
fn is_requirement(text: &str) -> bool {
    let mut rest = text;
    let Some(first) = rest.chars().next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    let end = rest
        .find(|c: char| !(is_word(c) || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    rest = &rest[end..];
    if let Some(after) = rest.strip_prefix('[') {
        let Some(close) = after.find(']') else {
            return false;
        };
        let extras = &after[..close];
        if extras.is_empty()
            || !extras
                .chars()
                .all(|c| is_word(c) || matches!(c, '.' | ',' | '-'))
        {
            return false;
        }
        rest = &after[close + 1..];
    }
    if rest.is_empty() {
        return true;
    }
    rest.split(',').all(|clause| {
        let Some(op) = clause.chars().next().filter(|c| "<>=!~".contains(*c)) else {
            return false;
        };
        let version = clause[op.len_utf8()..]
            .strip_prefix('=')
            .unwrap_or(&clause[op.len_utf8()..]);
        !version.is_empty()
            && version
                .chars()
                .all(|c| is_word(c) || matches!(c, '.' | '*' | '+' | '-'))
    })
}

fn is_r_package(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
}

/// A GitHub repository: `owner/repo`.
fn is_github(name: &str) -> bool {
    let part = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    name.split_once('/')
        .is_some_and(|(owner, repo)| part(owner) && part(repo))
}

/// The names typed to install: R's package names or GitHub `owner/repo`
/// (separated by spaces or commas), or pip's requirements
/// (`scanpy[leiden]>=1.10`). None when one isn't a name.
pub fn package_names(text: &str, language: &str) -> Option<Vec<String>> {
    let python = is_python(language);
    let names: Vec<String> = text
        .split(|c: char| c.is_whitespace() || (!python && c == ','))
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .collect();
    let valid = |n: &String| {
        if python {
            is_requirement(n)
        } else {
            is_r_package(n) || is_github(n)
        }
    };
    (!names.is_empty() && names.iter().all(valid)).then_some(names)
}

/// The topic to open for a package: R's package overview, Python's module.
pub fn package_topic(pkg: &Package, language: &str) -> HelpTopic {
    if language.eq_ignore_ascii_case("r") {
        return HelpTopic {
            topic: String::new(),
            package: Some(pkg.name.clone()),
        };
    }
    let wanted = pkg.name.to_lowercase().replace('-', "_");
    let module = pkg
        .modules
        .iter()
        .find(|m| m.to_lowercase() == wanted)
        .or_else(|| pkg.modules.iter().find(|m| !m.starts_with('_')))
        .cloned()
        .unwrap_or_else(|| pkg.name.replace('-', "_"));
    HelpTopic {
        topic: module,
        package: None,
    }
}

/// Opens a package's help, as a click on its row does today.
///
/// The Help pane is being built by another agent: this is the one place
/// the Packages pane asks it, to be pointed at Help's own call once it
/// lands. Until then it picks the Help tab and says what was asked.
pub fn open_help(wb: &Workbench, topic: HelpTopic) {
    wb.layout.pick(RightTab::Help);
    let what = match (&topic.package, topic.topic.is_empty()) {
        (Some(package), true) => format!("the {package} package"),
        _ => topic.topic.clone(),
    };
    wb.notice
        .notice(format!("Help for {what} comes with the Help pane."));
}

/// Updates for what's installed now, by name: one updated since drops out.
fn pending<'a>(
    updates: &'a PackageUpdates,
    listed: Option<&Listed>,
) -> Vec<(&'a str, &'a PackageUpdate)> {
    let now: HashMap<&str, &str> = listed
        .map(|l| {
            l.packages
                .iter()
                .map(|p| (p.name.as_str(), p.version.as_str()))
                .collect()
        })
        .unwrap_or_default();
    let mut out: Vec<(&str, &PackageUpdate)> = Vec::new();
    for u in &updates.updates {
        if now.get(u.name.as_str()) == Some(&u.installed.as_str())
            && !out.iter().any(|(n, _)| *n == u.name)
        {
            out.push((u.name.as_str(), u));
        }
    }
    out
}

fn short_error(err: &str) -> String {
    let err = err.strip_prefix("daemon error: ").unwrap_or(err);
    err.strip_prefix("could not check for updates: ")
        .unwrap_or(err)
        .to_string()
}

/// A session event: a run the user started finishing in the listed
/// session may have changed what's installed.
pub fn session_event(wb: &Workbench, event: &Event) {
    let pk = &wb.packages;
    let Some(run) = &event.run else {
        return;
    };
    match event.msg_type.as_str() {
        EVENT_RUN_STARTED if event.content["quiet"].as_bool() != Some(true) => {
            pk.runs.borrow_mut().insert(run.clone());
        }
        EVENT_RUN_FINISHED if pk.runs.borrow_mut().remove(run) => {
            if pk.session.get_untracked().as_deref() != Some(event.session.as_str()) {
                return;
            }
            let stale = pk.stale;
            wb.task(async move {
                timer(REFRESH).await;
                stale.set(true);
            });
        }
        _ => {}
    }
}

/// Reads the list for the listed session.
pub fn refresh(wb: &Workbench) {
    let pk = wb.packages.clone();
    let (Some(daemon), Some(session)) = (wb.daemon(), pk.session.get_untracked()) else {
        return;
    };
    pk.generation.set(pk.generation.get() + 1);
    let mine = pk.generation.get();
    batch(|| {
        pk.stale.set(false);
        pk.loading.set(true);
    });
    let read = daemon.call::<Listed>(Call::ListPackages { session });
    wb.task(async move {
        let read = read.await;
        if pk.generation.get() != mine {
            return;
        }
        batch(|| {
            pk.loading.set(false);
            match read {
                Ok(read) => {
                    pk.listed.set(Some(read));
                    pk.error.set(None);
                }
                // Busy with other code: read again when it finishes.
                Err(err) if format!("{err:#}").contains(BUSY) => {}
                Err(err) => pk.error.set(Some(format!("{err:#}"))),
            }
        });
    });
}

fn check_updates(wb: &Workbench) {
    let pk = wb.packages.clone();
    let (Some(daemon), Some(session)) = (wb.daemon(), pk.session.get_untracked()) else {
        return;
    };
    pk.checking.set(true);
    let name = pk.language_name();
    let found = daemon.call::<PackageUpdates>(Call::PackageUpdates {
        session: session.clone(),
    });
    wb.task(async move {
        let found = found.await;
        pk.checking.set(false);
        if pk.session.get_untracked().as_deref() != Some(&session) {
            return;
        }
        pk.updates.set(Some(found.map_err(|err| {
            let err = format!("{err:#}");
            if err.contains(BUSY) {
                format!("{name} is busy; check again once it finishes.")
            } else {
                format!("Could not check for updates: {}", short_error(&err))
            }
        })));
    });
}

/// The changes from the pane: the session's R and one of its libraries
/// (the last chosen when it is one, else the first it can write to), or
/// its Python environment. An R update changes each package in the library
/// it is in, one change per library, and leaves those in a library the
/// session can't write to (`skipped`, in plain words). Also the libraries
/// a single install can go into.
fn package_changes(
    pk: &Packages,
    action: PackageAction,
    packages: Vec<String>,
    prefs: &InstallPrefs,
) -> Result<PaneChanges, String> {
    let listed = pk
        .listed
        .get_untracked()
        .ok_or("The package list isn't ready yet.")?;
    let name = pk.language_name();
    let unknown = format!(
        "Sandhill couldn't tell which {name} this session runs. Refresh the list and try again."
    );
    if listed.program.is_empty() {
        return Err(unknown);
    }
    let change = |target, packages| PackageChange {
        action,
        target,
        packages,
        tool: None,
        reason: "From the Packages pane".into(),
    };
    if name == "Python" {
        if listed.prefix.is_empty() {
            return Err(unknown);
        }
        let target = InstallTarget::Python {
            prefix: listed.prefix.clone(),
            python: listed.program.clone(),
        };
        return Ok((vec![change(target, packages)], Vec::new(), Vec::new()));
    }
    let writable = &listed.writable_libraries;
    let library_of = |package: &str| {
        listed
            .packages
            .iter()
            .find(|p| p.name == package)
            .map(|p| p.library.clone())
            .unwrap_or_default()
    };
    let at = |library: String| InstallTarget::R {
        r: listed.program.clone(),
        library,
    };
    Ok(match action {
        PackageAction::Install => {
            let target = review::r_target(listed.program.clone(), writable, prefs);
            (vec![change(target, packages)], writable.clone(), Vec::new())
        }
        // Removed from where it is.
        PackageAction::Remove => {
            let library = packages.first().map(|p| library_of(p)).unwrap_or_default();
            (vec![change(at(library), packages)], Vec::new(), Vec::new())
        }
        // Updated where it is, so no second copy goes elsewhere.
        PackageAction::Update => {
            let mut groups: Vec<(String, Vec<String>)> = Vec::new();
            for package in packages {
                let library = library_of(&package);
                match groups.iter_mut().find(|(l, _)| *l == library) {
                    Some((_, names)) => names.push(package),
                    None => groups.push((library, vec![package])),
                }
            }
            let (open, closed): (Vec<_>, Vec<_>) =
                groups.into_iter().partition(|(l, _)| writable.contains(l));
            let skipped = closed
                .into_iter()
                .map(|(library, names)| {
                    let library = if library.is_empty() {
                        "a library Sandhill couldn't find".to_string()
                    } else {
                        library
                    };
                    format!(
                        "Can't be updated here: {} in {library}, which this R can't write to.",
                        review::names(&names)
                    )
                })
                .collect();
            let changes = open
                .into_iter()
                .map(|(library, names)| change(at(library), names))
                .collect();
            (changes, Vec::new(), skipped)
        }
    })
}

/// Works out what installing, updating or removing `packages` does, shown
/// under `row`'s package (else at the top) before it runs; an install runs
/// at once when Install Without Asking applies.
fn ask_packages(wb: &Workbench, action: PackageAction, packages: Vec<String>, row: Option<String>) {
    let pk = wb.packages.clone();
    let Some(daemon) = wb.daemon() else {
        return;
    };
    if packages.is_empty() || pk.busy() {
        return;
    }
    let id = pk.next_plan();
    batch(|| {
        pk.review.set(Some(PaneReview {
            plans: vec![Review::Planning],
            ids: vec![id],
            skipped: Vec::new(),
            row,
            libraries: Vec::new(),
        }));
        pk.job_error.set(None);
    });
    let prefs = daemon.call::<InstallPrefs>(Call::InstallPrefs);
    let wb2 = wb.clone();
    wb.task(async move {
        // Without saved choices, everything asks.
        let prefs = prefs.await.unwrap_or_default();
        let changes = package_changes(&pk, action, packages, &prefs);
        if !pk
            .review
            .with_untracked(|r| r.as_ref().is_some_and(|r| r.ids == [id]))
        {
            return;
        }
        let (changes, libraries, skipped) = match changes {
            Ok(found) => found,
            Err(err) => {
                pk.review.update(|r| {
                    if let Some(r) = r {
                        r.plans = vec![Review::Error(err)];
                    }
                });
                return;
            }
        };
        let count = changes.len();
        pk.review.update(|r| {
            if let Some(r) = r {
                r.plans = vec![Review::Planning; count];
                r.ids = vec![0; count];
                r.skipped = skipped;
                r.libraries = libraries;
            }
        });
        let single = count == 1;
        for (ix, mut change) in changes.into_iter().enumerate() {
            let automatic = review::automatic_tool(&change, &prefs).filter(|_| single);
            change.tool = automatic;
            plan_packages(&wb2, ix, change, automatic);
        }
    });
}

/// Works out the change at `ix` of the review.
fn plan_packages(wb: &Workbench, ix: usize, change: PackageChange, automatic: Option<InstallTool>) {
    let pk = wb.packages.clone();
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let id = pk.next_plan();
    let mut placed = false;
    pk.review.update(|r| {
        if let Some(r) = r.as_mut().filter(|r| ix < r.plans.len()) {
            r.plans[ix] = Review::Planning;
            r.ids[ix] = id;
            placed = true;
        }
    });
    if !placed {
        return;
    }
    let planned = daemon.call::<PackagePlan>(Call::PlanPackages { change });
    let wb2 = wb.clone();
    wb.task(async move {
        let planned = planned.await;
        let current = pk
            .review
            .with_untracked(|r| r.as_ref().is_some_and(|r| r.ids.get(ix) == Some(&id)));
        if !current {
            return;
        }
        if let (Some(tool), Ok(plan)) = (automatic, &planned)
            && plan.change.tool == Some(tool)
            && review::runnable(plan)
        {
            run_plans(&wb2, vec![plan.clone()], true);
            return;
        }
        pk.review.update(|r| {
            if let Some(r) = r {
                r.plans[ix] = planned.into();
            }
        });
    });
}

/// Another tool or library for the change at `ix`: worked out again.
fn change_plan(wb: &Workbench, ix: usize, choice: Choice) {
    let Some(Review::Ready(plan)) = wb
        .packages
        .review
        .with_untracked(|r| r.as_ref().and_then(|r| r.plans.get(ix).cloned()))
    else {
        return;
    };
    let mut change = plan.change.clone();
    choice.apply(&mut change);
    if change != plan.change {
        plan_packages(wb, ix, change, None);
    }
}

/// Runs the shown changes that can run.
fn run_reviewed(wb: &Workbench) {
    let plans: Vec<PackagePlan> = wb.packages.review.with_untracked(|r| {
        r.as_ref()
            .map(|r| {
                r.plans
                    .iter()
                    .filter_map(|r| match r {
                        Review::Ready(plan) if review::runnable(plan) => Some(plan.clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    });
    run_plans(wb, plans, false);
}

/// Runs `plans` as jobs, each starting when the one before finishes.
fn run_plans(wb: &Workbench, plans: Vec<PackagePlan>, automatic: bool) {
    let pk = &wb.packages;
    if pk.busy() {
        return;
    }
    let mut plans = plans.into_iter();
    let Some(first) = plans.next() else {
        return;
    };
    *pk.queue.borrow_mut() = plans.collect();
    run_packages(wb, first, automatic);
}

fn run_packages(wb: &Workbench, plan: PackagePlan, automatic: bool) {
    let pk = wb.packages.clone();
    let Some(daemon) = wb.daemon() else {
        return;
    };
    if pk.busy() {
        return;
    }
    // An updated module already imported stays the old one until the
    // session restarts.
    let restart = plan.change.action == PackageAction::Update
        && matches!(plan.change.target, InstallTarget::Python { .. })
        && pk.listed.with_untracked(|l| {
            l.as_ref().is_some_and(|l| {
                l.packages
                    .iter()
                    .any(|p| p.loaded && plan.change.packages.contains(&p.name))
            })
        });
    let notice = if automatic {
        Some(review::auto_notice(&plan))
    } else if restart {
        Some("Restart the session to use the new version.".to_string())
    } else {
        None
    };
    let mut title = review::progress_title(&plan.change);
    if plan.change.action == PackageAction::Update
        && matches!(plan.change.target, InstallTarget::R { .. })
    {
        title = format!("{title} in {}", plan.folder);
    }
    batch(|| {
        pk.review.set(None);
        pk.job.set(None);
        pk.job_error.set(None);
        pk.starting.set(true);
    });
    let change = plan.change.clone();
    let started = daemon.call::<QuickInstalling>(Call::RunPackages {
        change: change.clone(),
    });
    let wb2 = wb.clone();
    wb.task(async move {
        let started = started.await;
        pk.starting.set(false);
        match started {
            Ok(started) => {
                let mut job = Job::new(started.job, Some(started.log), title);
                job.change = Some(change);
                pk.job.set(Some(PaneJob {
                    job: job.clone(),
                    notice,
                }));
                let (follow, wb3) = (pk.clone(), wb2.clone());
                let id = job.id.clone();
                install_job::watch(daemon, &job, move |status| {
                    job_status(&wb3, &follow, &id, status)
                })
                .await;
            }
            Err(err) => {
                let rest = packages_left(&pk);
                pk.job_error
                    .set(Some(format!("{title} didn't start: {err:#}{rest}")));
            }
        }
    });
}

/// Drops the changes waiting to run, saying which, after one failed.
fn packages_left(pk: &Packages) -> String {
    let left: Vec<String> = std::mem::take(&mut *pk.queue.borrow_mut())
        .iter()
        .map(|plan| {
            format!(
                "{} in {}",
                review::names(&plan.change.packages),
                plan.folder
            )
        })
        .collect();
    if left.is_empty() {
        String::new()
    } else {
        format!(" So these weren't updated: {}.", left.join("; "))
    }
}

/// A package job's output and end: the list is read again when it ends,
/// and the next change waiting starts after one that worked.
fn job_status(wb: &Workbench, pk: &Packages, id: &str, status: install_job::JobStatus) -> bool {
    let mut finished = None;
    let mut found = false;
    pk.job.update(|j| {
        if let Some(running) = j.as_mut().filter(|j| j.job.id == id) {
            running.job.update(status);
            finished = running.job.finished;
            found = true;
        }
    });
    if !found {
        return false;
    }
    match finished {
        Some(false) => {
            let left = packages_left(pk);
            pk.job.update(|j| {
                if let Some(running) = j {
                    running.notice = (!left.is_empty()).then(|| left.trim_start().to_string());
                }
            });
        }
        Some(true) => {
            pk.stale.set(true);
            // The missing-packages bar and errors look again.
            crate::missing_packages::installed(wb);
            let next = {
                let mut queue = pk.queue.borrow_mut();
                (!queue.is_empty()).then(|| queue.remove(0))
            };
            if let Some(next) = next {
                run_packages(wb, next, false);
            }
        }
        None => {}
    }
    true
}

fn update_packages(wb: &Workbench, names: Vec<String>, row: Option<String>) {
    ask_packages(wb, PackageAction::Update, names, row);
}

/// Install… with what was typed: the review, or why a name isn't one.
pub fn install_typed(wb: &Workbench) {
    let pk = &wb.packages;
    let typed = pk.names.get_untracked();
    let Some(picked) = package_names(&typed, &pk.language.get_untracked()) else {
        pk.invalid.set(true);
        return;
    };
    if pk.listed.with_untracked(Option::is_none) || pk.busy() {
        return;
    }
    ask_packages(wb, PackageAction::Install, picked, None);
    batch(|| {
        pk.names.set(String::new());
        pk.invalid.set(false);
        pk.installing.set(false);
    });
}

fn remove_package(wb: &Workbench, name: String) {
    ask_packages(wb, PackageAction::Remove, vec![name.clone()], Some(name));
}

fn job_fix(wb: &Workbench, fix: FailureFix) {
    let pk = wb.packages.clone();
    match fix {
        FailureFix::InstallDeveloperTools => {
            let Some(daemon) = wb.daemon() else {
                return;
            };
            let job = pk.job;
            wb.task(install_job::request_developer_tools(daemon, move |state| {
                job.update(|j| {
                    if let Some(j) = j {
                        j.job.developer_tools = Some(state);
                    }
                })
            }));
        }
        FailureFix::OtherTool { tool, change } => {
            if pk.busy() || pk.review.with_untracked(Option::is_some) {
                return;
            }
            let Some(change) = pk
                .job
                .with_untracked(|j| j.as_ref().and_then(|j| j.job.alternative(tool, change)))
            else {
                return;
            };
            batch(|| {
                pk.job.set(None);
                pk.review.set(Some(PaneReview {
                    plans: vec![Review::Planning],
                    ids: vec![0],
                    skipped: Vec::new(),
                    row: None,
                    libraries: Vec::new(),
                }));
            });
            plan_packages(wb, 0, change, None);
        }
        FailureFix::FreeUpSpace => crate::welcome::show_device_resources(&wb.host),
    }
}

// ---- Drawing -------------------------------------------------------------

/// The buttons on the right of the Packages tab's strip: check for
/// updates, install, refresh.
pub fn tools(wb: &Workbench) -> View {
    let pk = wb.packages.clone();
    let (a, b, c) = (pk.clone(), pk.clone(), pk.clone());
    let (w1, w2) = (wb.clone(), wb.clone());
    let (checking, installing, session) = (pk.checking, pk.installing, pk.session);
    let listed = pk.listed;
    view()
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .justify_end()
        .child(
            look::icon_button("doc.download", false, || false)
                .test_id("check-updates")
                .tooltip(look::tip("Check for updates"))
                .label("Check for updates")
                .off_when(move || listed.with(Option::is_none) || checking.get())
                .on_press(move || {
                    if a.listed.with_untracked(Option::is_some) && !a.checking.get_untracked() {
                        check_updates(&w1);
                    }
                }),
        )
        .child(
            look::icon_button("add", false, move || installing.get())
                .test_id("install-packages")
                .tooltip(look::tip("Install packages"))
                .label("Install packages")
                .off_when(move || b.listed.with(Option::is_none) || b.busy_tracked())
                .on_press(move || {
                    if c.listed.with_untracked(Option::is_some) && !c.busy() {
                        c.installing.update(|i| *i = !*i);
                    }
                }),
        )
        .child(
            look::icon_button("refresh", false, || false)
                .test_id("refresh-packages")
                .tooltip(look::tip("Refresh"))
                .label("Refresh packages")
                .off_when(move || session.with(Option::is_none))
                .on_press(move || refresh(&w2)),
        )
}

/// The Packages tab's body: the filter floating under the strip, then the
/// install box, the review, the job, the updates found, and the list.
pub fn pane(wb: &Workbench) -> AnyElement {
    let p = palette();
    let pk = wb.packages.clone();
    // The list follows the Console's session, and is read when the pane
    // shows and it is out of date.
    let (follow, wb_follow) = (pk.clone(), wb.clone());
    let l = wb.layout;
    effect(move || {
        let current = wb_follow.bottom.console.current_session();
        let shown = l.showing(LeftTab::Packages);
        let stale = follow.stale.get();
        let loading = follow.loading.get();
        untracked(|| {
            follow.follow(current);
            if stale && !loading && shown && follow.session.get_untracked().is_some() {
                refresh(&wb_follow);
            }
        });
    });
    let filter_bar = view()
        .flex_row()
        .items_center()
        .h(px(filter_height()))
        .gap(px(look::GAP_8))
        .px(px(look::PANE_PAD_X))
        .border_b(px(0.5))
        .border_b_color(p.glass_edge)
        .child(
            view()
                .flex_1()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_4))
                .child(icon("filter", look::icon, p.faint))
                .child(
                    widgets::field(pk.filter, "Filter packages")
                        .flex_1()
                        .test_id("packages-filter"),
                ),
        )
        .child({
            let listed = pk.listed;
            text(move || {
                listed.with(|l| {
                    l.as_ref()
                        .map(|l| format!("{} installed", l.packages.len()))
                        .unwrap_or_default()
                })
            })
            .text_size(move || px(look::small()))
            .text_color(p.faint)
        });
    let (i_pk, i_wb) = (pk.clone(), wb.clone());
    let (r_pk, r_wb) = (pk.clone(), wb.clone());
    let (j_pk, j_wb) = (pk.clone(), wb.clone());
    let (u_pk, u_wb) = (pk.clone(), wb.clone());
    let (b_pk, b_wb) = (pk.clone(), wb.clone());
    let installing = pk.installing;
    let listed = pk.listed;
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        // The list starts below the filter row rather than under it (pane
        // bars are solid; Juanjose after stage 3, question 380).
        .child(
            scroll()
                .flex_1()
                .mt(px(bar_over() + filter_height()))
                .child(
                    view()
                        .pb(px(look::PANE_PAD_Y))
                        .child(when(
                            move || installing.get() && listed.with(Option::is_some),
                            move || install_box(&i_wb, &i_pk),
                        ))
                        .child(dynamic(move || {
                            r_pk.review
                                .with(|r| r.as_ref().is_some_and(|r| r.row.is_none()))
                                .then(|| review_card(&r_wb))
                                .flatten()
                        }))
                        .child(dynamic(move || job_line(&j_wb, &j_pk)))
                        .child(dynamic(move || updates_bar(&u_wb, &u_pk)))
                        .child(dynamic(move || list(&b_wb, &b_pk))),
                ),
        )
        .child(
            filter_bar
                .absolute()
                .top(move || px(bar_over()))
                .left(px(0.0))
                .right(px(0.0))
                .bg(look::bar_bg(false)),
        )
        .into_element()
}

fn note_line(s: impl Into<String>, color: AdaptiveColor) -> View {
    view()
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .child(text(s.into()).text_color(color))
}

fn install_box(wb: &Workbench, pk: &Packages) -> View {
    let p = palette();
    let python = pk.python();
    let how = if python {
        "Type pip names, like scanpy or scikit-learn>=1.5. Sandhill shows the tool, the folder and the command before anything runs."
    } else {
        "Type package names or a GitHub owner/repo. Sandhill shows the tool, the library and the command before anything runs."
    };
    let bad = if python {
        "Type package names, separated by spaces."
    } else {
        "Type package names or GitHub owner/repo, separated by spaces."
    };
    let (names, invalid) = (pk.names, pk.invalid);
    let (submit, press) = (wb.clone(), wb.clone());
    let (busy_pk, edit_pk) = (pk.clone(), pk.clone());
    let close = pk.installing;
    view()
        .gap(px(look::GAP_4))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .border_b(px(0.5))
        .border_b_color(p.glass_edge)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(widgets::on_escape(
                    widgets::field(names, "Packages to install")
                        .flex_1()
                        .test_id("packages-names")
                        .auto_focus(true)
                        .on_change(move |t: &str| {
                            edit_pk.names.set(t.to_string());
                            edit_pk.invalid.set(false);
                        })
                        .on_submit(move |_: &str| install_typed(&submit)),
                    move || close.set(false),
                ))
                .child(dynamic(move || {
                    let typed = !names.with(|n| n.trim().is_empty());
                    let press = press.clone();
                    widgets::enabled(
                        widgets::button("Install…", None, Kind::Primary, Size::Card)
                            .test_id("install-go")
                            .on_press(move || install_typed(&press)),
                        typed && !busy_pk.busy_tracked(),
                    )
                })),
        )
        .child(
            text(move || if invalid.get() { bad } else { how })
                .text_size(move || px(look::small()))
                .text_color(move || if invalid.get() { p.err } else { p.faint }),
        )
}

/// The changes being shown, with Cancel and the verb.
fn review_card(wb: &Workbench) -> Option<View> {
    let p = palette();
    let shown = wb.packages.review.get()?;
    let (cancel, run, space, pick) = (wb.clone(), wb.clone(), wb.clone(), wb.clone());
    let actions = Actions {
        cancel: Rc::new(move || cancel.packages.review.set(None)),
        run: Rc::new(move || run_reviewed(&run)),
        space: Rc::new(move || crate::welcome::show_device_resources(&space.host)),
        pick: Rc::new(move |ix, choice| change_plan(&pick, ix, choice)),
    };
    Some(
        review::packages(&shown.plans, &shown.skipped, &shown.libraries, &actions)
            .test_id("packages-review")
            .border_b(px(0.5))
            .border_b_color(p.glass_edge),
    )
}

/// The running or last package job, with Show Details.
fn job_line(wb: &Workbench, pk: &Packages) -> Option<View> {
    let p = palette();
    if pk.starting.get() {
        return Some(note_line("Starting…", p.muted).text_size(move || px(look::small())));
    }
    if let Some(err) = pk.job_error.get() {
        return Some(note_line(err, p.err).text_size(move || px(look::small())));
    }
    let running = pk.job.get()?;
    let job = pk.job;
    let toggle: Rc<dyn Fn()> = Rc::new(move || {
        job.update(|j| {
            if let Some(j) = j {
                j.job.details = !j.job.details;
            }
        })
    });
    let fixer = wb.clone();
    let fix = install_job::fix_button(
        &running.job,
        running.job.fix(),
        Rc::new(move |fix| job_fix(&fixer, fix)),
    );
    let mut v = install_job::job_view(&running.job, toggle, fix);
    if running.job.finished.is_some() {
        if let Some(notice) = running.notice.clone() {
            v = v.child(text(notice).text_color(p.text));
        }
        let done = pk.job;
        v = v.child(
            view().flex_row().justify_end().child(
                widgets::button("Done", None, Kind::Plain, Size::Row)
                    .test_id("packages-job-done")
                    .on_press(move || done.set(None)),
            ),
        );
    }
    Some(v.border_b(px(0.5)).border_b_color(p.glass_edge))
}

fn updates_bar(wb: &Workbench, pk: &Packages) -> Option<View> {
    let p = palette();
    let checking = pk.checking.get();
    let updates = pk.updates.get();
    if !checking && updates.is_none() {
        return None;
    }
    let listed = pk.listed.get();
    let python = is_python(&pk.language.get());
    let mut failed = false;
    let mut names: Vec<String> = Vec::new();
    let said = if checking {
        if python && listed.as_ref().is_some_and(|l| l.conda) {
            "Checking conda's channels and PyPI for updates…".to_string()
        } else if python {
            "Checking PyPI for updates…".to_string()
        } else if listed.as_ref().is_some_and(|l| l.bioconductor) {
            "Checking CRAN and Bioconductor for updates…".to_string()
        } else {
            "Checking CRAN for updates…".to_string()
        }
    } else {
        match updates? {
            Err(err) => {
                failed = true;
                err
            }
            Ok(found) => {
                names = pending(&found, listed.as_ref())
                    .iter()
                    .map(|(n, _)| n.to_string())
                    .collect();
                let missed = if found.unreached.is_empty() {
                    String::new()
                } else {
                    format!(" Couldn't reach {}.", found.unreached.join(", "))
                };
                let n = names.len();
                if n == 0 {
                    format!("Everything is up to date.{missed}")
                } else {
                    format!(
                        "{n} update{}: {}.{missed}",
                        if n == 1 { "" } else { "s" },
                        names.join(", ")
                    )
                }
            }
        }
    };
    let mut bar = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .border_b(px(0.5))
        .border_b_color(p.glass_edge)
        .text_size(move || px(look::small()))
        .child(
            text(said)
                .flex_1()
                .min_w(px(0.0))
                .text_color(if failed { p.err } else { p.muted }),
        );
    if !checking && !names.is_empty() {
        let w = wb.clone();
        bar = bar.child(widgets::enabled(
            widgets::button("Update All", None, Kind::Plain, Size::Row)
                .test_id("update-all")
                .on_press(move || update_packages(&w, names.clone(), None)),
            !pk.busy_tracked(),
        ));
    }
    if !checking {
        let hide = pk.updates;
        bar = bar.child(
            look::close_button()
                .test_id("hide-updates")
                .on_press(move || hide.set(None)),
        );
    }
    Some(bar)
}

/// What's installed, attached (or imported) first, with the review under
/// the row it is for.
fn list(wb: &Workbench, pk: &Packages) -> View {
    let p = palette();
    let mut body = view().min_w(px(0.0));
    let Some(_) = pk.session.get() else {
        return body.child(note_line(
            "Start R or Python in the Console, and its installed packages show here.",
            p.muted,
        ));
    };
    let language = pk.language.get();
    let python = is_python(&language);
    let name = if python { "Python" } else { "R" };
    if let Some(err) = pk.error.get() {
        body = body.child(note_line(err, p.err));
    }
    let listed = pk.listed.get();
    if listed.is_none() && pk.loading.get() {
        body = body.child(note_line(format!("Reading {name}'s packages…"), p.muted));
    }
    let Some(listed) = listed else {
        return body;
    };
    let filter = pk.filter.get();
    let shown = filter_packages(&listed.packages, &filter);
    if shown.is_empty() {
        body = body.child(note_line(
            format!("No packages match \"{}\".", filter.trim()),
            p.muted,
        ));
    }
    let updates = pk.updates.get();
    let updates: Vec<(&str, &PackageUpdate)> = match &updates {
        Some(Ok(found)) => pending(found, Some(&listed)),
        _ => Vec::new(),
    };
    let review_row = pk.review.with(|r| r.as_ref().and_then(|r| r.row.clone()));
    let (used, rest): (Vec<&Package>, Vec<&Package>) = shown.into_iter().partition(|p| p.attached);
    for (title, group) in [
        (if python { "Imported" } else { "Attached" }, used),
        ("Installed", rest),
    ] {
        if group.is_empty() {
            continue;
        }
        body = body.child(
            text(title)
                .px(px(look::PANE_PAD_X))
                .pt(px(look::PANE_PAD_Y))
                .pb(px(look::GAP_2))
                .text_size(move || px(look::group_heading()))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted),
        );
        for pkg in group {
            let update = updates
                .iter()
                .find(|(n, _)| *n == pkg.name)
                .map(|(_, u)| (*u).clone());
            body = body.child(package_row(wb, pkg, &language, update));
            if review_row.as_deref() == Some(pkg.name.as_str())
                && let Some(card) = untracked(|| review_card(wb))
            {
                body = body.child(card);
            }
        }
    }
    body
}

fn package_row(
    wb: &Workbench,
    pkg: &Package,
    language: &str,
    update: Option<PackageUpdate>,
) -> View {
    let p = palette();
    let asked = package_topic(pkg, language);
    let status = package_status(pkg, language);
    let help = wb.clone();
    let mut row = view()
        .flex_row()
        .items_center()
        .mx(px(look::GAP_4))
        .px(px(look::GAP_8))
        .gap(px(look::GAP_4))
        .h(move || px(look::row()))
        .rounded(px(look::CONTROL_RADIUS))
        .overflow_hidden()
        .cursor_pointer()
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .test_id(&format!("pkg-{}", pkg.name))
        .on_press(move || open_help(&help, asked.clone()))
        .child(icon("package", look::icon, p.faint))
        .child(
            text(pkg.name.clone())
                .flex_shrink_0()
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text)
                .number_of_lines(1),
        )
        .child(
            text(pkg.version.clone())
                .flex_shrink_0()
                .text_color(p.faint)
                .number_of_lines(1),
        )
        .child(
            text(pkg.title.clone())
                .flex_1()
                .min_w(px(0.0))
                .italic()
                .text_color(p.muted)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail),
        );
    row = match update {
        Some(u) => {
            let (w, name) = (wb.clone(), pkg.name.clone());
            row.child(
                view()
                    .flex_row()
                    .items_center()
                    .flex_shrink_0()
                    .h(move || px(look::control_row()))
                    .px(px(look::GAP_6))
                    .rounded(px(look::CONTROL_RADIUS))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
                    .test_id(&format!("pkg-update-{}", pkg.name))
                    .on_press(move || update_packages(&w, vec![name.clone()], Some(name.clone())))
                    .child(
                        text(format!("update {}", u.available))
                            .text_size(move || px(look::small()))
                            .text_color(p.accent),
                    ),
            )
        }
        None => row.child(
            text(status)
                .flex_shrink_0()
                .text_size(move || px(look::small()))
                .text_color(p.faint),
        ),
    };
    if !pkg.base {
        let (w, name) = (wb.clone(), pkg.name.clone());
        row = row.child(
            look::icon_button("delete", false, || false)
                .test_id(&format!("pkg-remove-{}", pkg.name))
                .tooltip(look::tip("Remove"))
                .label(format!("Remove {}", pkg.name))
                .on_press(move || remove_package(&w, name.clone())),
        );
    }
    row
}

// ---- Checks ----------------------------------------------------------------

/// The check aid's commands for this pane (`src/checks.rs`): `None` when
/// `command` isn't one of them.
///
/// - `packages-refresh`: read the list again;
/// - `packages-filter TEXT`: the filter box;
/// - `packages-list`: log the packages listed (names, then how many);
/// - `packages-install NAMES`: Install… with NAMES typed (the review);
/// - `packages-remove NAME`: a row's remove button (the review);
/// - `packages-review`: log what the review shows;
/// - `packages-cancel`: the review's Cancel;
/// - `packages-irkernel`: log the R installations offered IRkernel.
pub(crate) fn checks(
    wb: &Workbench,
    command: &str,
    arg: &str,
) -> Option<Result<Option<String>, String>> {
    let pk = &wb.packages;
    let result = match command {
        "packages-refresh" => {
            refresh(wb);
            Ok(None)
        }
        "packages-filter" => {
            pk.filter.set(arg.to_string());
            Ok(None)
        }
        "packages-list" => Ok(Some(pk.listed.with_untracked(|l| match l {
            Some(l) => format!(
                "packages: {} ({} listed, {})",
                l.packages
                    .iter()
                    .take(12)
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                l.packages.len(),
                pk.language.get_untracked()
            ),
            None => format!(
                "packages: none listed (session {:?}, loading {}, error {:?})",
                pk.session.get_untracked(),
                pk.loading.get_untracked(),
                pk.error.get_untracked()
            ),
        }))),
        "packages-install" => {
            pk.installing.set(true);
            pk.names.set(arg.to_string());
            install_typed(wb);
            if pk.invalid.get_untracked() {
                Err(format!("{arg:?} isn't a package name"))
            } else {
                Ok(None)
            }
        }
        "packages-remove" => {
            remove_package(wb, arg.to_string());
            Ok(None)
        }
        "packages-review" => Ok(Some(pk.review.with_untracked(|r| match r {
            None => "review: none".to_string(),
            Some(r) => format!(
                "review: {}",
                r.plans
                    .iter()
                    .map(|plan| match plan {
                        Review::Planning => "planning".to_string(),
                        Review::Error(e) => format!("error: {e}"),
                        Review::Ready(plan) => format!(
                            "{} {} in {}: {}",
                            review::verb(plan.change.action),
                            review::names(&plan.change.packages),
                            plan.folder,
                            plan.refused.clone().unwrap_or_else(|| plan.command.clone())
                        ),
                    })
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        }))),
        "packages-cancel" => {
            pk.review.set(None);
            Ok(None)
        }
        "packages-irkernel" => Ok(Some(format!(
            "irkernel offers: {}",
            pk.irkernel.list.with_untracked(|l| l
                .iter()
                .map(|o| format!("{} ({})", irkernel::r_name(o), irkernel::r_place(o)))
                .collect::<Vec<_>>()
                .join(", "))
        ))),
        _ => return None,
    };
    Some(result)
}

/// What floats over this pane: its column's icon tabs (and the row naming
/// it, when it has tools).
fn bar_over() -> f32 {
    crate::panes::bar_over(crate::panes::Tab::Left(crate::layout::LeftTab::Packages))
}

#[cfg(test)]
mod tests {
    use super::{filter_packages, package_names, package_topic};
    use sandhill_proto::Package;

    fn pkg(name: &str, title: &str) -> Package {
        serde_json::from_value(serde_json::json!({
            "name": name, "version": "1.0", "title": title
        }))
        .unwrap()
    }

    #[test]
    fn names_are_checked() {
        assert_eq!(
            package_names("DESeq2, edgeR", "r"),
            Some(vec!["DESeq2".into(), "edgeR".into()])
        );
        assert_eq!(
            package_names("satijalab/seurat", "r"),
            Some(vec!["satijalab/seurat".into()])
        );
        assert!(package_names("bad name!", "r").is_none());
        assert_eq!(
            package_names("scanpy[leiden]>=1.10 scikit-learn", "python"),
            Some(vec!["scanpy[leiden]>=1.10".into(), "scikit-learn".into()])
        );
        assert!(package_names("scanpy>=", "python").is_none());
        assert!(package_names("  ", "python").is_none());
    }

    #[test]
    fn filter_and_topic() {
        let list = [pkg("limma", "Linear models"), pkg("edgeR", "Uses limma")];
        let names: Vec<&str> = filter_packages(&list, "LIMMA")
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(names, ["limma", "edgeR"]);
        let mut sk = pkg("scikit-learn", "");
        sk.modules = vec!["sklearn".into()];
        assert_eq!(package_topic(&sk, "python").topic, "sklearn");
        assert_eq!(
            package_topic(&pkg("DESeq2", ""), "r").package.as_deref(),
            Some("DESeq2")
        );
    }
}
