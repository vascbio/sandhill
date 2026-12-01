//! The first-run R and Python setup and kit review for Sandhill's own
//! folder (`app/src/welcome/start_screen/quick_tools/environment.rs`;
//! `docs/decisions/window.md`, "Sandhill's own R and Python"): where R and
//! Python come from, what the user will work on, then a review before Set
//! Up. Also the where-from line under the title, its choices with the
//! lock, and the copy report.

use std::cell::Cell;
use std::collections::{HashSet, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;

use super::lasting;
use sandhill_proto::{
    CORE_KIT, Call, CopyReport, EnvMode, InstallPrefs, InstallTarget, KITS, Kit, LockStatus,
    OWN_FOLDER, OwnRuntime, OwnSetup, OwnSetupPlan, PackageAction, PackageChange, PackagePlan,
    QuickReadiness, RSource,
};

use super::super::install_confirm::{self as review, Actions, Choice, Review};
use super::super::widgets::{self, Kind, wp};
use super::super::{Page, Welcome, prefs};
use super::{
    PackageRow, Section, boxed, btn, detail, ghost, install_in, python_rows, r_offers, reviews,
    row, row_d,
};
use crate::look;

const EXISTING: &str = "Use what's on this computer";
const OWN: &str = "Everything in one folder";
/// The setting that says the first-run setup was put off.
const DEFERRED: &str = "environmentSetupDeferred";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Source,
    Kits,
    Review,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum FirstRun {
    #[default]
    Done,
    CheckMode,
    CheckingMode,
    CheckReadiness,
}

#[derive(Clone, Debug, PartialEq)]
struct ExistingReview {
    plans: Vec<Review<PackagePlan>>,
    libraries: Vec<String>,
    quarto: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "one review shows at a time; boxing would only add noise"
)]
enum SetupReview {
    Own(Review<OwnSetupPlan>),
    Existing(ExistingReview),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Flow {
    step: Step,
    mode: EnvMode,
    setup: OwnSetup,
    back_to: Option<Page>,
    adding: bool,
    plan: Option<SetupReview>,
    details: bool,
    copy: bool,
    copy_details: bool,
    choosing: bool,
    requesting_tools: bool,
    tools_message: Option<(String, bool)>,
}

#[derive(Clone)]
pub(super) struct State {
    first_run: Signal<FirstRun>,
    pub(super) flow: Signal<Option<Flow>>,
    generation: Rc<Cell<u64>>,
    pub(super) switching: Signal<bool>,
    show_choices: Signal<bool>,
    switch_error: Signal<Option<String>>,
}

impl State {
    pub(super) fn new() -> Self {
        State {
            first_run: signal(if prefs::read()[DEFERRED].as_bool().unwrap_or(false) {
                FirstRun::Done
            } else {
                FirstRun::CheckMode
            }),
            flow: signal(None),
            generation: Rc::default(),
            switching: signal(false),
            show_choices: signal(false),
            switch_error: signal(None),
        }
    }

    /// Another device: an open setup is let go, and the first-run offer
    /// stays this computer's.
    pub(super) fn leave_device(&self) {
        self.bump();
        batch(|| {
            self.first_run.set(FirstRun::Done);
            self.flow.set(None);
            self.switching.set(false);
            self.show_choices.set(false);
            self.switch_error.set(None);
        });
    }

    fn bump(&self) -> u64 {
        let n = self.generation.get() + 1;
        self.generation.set(n);
        n
    }

    fn edit(&self, f: impl FnOnce(&mut Flow)) {
        self.flow.update(|flow| {
            if let Some(flow) = flow {
                f(flow);
            }
        });
    }

    /// Change… under the title (the check aid's `ready-change`).
    pub(super) fn toggle_choices(&self) {
        self.show_choices.set(!self.show_choices.get_untracked());
    }

    /// A first step's choice (the check aid's `ready-setup-mode`).
    pub(super) fn pick_mode(&self, mode: EnvMode) {
        self.edit(|flow| flow.mode = mode);
    }

    /// A kit's tick on the Kits step (the check aid's `ready-setup-kit`).
    pub(super) fn tick_kit(&self, id: &str, on: bool) {
        self.edit(|flow| {
            flow.setup.kits.retain(|k| k != id);
            if on {
                flow.setup.kits.push(id.into());
            }
        });
    }

    /// The R or Python tick (the check aid's `ready-setup-lang`).
    pub(super) fn tick_language(&self, r: bool, on: bool) {
        self.edit(|flow| {
            let prefix = if r {
                flow.setup.r = on;
                "r:"
            } else {
                flow.setup.python = on;
                "python:"
            };
            if !on {
                flow.setup.copy_from.retain(|id| !id.starts_with(prefix));
            }
        });
    }

    /// The folder the reviewed set-up goes in, when its review is ready.
    pub(super) fn reviewed_folder(&self) -> Option<String> {
        self.flow
            .with_untracked(|f| match f.as_ref().and_then(|f| f.plan.as_ref()) {
                Some(SetupReview::Own(Review::Ready(plan))) => Some(plan.setup.folder.clone()),
                _ => None,
            })
    }

    /// The setup is at its review, where Continue would set it up.
    pub(super) fn at_review(&self) -> bool {
        self.flow
            .with_untracked(|f| f.as_ref().is_some_and(|f| f.step == Step::Review))
    }
}

fn mode_label(mode: EnvMode) -> &'static str {
    match mode {
        EnvMode::Existing => EXISTING,
        EnvMode::Own => OWN,
    }
}

fn suggested(found: &QuickReadiness) -> EnvMode {
    if found.r.is_some() && (found.python.found.is_some() || !found.python.bare.is_empty()) {
        EnvMode::Existing
    } else {
        EnvMode::Own
    }
}

fn detected(found: &QuickReadiness) -> String {
    let r = found.r.as_ref().map(|r| {
        let source = match r.source {
            RSource::Cran => " (CRAN)",
            RSource::Homebrew => " (Homebrew)",
            RSource::Conda => " (conda)",
            RSource::Other => "",
        };
        let version = if r.version.is_empty() {
            String::new()
        } else {
            format!(" {}", r.version)
        };
        format!("R{version}{source}")
    });
    let python = found
        .python
        .found
        .as_ref()
        .map(|python| python_label(&python.version, &python.description))
        .or_else(|| {
            let env = found.python.bare.first()?;
            Some(python_label(&env.python, &format!("conda, {}", env.name)))
        });
    match (r, python) {
        (Some(r), Some(python)) => format!("We found {r} and {python} on this computer."),
        (Some(r), None) => format!("We found {r} on this computer, but no Python."),
        (None, Some(python)) => format!("We found {python} on this computer, but no R."),
        (None, None) => "No R or Python was found.".into(),
    }
}

fn python_label(version: &str, description: &str) -> String {
    let mut label = "Python".to_owned();
    if !version.is_empty() {
        label.push(' ');
        label.push_str(version);
    }
    if !description.is_empty() {
        label.push_str(" (");
        label.push_str(description);
        label.push(')');
    }
    label
}

pub(super) fn own_r_target(r: &OwnRuntime) -> InstallTarget {
    InstallTarget::R {
        r: format!("{}/bin/R", r.prefix),
        library: format!("{}/lib/R/library", r.prefix),
    }
}

fn kit_packages(kit: &Kit, mode: EnvMode, r: bool, python: bool) -> String {
    kit.r
        .iter()
        .filter(|_| r)
        .map(|&(name, _)| name)
        .chain(kit.python.iter().filter(|_| python).map(|&(conda, pypi)| {
            if mode == EnvMode::Own { conda } else { pypi }
        }))
        .chain(
            kit.conda_only
                .iter()
                .filter(|_| r)
                .map(|&name| if name == "quarto" { "Quarto" } else { name }),
        )
        .collect::<Vec<_>>()
        .join(", ")
}

/// A kit's tick, what it is for, its packages and any line of its own.
pub(super) fn kit_choice(tick: View, about: &str, packages: String, extra: Option<&str>) -> View {
    view()
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .gap(px(look::GAP_2))
        .child(view().flex_row().child(tick))
        .child(detail(about.to_owned()))
        .child(detail(packages))
        .child(extra.map(|line| detail(line.to_owned())))
}

/// A kit's own line under its packages: the Single-cell in Python kit stays
/// Scanpy for notebooks, and the guided analysis has its own environment
/// (drawn as "Kits").
pub(super) fn kit_line(kit: &Kit) -> Option<&'static str> {
    (kit.id == "singlecell-python").then_some(super::KITS_LINE)
}

fn existing_changes(
    found: &QuickReadiness,
    selected: &[String],
) -> (Vec<PackageChange>, Vec<String>) {
    let kits = || {
        std::iter::once(&CORE_KIT).chain(
            KITS.iter()
                .filter(|kit| selected.iter().any(|id| id == kit.id)),
        )
    };
    let mut changes = Vec::new();
    let mut gsva = None;
    let mut libraries = Vec::new();
    let make = |target, packages| PackageChange {
        action: PackageAction::Install,
        target,
        packages,
        tool: None,
        reason: "Selected for R and Python setup".into(),
    };
    if let Some(r) = &found.r {
        libraries = r
            .libraries
            .iter()
            .filter(|lib| lib.writable)
            .map(|lib| lib.path.clone())
            .collect();
        let target = review::r_target(r.path.clone(), &libraries, &found.prefs);
        let (source_package, packages): (Vec<_>, Vec<_>) = kits()
            .flat_map(|kit| kit.r.iter().map(|&(name, _)| name.to_owned()))
            .partition(|name| name == "GSVA");
        if !source_package.is_empty() {
            // GSVA has no conda build on Apple silicon. Its choice of tool
            // must not prevent the other selected packages from being installed.
            gsva = Some(make(target.clone(), source_package));
        }
        changes.push(make(target, packages));
    }
    let python = found
        .python
        .found
        .as_ref()
        .map(|python| InstallTarget::Python {
            prefix: python.prefix.clone(),
            python: python.program.clone(),
        })
        .or_else(|| {
            found.python.bare.first().map(|env| InstallTarget::Python {
                prefix: env.prefix.clone(),
                python: format!("{}/bin/python", env.prefix),
            })
        });
    if let Some(target) = python {
        let mut seen = HashSet::new();
        let packages = kits()
            .flat_map(|kit| kit.python.iter().map(|&(_, pypi)| pypi))
            .filter(|name| seen.insert(*name))
            .map(str::to_owned)
            .collect();
        changes.push(make(target, packages));
    }
    changes.extend(gsva);
    (changes, libraries)
}

// ---- The first run ---------------------------------------------------------

/// The first time Sandhill runs, Welcome asks where R and Python come from
/// (unless it was put off), once this Mac's daemon answers, while Welcome
/// shows Recent, Start an Analysis or R and Python and the user hasn't
/// picked a page.
pub fn offer_first_setup(w: &Welcome) {
    let w = w.clone();
    lasting(async move {
        loop {
            if !w.quick_first_run_step().await {
                return;
            }
            timer(Duration::from_millis(200)).await;
        }
    });
}

impl Welcome {
    /// One look at the first-run offer; false once it is settled.
    async fn quick_first_run_step(&self) -> bool {
        let q = &self.ready;
        let state = &q.environment;
        let first = state.first_run.get_untracked();
        if first == FirstRun::Done {
            return false;
        }
        let page = self.page.get_untracked();
        if self.inner.page_chosen.get()
            || !matches!(page, Page::Projects | Page::Analysis | Page::Ready)
        {
            state.first_run.set(FirstRun::Done);
            return false;
        }
        match q.readiness.get_untracked() {
            Some(Ok(found)) => {
                state.first_run.set(FirstRun::Done);
                if found.prefs.mode.is_none() {
                    self.quick_begin_setup(None, None, Some(page));
                }
                return false;
            }
            Some(Err(_)) if first == FirstRun::CheckReadiness => {
                state.first_run.set(FirstRun::Done);
                return false;
            }
            _ => {}
        }
        match first {
            FirstRun::CheckReadiness => {
                if q.readiness.with_untracked(Option::is_none) && !q.checking.get_untracked() {
                    self.quick_check();
                }
            }
            FirstRun::CheckMode => {
                let Some(daemon) = self.quick_daemon() else {
                    return true;
                };
                state.first_run.set(FirstRun::CheckingMode);
                let request = daemon.call::<InstallPrefs>(Call::InstallPrefs).await;
                if state.first_run.get_untracked() == FirstRun::CheckingMode {
                    state.first_run.set(match request {
                        Ok(prefs) if prefs.mode.is_none() => FirstRun::CheckReadiness,
                        _ => FirstRun::Done,
                    });
                }
            }
            FirstRun::CheckingMode | FirstRun::Done => {}
        }
        true
    }

    pub(super) fn quick_begin_own_kits(&self, python: bool, kit: Option<&'static str>) {
        self.quick_begin_setup(Some(EnvMode::Own), Some((python, kit)), None);
    }

    pub(super) fn quick_begin_setup(
        &self,
        mode: Option<EnvMode>,
        adding: Option<(bool, Option<&'static str>)>,
        back_to: Option<Page>,
    ) {
        let default_folder = self.quick_home().map_or_else(String::new, |home| {
            std::path::Path::new(&home)
                .join(OWN_FOLDER)
                .to_string_lossy()
                .into_owned()
        });
        let q = &self.ready;
        if q.busy_now()
            || q.checking.get_untracked()
            || q.setting_prefs.get_untracked()
            || q.environment.switching.get_untracked()
        {
            return;
        }
        let Some(found) = q.found_now() else {
            return;
        };
        let (setup, step) = if let Some((python, kit)) = adding {
            let Some(own) = &found.own else { return };
            let mut kits: Vec<_> = own
                .kits
                .iter()
                .filter(|id| KITS.iter().any(|kit| kit.id == id.as_str()))
                .cloned()
                .collect();
            if let Some(kit) = kit
                && !kits.iter().any(|id| id == kit)
            {
                kits.push(kit.into());
            }
            (
                OwnSetup {
                    folder: own.folder.clone(),
                    r: !python,
                    python,
                    kits,
                    copy_from: Vec::new(),
                },
                Step::Kits,
            )
        } else {
            (
                OwnSetup {
                    folder: found
                        .own
                        .as_ref()
                        .map_or(default_folder, |own| own.folder.clone()),
                    r: true,
                    python: true,
                    kits: vec!["bulk".into(), "plots".into()],
                    copy_from: Vec::new(),
                },
                Step::Source,
            )
        };
        let mode = mode.unwrap_or_else(|| suggested(&found));
        q.clear_review();
        q.environment.bump();
        batch(|| {
            q.python_form.set(None);
            q.environment.switch_error.set(None);
            q.environment.flow.set(Some(Flow {
                step,
                mode,
                setup,
                back_to,
                adding: adding.is_some(),
                plan: None,
                details: false,
                copy: false,
                copy_details: false,
                choosing: false,
                requesting_tools: false,
                tools_message: None,
            }));
        });
        // The set-up is for the device R and Python read (This Mac on the
        // first run), which Welcome's choice follows.
        self.show_page_on(Page::Ready, &q.host.get_untracked());
    }

    /// Set up later (`defer`: not asked again) or Cancel.
    pub(super) fn quick_leave_setup(&self, defer: bool) {
        let state = &self.ready.environment;
        if state.switching.get_untracked() {
            return;
        }
        let Some(flow) = state.flow.get_untracked() else {
            return;
        };
        if defer {
            prefs::save_flag(DEFERRED, true);
        }
        state.bump();
        state.flow.set(None);
        self.ready.clear_review();
        self.ready.python_form.set(None);
        if let Some(page) = flow.back_to {
            self.show_page(page);
        }
    }

    fn quick_choose_setup_folder(&self) {
        let state = &self.ready.environment;
        if state
            .flow
            .with_untracked(|f| f.as_ref().is_none_or(|f| f.choosing))
        {
            return;
        }
        state.edit(|flow| flow.choosing = true);
        let id = state.generation.get();
        let choose = self.quick_choose_path("Choose Sandhill's Environment Folder", false, true);
        let state = state.clone();
        lasting(async move {
            let folder = choose.await;
            if state.generation.get() == id {
                state.edit(|flow| {
                    flow.choosing = false;
                    if let Some(folder) = folder {
                        flow.setup.folder = folder;
                    }
                });
            }
        });
    }

    pub(super) fn quick_continue_setup(&self) {
        let state = &self.ready.environment;
        let Some(flow) = state.flow.get_untracked() else {
            return;
        };
        match flow.step {
            Step::Source => state.edit(|flow| flow.step = Step::Kits),
            Step::Kits => {
                state.edit(|flow| flow.step = Step::Review);
                if flow.mode == EnvMode::Own {
                    self.quick_plan_own_setup();
                } else {
                    self.quick_plan_existing_setup();
                }
            }
            Step::Review => {}
        }
    }

    pub(super) fn quick_back_setup(&self) {
        let q = &self.ready;
        let state = &q.environment;
        let Some(flow) = state.flow.get_untracked() else {
            return;
        };
        let step = match flow.step {
            Step::Review => Step::Kits,
            Step::Kits if !flow.adding => Step::Source,
            _ => return,
        };
        state.bump();
        state.edit(|flow| {
            flow.step = step;
            flow.plan = None;
            flow.details = false;
            flow.copy_details = false;
            flow.tools_message = None;
            flow.requesting_tools = false;
        });
        q.clear_review();
        q.python_form.set(None);
    }

    fn quick_plan_own_setup(&self) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let state = &self.ready.environment;
        let Some(flow) = state.flow.get_untracked() else {
            return;
        };
        let pending = daemon.call::<OwnSetupPlan>(Call::PlanOwnSetup { setup: flow.setup });
        let id = state.bump();
        state.edit(|flow| {
            flow.plan = Some(SetupReview::Own(Review::Planning));
            flow.tools_message = None;
        });
        let state = state.clone();
        lasting(async move {
            let result = pending.await;
            if state.generation.get() == id {
                state.edit(|flow| flow.plan = Some(SetupReview::Own(result.into())));
            }
        });
    }

    fn quick_plan_existing_setup(&self) {
        let q = &self.ready;
        let (Some(found), Some(flow)) = (q.found_now(), q.environment.flow.get_untracked()) else {
            return;
        };
        let (changes, libraries) = existing_changes(&found, &flow.setup.kits);
        let quarto = flow.setup.kits.iter().any(|id| id == "plots");
        q.environment.edit(|flow| {
            flow.plan = Some(SetupReview::Existing(ExistingReview {
                plans: changes.iter().map(|_| Review::Planning).collect(),
                libraries,
                quarto,
            }))
        });
        q.environment.bump();
        for (ix, change) in changes.into_iter().enumerate() {
            self.quick_request_setup_package(ix, change);
        }
    }

    fn quick_request_setup_package(&self, ix: usize, change: PackageChange) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let state = self.ready.environment.clone();
        let id = state.generation.get();
        let pending = daemon.call::<PackagePlan>(Call::PlanPackages { change });
        lasting(async move {
            let result = pending.await;
            if state.generation.get() == id {
                state.edit(|flow| {
                    if let Some(SetupReview::Existing(review)) = flow.plan.as_mut()
                        && let Some(plan) = review.plans.get_mut(ix)
                    {
                        *plan = result.into();
                    }
                });
            }
        });
    }

    /// After a check, an open review of what's on this computer is planned
    /// again.
    pub(super) fn quick_resume_setup(&self) {
        if self.ready.environment.flow.with_untracked(|flow| {
            flow.as_ref()
                .is_some_and(|flow| flow.step == Step::Review && flow.mode == EnvMode::Existing)
        }) {
            self.quick_plan_existing_setup();
        }
    }

    fn quick_pick_setup_package(&self, ix: usize, choice: Choice) {
        let state = &self.ready.environment;
        let change = state.flow.with_untracked(|flow| {
            let Some(SetupReview::Existing(review)) = flow.as_ref()?.plan.as_ref() else {
                return None;
            };
            let Some(Review::Ready(plan)) = review.plans.get(ix) else {
                return None;
            };
            let mut change = plan.change.clone();
            choice.apply(&mut change);
            (change != plan.change).then_some(change)
        });
        if let Some(change) = change {
            state.edit(|flow| {
                if let Some(SetupReview::Existing(review)) = flow.plan.as_mut() {
                    review.plans[ix] = Review::Planning;
                }
            });
            self.quick_request_setup_package(ix, change);
        }
    }

    fn quick_setup_developer_tools(&self) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let state = self.ready.environment.clone();
        if state
            .flow
            .with_untracked(|f| f.as_ref().is_none_or(|f| f.requesting_tools))
        {
            return;
        }
        state.edit(|flow| {
            flow.requesting_tools = true;
            flow.tools_message = None;
        });
        let id = state.generation.get();
        let request = daemon.call::<serde_json::Value>(Call::InstallDeveloperTools);
        lasting(async move {
            let result = request.await;
            if state.generation.get() == id {
                state.edit(|flow| {
                    flow.requesting_tools = false;
                    flow.tools_message = Some(match result {
                        Ok(_) => (
                            "Finish in Apple's installer, then choose Check Again.".into(),
                            false,
                        ),
                        Err(error) => (error.to_string(), true),
                    });
                });
            }
        });
    }

    pub(super) fn quick_run_setup(&self) {
        let q = &self.ready;
        if q.busy_now()
            || q.checking.get_untracked()
            || q.setting_prefs.get_untracked()
            || q.environment.switching.get_untracked()
        {
            return;
        }
        let Some(flow) = q.environment.flow.get_untracked() else {
            return;
        };
        match &flow.plan {
            Some(SetupReview::Own(Review::Ready(plan))) if plan.refused.is_none() => {
                let setup = plan.setup.clone();
                let title = if flow.adding {
                    "Adding kits"
                } else if !setup.copy_from.is_empty() {
                    "Setting up and copying packages"
                } else {
                    "Setting up Sandhill's own R and Python"
                };
                q.environment.flow.set(None);
                self.quick_start_install(
                    Call::RunOwnSetup { setup },
                    Section::Environment,
                    title.into(),
                    None,
                );
            }
            Some(SetupReview::Existing(review))
                if !review
                    .plans
                    .iter()
                    .any(|plan| matches!(plan, Review::Planning | Review::Error(_))) =>
            {
                let jobs = review
                    .plans
                    .iter()
                    .filter_map(|plan| match plan {
                        Review::Ready(plan) if review::runnable(plan) => Some(plan.change.clone()),
                        _ => None,
                    })
                    .collect();
                self.quick_change_mode(EnvMode::Existing, Some(jobs));
            }
            _ => {}
        }
    }

    fn quick_change_mode(&self, mode: EnvMode, jobs: Option<VecDeque<PackageChange>>) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let q = &self.ready;
        if q.busy_now()
            || q.checking.get_untracked()
            || q.setting_prefs.get_untracked()
            || q.environment.switching.get_untracked()
        {
            return;
        }
        if q.found_now().is_none() {
            return;
        }
        if mode == EnvMode::Own {
            self.quick_begin_setup(Some(EnvMode::Own), None, None);
            return;
        }
        q.clear_review();
        batch(|| {
            q.python_form.set(None);
            q.environment.switching.set(true);
            q.environment.switch_error.set(None);
        });
        let set = daemon.call::<InstallPrefs>(Call::SetEnvMode { mode: Some(mode) });
        let w = self.clone();
        lasting(async move {
            let result = set.await;
            let q = &w.ready;
            q.environment.switching.set(false);
            match result {
                Ok(prefs) => {
                    if let Some(jobs) = jobs {
                        q.environment.flow.set(None);
                        *q.waiting.borrow_mut() = jobs;
                        q.readiness.update(|r| {
                            if let Some(Ok(found)) = r {
                                found.prefs = prefs;
                            }
                        });
                        if w.quick_advance_jobs(Section::Environment, true) {
                            return;
                        }
                    }
                    q.readiness.set(None);
                    w.quick_check();
                    w.quick_invalidate_cards();
                }
                Err(error) => q.environment.switch_error.set(Some(error.to_string())),
            }
        });
    }
}

// ---- Drawing ---------------------------------------------------------------

/// Where R and Python come from, one line under the title with Change…;
/// before a choice, Set Up….
pub(super) fn mode_card(w: &Welcome, found: &QuickReadiness, busy: bool) -> View {
    let state = &w.ready.environment;
    let Some(mode) = found.prefs.mode else {
        let start = w.clone();
        return boxed(vec![
            row_d(
                "Set up R and Python",
                "Choose where they come from and which kits to install.",
            )
            .child(
                btn("Set Up…", Kind::Plain, !busy)
                    .test_id("ready-start-setup")
                    .on_press(move || start.quick_begin_setup(None, None, None)),
            )
            .into_element(),
        ]);
    };
    let using = match mode {
        EnvMode::Existing => format!("Using R and Python on {}", w.quick_place()),
        EnvMode::Own => "Using Sandhill's own R and Python".into(),
    };
    let shown = state.show_choices.get();
    let toggle = state.clone();
    view()
        .gap(px(look::GAP_6))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(look::GAP_6))
                .child(detail(format!("{using} ·")))
                .child(
                    ghost(if shown { "Close" } else { "Change…" })
                        .test_id("ready-change-mode")
                        .on_press(move || toggle.toggle_choices()),
                ),
        )
        .child(shown.then(|| mode_choices(w, found, busy, "ready-mode")))
}

/// Sandhill's R and Python come from: the two choices, the lock while its
/// own are chosen, and why a choice couldn't be saved.
pub(super) fn mode_choices(w: &Welcome, found: &QuickReadiness, busy: bool, id: &str) -> View {
    let state = &w.ready.environment;
    let mut choices = view()
        .flex_row()
        .flex_wrap()
        .gap(px(look::GAP_6))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y));
    for mode in [EnvMode::Existing, EnvMode::Own] {
        let selected = found.prefs.mode == Some(mode);
        let w = w.clone();
        choices = choices.child(
            btn(
                mode_label(mode),
                if selected { Kind::Primary } else { Kind::Plain },
                !busy && !selected,
            )
            .test_id(&format!("{id}-{}", usize::from(mode == EnvMode::Own)))
            .on_press(move || w.quick_change_mode(mode, None)),
        );
    }
    let mut rows = vec![
        row("Sandhill's R and Python come from", None).into_element(),
        choices.into_element(),
    ];
    if found.prefs.mode == Some(EnvMode::Own)
        && let Some(lock) = found.own.as_ref().and_then(|own| own.lock.as_ref())
    {
        rows.extend(lock_rows(w, lock));
    }
    if let Some(error) = state.switch_error.get() {
        rows.push(row_d("Couldn't save this choice", error).into_element());
    }
    boxed(rows).test_id(id)
}

/// The setup's steps, when one is open: it takes the page's place.
pub(super) fn setup_page(w: &Welcome) -> Option<View> {
    let q = &w.ready;
    let state = &q.environment;
    let flow = state.flow.get()?;
    let p = wp();
    let found = q.found();
    let card_list = q.cards.list.get();
    let cards_loading = q.cards.loading.get();
    let cards = card_list
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let sources: Vec<_> = cards
        .iter()
        .filter(|card| {
            card.kind != "own"
                && match card.language.as_str() {
                    "r" => flow.setup.r,
                    "python" => flow.setup.python,
                    _ => false,
                }
        })
        .cloned()
        .collect();
    let switching = state.switching.get();
    let busy = q.busy() || q.checking.get() || switching || flow.choosing || flow.requesting_tools;
    let (step, title) = match flow.step {
        Step::Source => (1, "Where should Sandhill's R and Python come from?"),
        Step::Kits => (2, "What will you work on?"),
        Step::Review => (3, "Review"),
    };
    let step_label = if flow.adding {
        format!("Add Kits · Step {} of 2", step - 1)
    } else {
        format!("Set up R and Python · Step {step} of 3")
    };
    let mut panel = view()
        .w_full()
        .gap(px(look::GAP_12))
        .child(detail(step_label))
        .child(
            text(title)
                .text_size(move || px(look::page_title()))
                .line_height(look::page_title_line())
                .font_weight(FontWeight::BOLD),
        );
    let mut can_continue = !busy;
    match flow.step {
        Step::Source => {
            can_continue &= flow.mode == EnvMode::Existing
                || ((flow.setup.r || flow.setup.python) && !flow.setup.folder.is_empty());
            let suggestion = found.as_ref().map(suggested);
            let mut rows = Vec::new();
            for mode in [EnvMode::Existing, EnvMode::Own] {
                let about = if mode == EnvMode::Own {
                    "Sandhill sets up its own R and Python, separate from the rest of this computer."
                } else {
                    "Sandhill uses the R, Python and tools already here, and asks before adding anything."
                };
                let about = if suggestion == Some(mode) {
                    format!("Suggested. {about}")
                } else {
                    about.into()
                };
                let pick = state.clone();
                let chosen = flow.mode == mode;
                rows.push(
                    row_d(mode_label(mode), about)
                        .child(
                            btn(
                                if chosen { "Selected" } else { "Choose" },
                                if chosen { Kind::Primary } else { Kind::Plain },
                                !busy && !chosen,
                            )
                            .test_id(&format!(
                                "setup-source-{}",
                                usize::from(mode == EnvMode::Own)
                            ))
                            .on_press(move || pick.pick_mode(mode)),
                        )
                        .into_element(),
                );
            }
            if flow.mode == EnvMode::Own {
                let choose = w.clone();
                rows.push(
                    row_d("Folder", flow.setup.folder.clone())
                        .child(
                            btn("Choose Folder…", Kind::Plain, !busy)
                                .test_id("setup-folder")
                                .on_press(move || choose.quick_choose_setup_folder()),
                        )
                        .into_element(),
                );
                rows.push(setup_languages(state, &flow, busy).into_element());
            }
            panel = panel
                .child(found.as_ref().map(|found| detail(detected(found))))
                .child(detail(
                    "You can also set up later from R and Python in Welcome.",
                ))
                .child(boxed(rows));
        }
        Step::Kits => {
            let mut rows = vec![row_d("Core is always included", CORE_KIT.about).into_element()];
            for kit in KITS.iter() {
                let (r, python) = if flow.mode == EnvMode::Own {
                    (flow.setup.r, flow.setup.python)
                } else {
                    (true, true)
                };
                let packages = kit_packages(kit, flow.mode, r, python);
                if packages.is_empty() {
                    continue;
                }
                let checked = flow.setup.kits.iter().any(|id| id == kit.id);
                let (pick, id) = (state.clone(), kit.id);
                let tick = widgets::enabled(
                    widgets::checkbox(checked, kit.label, move |on| {
                        pick.edit(|flow| {
                            flow.setup.kits.retain(|k| k != id);
                            if on {
                                flow.setup.kits.push(id.into());
                            }
                        })
                    })
                    .test_id(&format!("setup-kit-{id}")),
                    !busy,
                );
                rows.push(kit_choice(tick, kit.about, packages, kit_line(kit)).into_element());
            }
            panel = panel.child(boxed(rows));
            if flow.mode == EnvMode::Own && !flow.adding {
                if !sources.is_empty() || flow.copy {
                    can_continue &= !flow.copy
                        || (!cards_loading
                            && !flow.setup.copy_from.is_empty()
                            && flow
                                .setup
                                .copy_from
                                .iter()
                                .all(|id| sources.iter().any(|card| &card.id == id)));
                    panel = panel.child(copy_options(state, &flow, &sources, busy));
                } else if let Some(Err(error)) = &card_list {
                    let retry = w.clone();
                    panel = panel.child(boxed(vec![
                        row_d("Couldn't list environments to copy from", error.clone())
                            .child(
                                btn("Check Again", Kind::Plain, !cards_loading)
                                    .test_id("setup-copy-retry")
                                    .on_press(move || retry.quick_list_cards()),
                            )
                            .into_element(),
                    ]));
                } else if cards_loading {
                    can_continue &= found.as_ref().is_none_or(|found| {
                        found.r.is_none()
                            && found.python.found.is_none()
                            && found.python.bare.is_empty()
                    });
                    panel = panel.child(detail("Checking for environments you can copy from…"));
                }
            }
        }
        Step::Review => match &flow.plan {
            Some(SetupReview::Own(plan)) => {
                can_continue &= matches!(plan, Review::Ready(plan) if plan.refused.is_none());
                let (tools_w, again_w) = (w.clone(), w.clone());
                let mut developer_tools = view().gap(px(look::GAP_4));
                if let Some((message, error)) = &flow.tools_message {
                    let mut line = detail(message.clone());
                    if *error {
                        line = line.text_color(p.err);
                    }
                    developer_tools = developer_tools.child(line);
                }
                developer_tools = developer_tools.child(
                    view()
                        .flex_row()
                        .gap(px(look::GAP_6))
                        .child(
                            btn("Install Developer Tools", Kind::Plain, !busy)
                                .test_id("setup-developer-tools")
                                .on_press(move || tools_w.quick_setup_developer_tools()),
                        )
                        .child(
                            btn("Check Again", Kind::Plain, !busy)
                                .test_id("setup-check-developer-tools")
                                .on_press(move || again_w.quick_plan_own_setup()),
                        ),
                );
                let (details, copy_details) = (state.clone(), state.clone());
                let space = w.clone();
                let content = view()
                    .child(reviews::own_setup(
                        plan,
                        flow.details,
                        Rc::new(move || details.edit(|flow| flow.details = !flow.details)),
                        developer_tools,
                        Rc::new(move || {
                            space.quick_install_fix(sandhill_proto::FailureFix::FreeUpSpace)
                        }),
                    ))
                    .child(reviews::own_copy(
                        plan,
                        flow.copy_details,
                        Rc::new(move || {
                            copy_details.edit(|flow| flow.copy_details = !flow.copy_details)
                        }),
                    ));
                panel = panel.child(boxed(vec![content.into_element()]));
            }
            Some(SetupReview::Existing(review)) => {
                can_continue &= found.is_some()
                    && !review
                        .plans
                        .iter()
                        .any(|plan| matches!(plan, Review::Planning | Review::Error(_)));
                panel = panel.child(
                    found
                        .as_ref()
                        .map(|found| existing_setup_review(w, review, found, busy)),
                );
            }
            None => can_continue = false,
        },
    }
    let mut foot = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_8));
    let later = w.clone();
    let adding = flow.adding;
    foot = foot
        .child(
            btn(
                if adding { "Cancel" } else { "Set up later" },
                Kind::Plain,
                !switching,
            )
            .test_id("setup-later")
            .on_press(move || later.quick_leave_setup(!adding)),
        )
        .child(view().flex_1());
    if step > 1 && !(adding && step == 2) {
        let back = w.clone();
        foot = foot.child(
            btn("Back", Kind::Plain, !switching)
                .test_id("setup-back")
                .on_press(move || back.quick_back_setup()),
        );
    }
    let go = w.clone();
    let at_review = flow.step == Step::Review;
    foot = foot.child(
        btn(
            if step < 3 {
                "Continue"
            } else if adding {
                "Add Kits"
            } else if flow.mode == EnvMode::Own && flow.copy {
                "Set Up and Copy"
            } else {
                "Set Up"
            },
            Kind::Primary,
            can_continue,
        )
        .test_id("setup-continue")
        .on_press(move || {
            if at_review {
                go.quick_run_setup();
            } else {
                go.quick_continue_setup();
            }
        }),
    );
    Some(
        panel
            .child(
                state
                    .switch_error
                    .get()
                    .map(|error| detail(error).text_color(p.err)),
            )
            .child(foot),
    )
}

fn setup_languages(state: &State, flow: &Flow, busy: bool) -> View {
    let (r, python) = (state.clone(), state.clone());
    row_d(
        "Set up",
        "Only the selected languages and their packages are installed.",
    )
    .child(widgets::enabled(
        widgets::checkbox(flow.setup.r, "R", move |on| {
            r.edit(|flow| {
                flow.setup.r = on;
                if !on {
                    flow.setup.copy_from.retain(|id| !id.starts_with("r:"));
                }
            })
        })
        .test_id("setup-r"),
        !busy,
    ))
    .child(widgets::enabled(
        widgets::checkbox(flow.setup.python, "Python", move |on| {
            python.edit(|flow| {
                flow.setup.python = on;
                if !on {
                    flow.setup.copy_from.retain(|id| !id.starts_with("python:"));
                }
            })
        })
        .test_id("setup-python"),
        !busy,
    ))
}

fn copy_options(
    state: &State,
    flow: &Flow,
    sources: &[sandhill_proto::EnvCard],
    busy: bool,
) -> View {
    let mut choices = view()
        .flex_row()
        .flex_wrap()
        .gap(px(look::GAP_6))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y));
    for (copy, name) in [
        (false, "Only what Sandhill needs"),
        (true, "Also the packages in my current R / Python"),
    ] {
        let pick = state.clone();
        choices = choices.child(
            btn(
                name,
                if flow.copy == copy {
                    Kind::Primary
                } else {
                    Kind::Plain
                },
                !busy && flow.copy != copy,
            )
            .test_id(&format!("setup-copy-choice-{}", usize::from(copy)))
            .on_press(move || {
                pick.edit(|flow| {
                    flow.copy = copy;
                    flow.setup.copy_from.clear();
                })
            }),
        );
    }
    let mut rows = vec![
        row_d(
            "What should Sandhill's own R and Python start with?",
            "Sandhill only reads the environments you choose. It doesn't change them.",
        )
        .into_element(),
        choices.into_element(),
    ];
    if flow.copy {
        rows.push(
            row(
                if sources.is_empty() {
                    "No environments available to copy from"
                } else {
                    "Choose up to one R and one Python environment"
                },
                None,
            )
            .into_element(),
        );
        for (ix, card) in sources.iter().enumerate() {
            let (pick, id, language) = (state.clone(), card.id.clone(), card.language.clone());
            let checked = flow.setup.copy_from.contains(&card.id);
            rows.push(
                view()
                    .min_w(px(0.0))
                    .gap(px(look::GAP_4))
                    .px(px(look::PANE_PAD_X))
                    .py(px(look::PANE_PAD_Y))
                    .child(
                        view().flex_row().child(widgets::enabled(
                            widgets::checkbox(checked, &card.name, move |on| {
                                pick.edit(|flow| {
                                    let prefix = if language == "r" { "r:" } else { "python:" };
                                    flow.setup.copy_from.retain(|id| !id.starts_with(prefix));
                                    if on {
                                        flow.setup.copy_from.push(id.clone());
                                    }
                                })
                            })
                            .test_id(&format!("setup-copy-source-{ix}")),
                            !busy,
                        )),
                    )
                    .child(detail(card.program.clone()))
                    .into_element(),
            );
        }
    }
    boxed(rows)
}

/// Sandhill's own folder, with the copy's report and any job there.
pub(super) fn copy_report(
    w: &Welcome,
    folder: &str,
    report: &CopyReport,
    busy: bool,
    progress: Option<AnyElement>,
) -> View {
    let mut rows = vec![row_d("Sandhill's own folder", folder.to_owned()).into_element()];
    rows.extend(progress);
    rows.push(
        row_d(
            "Package Copy Report",
            format!("Copy finished on {}.", report.date),
        )
        .into_element(),
    );
    let fix = w.clone();
    rows.push(
        reviews::copy_report(
            report,
            busy,
            Rc::new(move |change| {
                fix.quick_request_packages(
                    PackageRow::Retry(Section::Environment),
                    Vec::new(),
                    vec![change],
                    None,
                )
            }),
        )
        .into_element(),
    );
    boxed(rows)
}

fn existing_setup_review(
    w: &Welcome,
    review: &ExistingReview,
    found: &QuickReadiness,
    busy: bool,
) -> View {
    let missing_r = found.r.is_none();
    let missing_python = found.python.found.is_none() && found.python.bare.is_empty();
    let managed_python = review.plans.iter().any(|plan| {
        matches!(plan, Review::Ready(plan)
            if plan.change.target.language() == "python" && plan.refused.is_some() && plan.tools.is_empty())
    });
    let mut rows = vec![
        row_d(
            EXISTING,
            "These are the changes Sandhill will make for the kits you chose.",
        )
        .into_element(),
    ];
    if !review.plans.is_empty() {
        let (space, pick) = (w.clone(), w.clone());
        let actions = Actions {
            cancel: Rc::new(|| {}),
            run: Rc::new(|| {}),
            space: Rc::new(move || {
                space.quick_install_fix(sandhill_proto::FailureFix::FreeUpSpace)
            }),
            pick: Rc::new(move |ix, choice| pick.quick_pick_setup_package(ix, choice)),
        };
        rows.push(
            reviews::setup_packages(&review.plans, &review.libraries, &actions).into_element(),
        );
    }
    if review
        .plans
        .iter()
        .any(|plan| matches!(plan, Review::Ready(plan) if plan.refused.is_some()))
    {
        rows.push(row("Plans that can't run will be skipped", None).into_element());
    }
    if review.quarto {
        rows.push(
            row_d(
                "Get Quarto from quarto.org",
                "Quarto is part of Plots and reports. Sandhill won't install it in this mode.",
            )
            .child(
                btn("Open quarto.org", Kind::Plain, true)
                    .test_id("setup-quarto")
                    .on_press(|| drop(open_url("https://quarto.org/"))),
            )
            .into_element(),
        );
    }
    if missing_r {
        rows.push(
            row_d(
                "No R was found",
                "Set up R here, then review the R packages, or continue without them.",
            )
            .into_element(),
        );
        rows.extend(r_offers(w, found, busy));
    }
    if missing_python || managed_python {
        rows.push(
            row_d(
                "Choose a Python environment",
                "Set up a Python environment here, then review its packages, or continue without them.",
            )
            .into_element(),
        );
        rows.extend(python_rows(w, found, busy));
    }
    rows.extend(install_in(w, Section::Cards));
    boxed(rows)
}

/// The lock while Sandhill's own R and Python are chosen: what it keeps
/// safe, its folders on request, and the daemon's note (what the lock means
/// for agents with their own sandbox, or why it isn't in place).
fn lock_rows(w: &Welcome, lock: &LockStatus) -> Vec<AnyElement> {
    if !lock.active {
        return vec![
            row(
                "Your other R and Python aren't locked",
                (!lock.note.is_empty()).then(|| detail(lock.note.clone()).into_element()),
            )
            .into_element(),
        ];
    }
    let shown = w.ready.show_locked.get();
    let about = view()
        .gap(px(look::GAP_2))
        .child(detail(
            "What Sandhill starts can read them but not change them. Your own files and projects can still be changed.",
        ))
        .child((!lock.note.is_empty()).then(|| detail(lock.note.clone())));
    let mut head = row(
        "Your other R, Python, conda and Homebrew are locked while Sandhill's own is chosen",
        Some(about.into_element()),
    );
    if !lock.locked.is_empty() {
        let toggle = w.ready.show_locked;
        head = head.child(
            btn(
                if shown {
                    "Hide Folders"
                } else {
                    "Show Folders"
                },
                Kind::Plain,
                true,
            )
            .test_id("own-lock-folders")
            .on_press(move || toggle.set(!toggle.get_untracked())),
        );
    }
    let mut rows = vec![head.into_element()];
    if shown {
        let mut list = view()
            .px(px(look::PANE_PAD_X))
            .pb(px(look::PANE_PAD_Y))
            .gap(px(look::GAP_2));
        for folder in &lock.locked {
            list = list.child(detail(folder.clone()).font_family(look::mono_family));
        }
        rows.push(list.into_element());
    }
    rows
}

/// The Start page's "Set up R and Python" row shows (question 431,
/// Juanjose, 2026-11-30): This Mac's R and Python were read, no choice of
/// where they come from is made, and Set up later wasn't chosen. Tracked.
pub(crate) fn first_setup_waits(w: &Welcome) -> bool {
    let q = &w.ready;
    // Set up later (or Cancel) ends the set-up's flow: read again then.
    q.environment.flow.with(|_| ());
    if q.host.get() != sandhill_link::LOCAL || prefs::read()[DEFERRED].as_bool().unwrap_or(false) {
        return false;
    }
    q.readiness
        .with(|r| matches!(r, Some(Ok(found)) if found.prefs.mode.is_none()))
}

/// The row's Set Up…: R and Python's set-up from its first step, as the
/// first run offers it.
pub(crate) fn begin_first_setup(w: &Welcome) {
    w.quick_begin_setup(None, None, None);
}

#[cfg(test)]
mod tests {
    use super::{detected, existing_changes, suggested};
    use sandhill_proto::{EnvMode, InstallTarget, QuickReadiness};
    use serde_json::json;

    fn found() -> QuickReadiness {
        serde_json::from_value(json!({
            "packages": [],
            "r": {
                "path": "/example/R/bin/R",
                "version": "4.6.2",
                "new_enough": true,
                "source": "homebrew",
                "libraries": [
                    {"path": "/example/system-library", "packages": 20, "writable": false},
                    {"path": "/example/library", "packages": 5, "writable": true}
                ]
            },
            "python": {
                "found": {
                    "program": "/example/py/bin/python",
                    "prefix": "/example/py",
                    "version": "3.12",
                    "description": "conda, omicverse"
                }
            }
        }))
        .unwrap()
    }

    #[test]
    fn suggest_the_own_folder_when_either_language_is_missing() {
        let mut ready = found();
        assert_eq!(suggested(&ready), EnvMode::Existing);
        assert_eq!(
            detected(&ready),
            "We found R 4.6.2 (Homebrew) and Python 3.12 (conda, omicverse) on this computer."
        );
        ready.python.found = None;
        assert_eq!(suggested(&ready), EnvMode::Own);
        ready.r = None;
        assert_eq!(detected(&ready), "No R or Python was found.");
    }

    #[test]
    fn existing_plans_keep_core_and_only_target_discovered_installations() {
        let (changes, libraries) = existing_changes(&found(), &["plots".into(), "pathways".into()]);
        assert_eq!(libraries, ["/example/library"]);
        let [r, python, gsva] = changes.as_slice() else {
            panic!("Expected three plans")
        };
        assert_eq!(
            r.target,
            InstallTarget::R {
                r: "/example/R/bin/R".into(),
                library: "/example/library".into(),
            }
        );
        assert!(r.packages.iter().any(|name| name == "IRkernel"));
        assert!(r.packages.iter().any(|name| name == "ComplexHeatmap"));
        assert!(
            !r.packages
                .iter()
                .any(|name| name.eq_ignore_ascii_case("quarto"))
        );
        assert!(!r.packages.iter().any(|name| name == "GSVA"));
        assert_eq!(
            python.target,
            InstallTarget::Python {
                prefix: "/example/py".into(),
                python: "/example/py/bin/python".into(),
            }
        );
        assert!(python.packages.iter().any(|name| name == "ipykernel"));
        assert!(python.packages.iter().any(|name| name == "decoupler"));
        assert_eq!(gsva.packages, ["GSVA"]);
        assert_eq!(gsva.target, r.target);
    }
}
