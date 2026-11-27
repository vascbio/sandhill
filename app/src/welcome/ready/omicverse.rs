//! sandhill-omicverse, the pinned environment for guided single-cell
//! analyses in Python (`docs/design/single-cell-python-plan.md`, sections 7
//! and 9; drawn in `docs/design/ui/single-cell-python/screens-page.html`):
//! what each device has for them, found as the Guide finds its Python
//! (`quick::single_cell::python`), and the words for it.
//!
//! Start an Analysis's "Work in R or Python?" and the GEO study card's Work
//! in row read [`python_line`]. R and Python offers the environment with
//! Make… ([`offer`]), reviews making and repairing it before anything runs
//! ([`review`]), and says on its card and on a person's own OmicVerse card
//! what a guided analysis finds there (`cards.rs` draws them with
//! [`Guided`] and the lines here).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, EnvCard, GuidedOmicverseCompatibility, GuidedPythonKernel, GuidedPythonMeasurements,
    GuidedPythonPin, GuidedPythonPinProblem, GuidedPythonPinState, GuidedPythonReadiness,
    GuidedScCodaState, KernelspecInfo, NewRuntime, OmicversePrivacy, PlannedPackage,
    QuickReadiness, QuickTool, RuntimePlan,
};

use super::super::Welcome;
use super::super::install_confirm::{self as review, Actions};
use super::super::widgets::{self, Kind, wp};
use super::{
    QuickReview, RuntimeRow, boxed, btn, card_body, detail, label, lasting, row, runtime_review,
};
use crate::daemon::Daemon;
use crate::icons::icon;
use crate::look;
use crate::quick::single_cell::python::{self as py, Block};

/// The pinned environment's name.
pub(crate) const PIN: &str = "sandhill-omicverse";
/// The OmicVerse release the background program tests the guided analysis
/// with, for a computer it has no pin list for.
const TESTED: &str = "2.4.3";
/// Under the Single-cell in Python kit (drawn as "Kits").
pub(crate) const KITS_LINE: &str = "The guided single-cell analysis in Python uses its own environment, sandhill-omicverse, made when you start one.";
/// On the pin's card, after "Ready for".
pub(super) const PINNED_LINE: &str = "Pinned by Sandhill: these versions move only after Sandhill's tests pass with the new ones, and you see what changed.";
/// On a person's own OmicVerse card.
pub(super) const OWN_LINE: &str =
    "Sandhill never changes this environment; the guided analysis asks before it would.";
/// The pin exists but differs from its list.
const REPAIR_FIRST: &str = "sandhill-omicverse differs from the versions Sandhill tested: Check and Repair it on R and Python before the first step.";
/// No pin list for this computer.
const NO_PIN: &str = "Needs a Python with OmicVerse 2.4 or newer; sandhill-omicverse can't be made on this computer.";
/// The "Ready for" row of the guided analysis, as the open card keeps it.
pub(super) const GUIDED_ID: &str = "singlecell-guided";
/// The packages the pin's card and review name first, the rest under Show
/// All.
const FIRST: &[&str] = &["omicverse", "pyscdblfinder", "pydeseq2", "python"];
/// The scCODA add-on's review names these first.
const SCCODA_FIRST: &[&str] = &["pertpy", "jax", "jaxlib", "numpyro"];

// ---- State -------------------------------------------------------------------

/// What Welcome knows of each device's Pythons for a guided analysis. Cheap
/// to copy.
#[derive(Clone)]
pub(super) struct State {
    found: Signal<HashMap<String, Found>>,
    /// A Python card's own OmicVerse, by device and kernel.
    kernels: Signal<HashMap<(String, String), GuidedPythonReadiness>>,
    asking: Rc<RefCell<HashSet<(String, String)>>>,
    generations: Rc<RefCell<HashMap<String, u64>>>,
    /// The pinned list's Show All, on the pin's card and in the review.
    pub(super) card_all: Signal<bool>,
    pub(super) review_all: Signal<bool>,
    /// The offer's box, shown when Use sandhill-omicverse… asks.
    offer_ref: ElementRef,
}

/// One device's answer, kept while it is read again.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Found {
    pub checking: bool,
    pub answer: Option<Result<Answer, String>>,
}

/// The pin, and the Python a guided analysis on the device would run in,
/// as the Guide chooses it ([`py::choose`]).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Answer {
    pub pin: GuidedPythonReadiness,
    pub chosen: Result<(String, GuidedPythonReadiness), Block>,
}

impl State {
    pub(super) fn new() -> Self {
        State {
            found: signal(HashMap::new()),
            kernels: signal(HashMap::new()),
            asking: Rc::default(),
            generations: Rc::default(),
            card_all: signal(false),
            review_all: signal(false),
            offer_ref: element_ref(),
        }
    }

    fn next(&self, host: &str) -> u64 {
        let mut generations = self.generations.borrow_mut();
        let n = generations.entry(host.to_owned()).or_default();
        *n += 1;
        *n
    }

    fn current(&self, host: &str) -> u64 {
        self.generations
            .borrow()
            .get(host)
            .copied()
            .unwrap_or_default()
    }

    /// The last answer for `host` (tracked), kept while it is read again.
    pub(crate) fn answer(&self, host: &str) -> Option<Answer> {
        self.found
            .with(|f| f.get(host)?.answer.as_ref()?.as_ref().ok().cloned())
    }

    /// What `kernel` of `host`'s has (tracked).
    pub(super) fn kernel(&self, host: &str, kernel: &str) -> Option<GuidedPythonKernel> {
        self.kernels.with(|k| {
            k.get(&(host.to_owned(), kernel.to_owned()))?
                .selected
                .clone()
        })
    }
}

// ---- Reading -----------------------------------------------------------------

/// The pin, then (without its kernel) the device's Pythons, as the Guide
/// asks about them.
async fn find(daemon: &Daemon) -> Result<Answer, String> {
    let pin = py::ask_pin(daemon, None).await?;
    let mut probed = Vec::new();
    let mut pythons = 0;
    if pin.pinned.kernel.is_none() {
        let kernels = daemon
            .call::<Vec<KernelspecInfo>>(Call::ListKernelspecs)
            .await
            .map_err(|err| format!("{err:#}"))?;
        let order = py::probe_order(&kernels);
        pythons = order.len();
        probed = py::probe_pythons(daemon, &order, None).await.0;
    }
    Ok(Answer {
        chosen: py::choose(Some(&pin), &probed, pythons),
        pin,
    })
}

/// The kernels of Python cards whose OmicVerse R and Python asks about:
/// those whose privacy entry says OmicVerse is there, or that can't be read
/// before they start (a wrapper); never the pin's, which the pin's answer
/// has.
pub(super) fn kernels_to_ask(
    cards: &[EnvCard],
    found: &QuickReadiness,
    pin: Option<&str>,
) -> Vec<String> {
    cards
        .iter()
        .filter(|card| card.language == "python")
        .filter_map(|card| card.kernel.clone())
        .filter(|kernel| Some(kernel.as_str()) != pin)
        .filter(|kernel| {
            found
                .python
                .omicverse_privacy
                .get(kernel)
                .is_some_and(|state| *state != OmicversePrivacy::NotInstalled)
        })
        .collect()
}

impl Welcome {
    /// Reads what `host` has for a guided analysis in Python: the pin, else
    /// the best of the person's own OmicVerse, as the Guide chooses. Once,
    /// unless `again`; the newest reading wins, and the last answer shows
    /// meanwhile.
    pub(crate) fn omicverse_check(&self, host: &str, again: bool) {
        let state = self.ready.omicverse.clone();
        let known = state.found.with_untracked(|f| {
            f.get(host)
                .is_some_and(|f| f.checking || f.answer.is_some())
        });
        if known && !again {
            return;
        }
        let Some(daemon) = self.daemon(host) else {
            return;
        };
        let generation = state.next(host);
        let host = host.to_owned();
        batch(|| {
            state
                .found
                .update(|f| f.entry(host.clone()).or_default().checking = true);
            state.kernels.update(|k| k.retain(|(h, _), _| *h != host));
        });
        state.asking.borrow_mut().retain(|(h, _)| *h != host);
        let w = self.clone();
        lasting(async move {
            let answer = find(&daemon).await;
            if state.current(&host) != generation {
                return;
            }
            state.found.update(|f| {
                let found = f.entry(host.clone()).or_default();
                found.checking = false;
                found.answer = Some(answer);
            });
            // The cards' own OmicVerse, asked about again now the pin's
            // kernel is known.
            if w.ready.host.get_untracked() == host {
                w.omicverse_ask_cards();
            }
        });
    }

    /// Asks about the OmicVerse of each Python card's kernel on the device
    /// R and Python shows ([`kernels_to_ask`]), each once per reading.
    pub(super) fn omicverse_ask_cards(&self) {
        let q = &self.ready;
        let host = q.host.get_untracked();
        let (Some(Ok(cards)), Some(Ok(found))) =
            (q.cards.list.get_untracked(), q.readiness.get_untracked())
        else {
            return;
        };
        let Some(daemon) = self.daemon(&host) else {
            return;
        };
        let state = q.omicverse.clone();
        let pin = untracked(|| state.answer(&host)).and_then(|a| a.pin.pinned.kernel);
        let generation = state.current(&host);
        for kernel in kernels_to_ask(&cards, &found, pin.as_deref()) {
            let key = (host.clone(), kernel.clone());
            if !state.asking.borrow_mut().insert(key.clone()) {
                continue;
            }
            let asked = daemon.call::<GuidedPythonReadiness>(Call::GuidedPythonReadiness {
                kernel: Some(kernel),
                project: None,
            });
            let state = state.clone();
            lasting(async move {
                // An older background program can't say: the card stays as
                // it was.
                if let Ok(answer) = asked.await
                    && state.current(&key.0) == generation
                {
                    state.kernels.update(|k| {
                        k.insert(key, answer);
                    });
                }
            });
        }
    }

    /// Make… (and Use sandhill-omicverse…): the review of making the pin,
    /// under the offer, which comes into view.
    pub(super) fn omicverse_make(&self) {
        self.quick_plan_runtime(RuntimeRow::Omicverse, NewRuntime::GuidedOmicverse);
        let anchor = self.ready.omicverse.offer_ref;
        lasting(async move {
            timer(std::time::Duration::from_millis(150)).await;
            anchor.reveal(RevealOptions::default());
        });
    }

    /// Add scCODA…: the review of adding the optional composition test to
    /// the sandhill-omicverse Sandhill made, under its row on the card.
    pub(super) fn omicverse_add_sccoda(&self) {
        self.quick_plan_runtime(
            RuntimeRow::OmicverseScCoda,
            NewRuntime::GuidedOmicverseScCoda,
        );
    }

    /// Repair…: the review of reinstalling the pin's list, on its card's
    /// Check and Repair when it has a card, else under its row.
    pub(super) fn omicverse_repair(&self) {
        self.quick_plan_runtime(
            RuntimeRow::OmicverseRepair,
            NewRuntime::GuidedOmicverseRepair,
        );
    }
}

// ---- Words -------------------------------------------------------------------

/// How a line reads: quiet, or in the warn colour when something must be
/// made or mended first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Muted,
    Warn,
}

/// The OmicVerse release on the pin's list, else the one the background
/// program tests with.
fn tested(pin: &GuidedPythonPin) -> &str {
    pin.packages
        .iter()
        .find(|p| p.name == "omicverse")
        .and_then(|p| p.version.as_deref())
        .unwrap_or(TESTED)
}

/// The space the pin takes: on disk when measured, else its download.
fn size(measurements: &GuidedPythonMeasurements) -> String {
    crate::units::file_size(
        measurements
            .installed_bytes
            .unwrap_or(measurements.download_bytes),
    )
}

/// "3.12" of "3.12.16": Python with two parts of its version, as kernels
/// are named.
fn two_parts(version: &str) -> String {
    version.split('.').take(2).collect::<Vec<_>>().join(".")
}

/// Python's line under its choice in "Work in R or Python?" and under a GEO
/// study's Work in row (drawn as `startLanguage` and `geoCard`): the Python
/// a guided analysis would run in, as the Guide chooses it, or what it
/// needs first.
pub(crate) fn python_line(answer: &Answer) -> (String, Tone) {
    let pin = &answer.pin.pinned;
    match &answer.chosen {
        Ok((kernel, _)) if pin.kernel.as_ref() == Some(kernel) => {
            if pin.state == GuidedPythonPinState::Ready {
                let version = answer
                    .pin
                    .selected
                    .as_ref()
                    .and_then(|s| s.omicverse_version.as_deref())
                    .unwrap_or(tested(pin));
                (
                    format!(
                        "Runs in sandhill-omicverse: OmicVerse {version}, at the versions Sandhill tested. Ready."
                    ),
                    Tone::Muted,
                )
            } else {
                (REPAIR_FIRST.into(), Tone::Warn)
            }
        }
        Ok((_, ready)) => match ready.selected.as_ref() {
            Some(selected) => own_line(selected, tested(pin)),
            None => needs(pin),
        },
        Err(Block::TooOld(version)) => (
            format!("{} {}", py::too_old(version.as_deref()), needs(pin).0),
            Tone::Warn,
        ),
        Err(_) => needs(pin),
    }
}

/// A person's own OmicVerse, chosen by the Guide.
fn own_line(selected: &GuidedPythonKernel, tested: &str) -> (String, Tone) {
    use GuidedOmicverseCompatibility::*;
    let env = selected
        .environment
        .as_deref()
        .unwrap_or(&selected.display_name);
    let mut line = match (
        selected.compatibility,
        selected.omicverse_version.as_deref(),
    ) {
        (Tested, Some(version)) => format!(
            "Runs in your environment {env} (OmicVerse {version}, the version Sandhill tested)."
        ),
        (Untested, Some(version)) => format!(
            "Runs in your environment {env} (OmicVerse {version}; tested with {tested}, so results carry a note)."
        ),
        _ => format!(
            "Runs in your environment {env}; its OmicVerse version is read when the first step starts, and results carry a note."
        ),
    };
    let missing = py::needed_missing(selected);
    if missing.is_empty() {
        return (line, Tone::Muted);
    }
    line.push(' ');
    line.push_str(&py::Block::Missing(missing).text());
    (line, Tone::Warn)
}

/// What Python needs when nothing on the device can run the steps.
fn needs(pin: &GuidedPythonPin) -> (String, Tone) {
    use GuidedPythonPinState::*;
    let line = match pin.state {
        NotMade => match &pin.measurements {
            Some(measured) => format!(
                "Needs its own environment, sandhill-omicverse: about {}, made once on R and Python before the first step.",
                size(measured)
            ),
            None => "Needs its own environment, sandhill-omicverse, made once on R and Python before the first step.".into(),
        },
        NeedsAttention | Ready => REPAIR_FIRST.into(),
        UnsupportedPlatform => NO_PIN.into(),
    };
    (line, Tone::Warn)
}

/// R is ready for a single-cell analysis on the readiness's device: R new
/// enough, its kernel, and the single-cell packages (Seurat, scop…).
pub(crate) fn r_single_cell_ready(found: &QuickReadiness) -> bool {
    let mut packages = found
        .packages
        .iter()
        .filter(|p| p.tool == QuickTool::SingleCell)
        .peekable();
    found.r.as_ref().is_some_and(|r| r.new_enough)
        && found.kernel.is_some()
        && packages.peek().is_some()
        && packages.all(|p| p.version.is_some())
}

/// The offer's line (drawn as "Make it").
fn offer_line(pin: &GuidedPythonPin) -> String {
    format!(
        "For single-cell analyses in Python: OmicVerse {} and what it needs, at the versions Sandhill tested. Your own Python stays as it is.",
        tested(pin)
    )
}

/// The pin's card or row, when it differs from its list: "Needs repair:
/// 2 packages differ from Sandhill's tested list".
pub(super) fn pin_status(pin: &GuidedPythonPin) -> (String, bool) {
    if pin.state == GuidedPythonPinState::Ready {
        return ("Ready for single-cell in Python".into(), false);
    }
    let status = match pin.problems.len() {
        0 => "Needs repair".into(),
        1 => "Needs repair: 1 package differs from Sandhill's tested list".into(),
        n => format!("Needs repair: {n} packages differ from Sandhill's tested list"),
    };
    (status, true)
}

/// What Check and Repair found on the pin.
fn check_line(pin: &GuidedPythonPin) -> String {
    match pin.problems.len() {
        0 if pin.state == GuidedPythonPinState::Ready => "Matches Sandhill's tested list.".into(),
        0 => "It differs from Sandhill's tested list.".into(),
        1 => "1 package differs from Sandhill's tested list.".into(),
        n => format!("{n} packages differ from Sandhill's tested list."),
    }
}

/// `card` is the pin's: its kernel, else its folder.
pub(super) fn is_pin_card(card: &EnvCard, pin: &GuidedPythonPin) -> bool {
    card.language == "python"
        && pin.state != GuidedPythonPinState::NotMade
        && ((card.kernel.is_some() && card.kernel == pin.kernel)
            || pin.folder.as_deref().is_some_and(|folder| {
                Path::new(folder.trim_end_matches('/'))
                    == Path::new(card.folder.trim_end_matches('/'))
            }))
}

/// A person's own OmicVerse on its card's line: ready with or without a
/// note, or refused (in the warn colour, `true`); none for a wrapper or
/// when a package every step reads is missing, which keep the card's own
/// line.
pub(super) fn own_status(selected: &GuidedPythonKernel) -> Option<(String, bool)> {
    use GuidedOmicverseCompatibility::*;
    match selected.compatibility {
        TooOld => Some((
            py::too_old(selected.omicverse_version.as_deref())
                .trim_end_matches('.')
                .to_owned(),
            true,
        )),
        _ if py::lacks_reading(selected) => None,
        Tested => Some((
            "Ready for notebooks and single-cell in Python".into(),
            false,
        )),
        Untested => Some((
            "Ready for notebooks and single-cell in Python, with a note".into(),
            false,
        )),
        Unchecked | Missing => None,
    }
}

/// A row's mark in "Ready for".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    Done,
    Warn,
    Nothing,
}

/// One package under a "Ready for" row: its name (and version) and what
/// it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Item {
    pub name: String,
    pub detail: String,
    pub warn: bool,
}

/// The guided analysis's "Ready for" row on a Python card: its title,
/// mark, packages, the rest of the pin's list (under Show All), and
/// whether it shows open at first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Guided {
    pub title: String,
    pub mark: Mark,
    pub items: Vec<Item>,
    pub rest: Vec<Item>,
    pub open: bool,
}

fn pinned_item(package: &PlannedPackage) -> Item {
    let name = if package.name == "python" {
        "Python"
    } else {
        &package.name
    };
    let mut detail = package.source.clone();
    if let Some((_, extra)) = package.spec.split_once('[')
        && let Some((extra, _)) = extra.split_once(']')
    {
        detail.push_str(&format!(", with its {extra} extra"));
    }
    Item {
        name: match &package.version {
            Some(version) => format!("{name} {version}"),
            None => name.to_owned(),
        },
        detail,
        warn: false,
    }
}

/// The pin's list: the packages named first ([`FIRST`]), then the rest.
fn pinned_lists(packages: &[PlannedPackage]) -> (Vec<Item>, Vec<Item>) {
    lists(packages, FIRST)
}

fn lists(packages: &[PlannedPackage], named: &[&str]) -> (Vec<Item>, Vec<Item>) {
    let first = named
        .iter()
        .filter_map(|name| packages.iter().find(|p| p.name == *name))
        .map(pinned_item)
        .collect();
    let rest = packages
        .iter()
        .filter(|p| !named.contains(&p.name.as_str()))
        .map(pinned_item)
        .collect();
    (first, rest)
}

/// The scCODA add-on on the pin's card (new wording): offered with Add
/// scCODA… while it isn't added to the sandhill-omicverse Sandhill made;
/// ready; or differing, for Check and Repair. The line, whether it reads
/// in the warn colour, and whether Add scCODA… shows.
pub(super) fn sccoda_line(pin: &GuidedPythonPin) -> Option<(&'static str, bool, bool)> {
    use GuidedScCodaState::*;
    match pin.sccoda {
        NotInstalled if pin.can_repair => Some((
            "Optional: tests whether cell type shares changed between conditions in the guided analysis. sandhill-omicverse's versions stay as they are.",
            false,
            true,
        )),
        Ready => Some((
            "Added: Compare conditions tests whether cell type shares changed.",
            false,
            false,
        )),
        NeedsAttention => Some((
            "It differs from Sandhill's tested list: Check and Repair restores it.",
            true,
            false,
        )),
        NotInstalled | Unavailable => None,
    }
}

/// A package that differs from the pin: what is there, and what the list
/// has (with conda's builds when only they differ).
fn problem_item(problem: &GuidedPythonPinProblem) -> Item {
    let with_build = |version: &str, build: Option<&str>| match build {
        Some(build) => format!("{version} ({build})"),
        None => version.to_owned(),
    };
    let detail = match &problem.installed {
        None => format!("Not installed · Sandhill's list has {}", problem.expected),
        Some(version) if *version == problem.expected => format!(
            "{} installed · Sandhill's list has {}",
            with_build(version, problem.installed_build.as_deref()),
            with_build(&problem.expected, problem.expected_build.as_deref())
        ),
        Some(version) => format!(
            "{version} installed · Sandhill's list has {}",
            problem.expected
        ),
    };
    Item {
        name: problem.package.clone(),
        detail,
        warn: true,
    }
}

/// The pin's "Ready for" row (drawn as "Made"): "Single-cell in Python,
/// guided (OmicVerse 2.4.3)" with its pinned versions, or what differs.
pub(super) fn pin_guided(answer: &GuidedPythonReadiness) -> Guided {
    let pin = &answer.pinned;
    let version = answer
        .selected
        .as_ref()
        .and_then(|s| s.omicverse_version.as_deref())
        .unwrap_or(tested(pin));
    let title = format!("Single-cell in Python, guided (OmicVerse {version})");
    let (first, rest) = pinned_lists(&pin.packages);
    if pin.state == GuidedPythonPinState::Ready {
        return Guided {
            title,
            mark: Mark::Done,
            items: first,
            rest,
            open: true,
        };
    }
    let mut all = first;
    all.extend(rest);
    Guided {
        title,
        mark: Mark::Warn,
        items: pin.problems.iter().map(problem_item).collect(),
        rest: all,
        open: true,
    }
}

/// A person's own OmicVerse's "Ready for" row (drawn as "Your own"): its
/// version and what it means, the doublet finder and PyDESeq2, and any
/// package every step reads that is missing.
pub(super) fn own_guided(selected: &GuidedPythonKernel, tested: &str) -> Option<Guided> {
    use GuidedOmicverseCompatibility::*;
    let version = selected.omicverse_version.as_deref();
    let omicverse = |detail: String, warn: bool| Item {
        name: match version {
            Some(version) => format!("omicverse {version}"),
            None => "omicverse".into(),
        },
        detail,
        warn,
    };
    let (first, mut mark) = match selected.compatibility {
        Missing => return None,
        Unchecked => {
            return Some(Guided {
                title: "Single-cell in Python, guided".into(),
                mark: Mark::Nothing,
                items: vec![omicverse(
                    "Not checked · its version is known once the guided analysis runs in it".into(),
                    false,
                )],
                rest: Vec::new(),
                open: false,
            });
        }
        Tested => (
            omicverse("yours · the version Sandhill tested".into(), false),
            Mark::Done,
        ),
        Untested => (
            omicverse(
                format!(
                    "yours · tested with {tested}: runs, and every result says which version ran"
                ),
                false,
            ),
            Mark::Done,
        ),
        TooOld => (
            omicverse(
                "yours · older than 2.4.0, whose defaults changed: refused".into(),
                true,
            ),
            Mark::Warn,
        ),
    };
    let mut items = vec![first];
    for name in &selected.missing_packages {
        if !["omicverse", "pyscdblfinder", "pydeseq2"].contains(&name.as_str()) {
            items.push(Item {
                name: name.clone(),
                detail: "Not installed".into(),
                warn: true,
            });
            mark = Mark::Warn;
        }
    }
    for (name, missing) in [
        (
            "pyscdblfinder",
            "Not installed · the Quality check needs it to find doublets",
        ),
        ("pydeseq2", "Not installed"),
    ] {
        items.push(match selected.package_versions.get(name) {
            Some(version) => Item {
                name: format!("{name} {version}"),
                detail: "yours".into(),
                warn: false,
            },
            None => Item {
                name: name.into(),
                detail: missing.into(),
                warn: name == "pyscdblfinder",
            },
        });
    }
    Some(Guided {
        title: "Single-cell in Python, guided".into(),
        mark,
        items,
        rest: Vec::new(),
        open: true,
    })
}

/// A Python card's part in the guided analysis: the pin's, or a person's
/// own OmicVerse.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum OnCard {
    Pin(GuidedPythonReadiness),
    Own(GuidedPythonKernel, String),
}

/// What `card` is to the guided analysis on the device R and Python shows
/// (tracked).
pub(super) fn on_card(w: &Welcome, card: &EnvCard) -> Option<OnCard> {
    let q = &w.ready;
    let host = q.host.get();
    let answer = q.omicverse.answer(&host)?;
    if is_pin_card(card, &answer.pin.pinned) {
        return Some(OnCard::Pin(answer.pin));
    }
    let selected = q.omicverse.kernel(&host, card.kernel.as_deref()?)?;
    (selected.compatibility != GuidedOmicverseCompatibility::Missing)
        .then(|| OnCard::Own(selected, tested(&answer.pin.pinned).to_owned()))
}

impl OnCard {
    pub(super) fn guided(&self) -> Option<Guided> {
        match self {
            OnCard::Pin(answer) => Some(pin_guided(answer)),
            OnCard::Own(selected, tested) => own_guided(selected, tested),
        }
    }
}

/// Making or repairing the pin, as its review words it (drawn as "Before
/// anything installs"): what and where, why, the download, free space and
/// time, the tool, both commands, the privacy line and the verb.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReviewWords {
    pub what: String,
    pub why: Option<String>,
    pub size: Option<String>,
    pub tool: Option<String>,
    /// The commands, conda's then pip's, one per line.
    pub command: String,
    pub privacy: Option<String>,
    pub verb: &'static str,
}

/// "For the guided single-cell analysis in Python." reads "Why: the guided
/// single-cell analysis in Python."; a reason worded otherwise stays as it
/// is.
fn why_line(reason: &str) -> String {
    match reason.strip_prefix("For ") {
        Some(rest) => {
            let mut chars = rest.chars();
            match chars.next() {
                Some(first) => format!("Why: {}{}", first.to_lowercase(), chars.as_str()),
                None => String::new(),
            }
        }
        None => reason.to_owned(),
    }
}

/// "About 342 MB to download · 41.2 GB free · about 1 minute"; Linux has
/// only the download measured.
fn size_line(measurements: &GuidedPythonMeasurements, free_mb: Option<u64>) -> String {
    let mut parts = vec![format!(
        "About {} to download",
        crate::units::file_size(measurements.download_bytes)
    )];
    if let Some(free) = free_mb {
        parts.push(format!(
            "{} free",
            crate::units::file_size(free.saturating_mul(1_000_000))
        ));
    }
    if let Some(seconds) = measurements.install_seconds {
        let minutes = seconds.div_ceil(60).max(1);
        parts.push(format!(
            "about {minutes} {}",
            if minutes == 1 { "minute" } else { "minutes" }
        ));
    }
    parts.join(" · ")
}

pub(super) fn review_words(plan: &RuntimePlan) -> ReviewWords {
    let repair = plan.runtime == NewRuntime::GuidedOmicverseRepair;
    let sccoda = plan.runtime == NewRuntime::GuidedOmicverseScCoda;
    let details = plan.details.as_ref();
    let version = |name: &str| {
        details?
            .packages
            .iter()
            .find(|p| p.name == name)?
            .version
            .clone()
    };
    let folder = (!plan.folder.is_empty()).then_some(plan.folder.as_str());
    let what = if sccoda {
        match folder {
            Some(folder) => format!("Add scCODA to sandhill-omicverse in {folder}."),
            None => "Add scCODA to sandhill-omicverse.".into(),
        }
    } else if repair {
        match folder {
            Some(folder) => format!("Repair sandhill-omicverse in {folder}."),
            None => "Repair sandhill-omicverse.".into(),
        }
    } else {
        let mut what = String::from("Make sandhill-omicverse");
        if let (Some(python), Some(omicverse)) = (version("python"), version("omicverse")) {
            what.push_str(&format!(
                " with Python {}, OmicVerse {omicverse} and the packages on Sandhill's tested list",
                two_parts(&python)
            ));
        }
        if let Some(folder) = folder {
            what.push_str(&format!(" in {folder}"));
        }
        what.push('.');
        what
    };
    let tool = Path::new(&plan.tool)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty());
    ReviewWords {
        what,
        why: details
            .map(|d| why_line(&d.reason))
            .filter(|why| !why.is_empty()),
        size: details.map(|d| size_line(&d.measurements, d.free_mb)),
        tool: tool.map(|tool| {
            if sccoda {
                format!(
                    "Tool: {tool} for what conda-forge has at these versions, then pip for pertpy, JAX and the rest."
                )
            } else {
                format!(
                    "Tool: {tool} for what conda-forge has at these versions, then pip for OmicVerse and the few packages it doesn't."
                )
            }
        }),
        command: details
            .map(|d| d.commands.join("\n"))
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| plan.command.clone()),
        privacy: details
            .map(|d| d.privacy.clone())
            .filter(|p| !p.is_empty()),
        verb: if sccoda {
            "Add"
        } else if repair {
            "Repair"
        } else {
            "Make"
        },
    }
}

// ---- Drawing -----------------------------------------------------------------

fn item_line(item: &Item) -> View {
    let p = wp();
    let mut under = detail(item.detail.clone());
    if item.warn {
        under = under.text_color(p.warn);
    }
    label(item.name.clone(), Some(under.into_element()))
}

/// Packages under a "Ready for" row or in a review: those named, then "and
/// the rest of Sandhill's tested list · Show All", which shows the rest.
pub(super) fn package_items(items: &[Item], rest: &[Item], all: Signal<bool>) -> View {
    let mut list = view().pl(px(look::GAP_12)).gap(px(look::GAP_2));
    for item in items {
        list = list.child(item_line(item));
    }
    if rest.is_empty() {
        return list;
    }
    let rest = rest.to_vec();
    list.child(dynamic(move || {
        if all.get() {
            let mut more = view().w_full().gap(px(look::GAP_2));
            for item in &rest {
                more = more.child(item_line(item));
            }
            return scroll()
                .w_full()
                .max_h(px(look::row() * 6.0))
                .test_id("omicverse-all")
                .child(more)
                .into_element();
        }
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_2))
            .child(detail("and the rest of Sandhill's tested list ·"))
            .child(
                super::ghost("Show All")
                    .test_id("omicverse-show-all")
                    .on_press(move || all.set(true)),
            )
            .into_element()
    }))
}

/// The review of making or repairing the pin, with Cancel and Make or
/// Repair.
pub(super) fn review(plan: &RuntimePlan, a: &Actions, all: Signal<bool>) -> View {
    let p = wp();
    let words = review_words(plan);
    let mut b =
        review::body().child(review::line(words.what, p.text).font_weight(FontWeight::MEDIUM));
    if let Some(why) = words.why {
        b = b.child(review::line(why, p.muted));
    }
    if let Some(details) = &plan.details {
        let named = if plan.runtime == NewRuntime::GuidedOmicverseScCoda {
            SCCODA_FIRST
        } else {
            FIRST
        };
        let (first, rest) = lists(&details.packages, named);
        b = b.child(package_items(&first, &rest, all).pl(px(0.0)));
    }
    if let Some(size) = words.size {
        b = b.child(review::line(size, p.muted));
    }
    if let Some(tool) = words.tool {
        b = b.child(review::line(tool, p.muted));
    }
    for note in &plan.notes {
        b = b.child(review::line(note.clone(), p.muted));
    }
    b = b.child(review::command_or_refusal(
        &words.command,
        plan.refused.as_deref(),
        review::needs_space(&plan.refused_fix).then(|| a.space.clone()),
    ));
    if let Some(privacy) = words.privacy {
        b = b.child(review::line(privacy, p.muted));
    }
    let can_run = plan.refused.is_none() && !plan.command.is_empty();
    let mut buttons = vec![review::small_button(
        "Cancel",
        Kind::Plain,
        a.cancel.clone(),
    )];
    if can_run {
        buttons.push(
            review::small_button(words.verb, Kind::Primary, a.run.clone()).test_id("install-run"),
        );
    }
    b.test_id("omicverse-review")
        .child(widgets::dialog_buttons(buttons))
}

/// The pin's row above the cards when it has no card (drawn as "Make
/// it"): sandhill-omicverse with Make… while it isn't made, or with what
/// differs and Repair… when its kernel is gone; the review under it.
pub(super) fn offer(w: &Welcome, busy: bool) -> Option<View> {
    let q = &w.ready;
    let host = q.host.get();
    let answer = q.omicverse.answer(&host)?;
    let pin = &answer.pin.pinned;
    let reviewing = |at: RuntimeRow| {
        q.reviewing
            .with(|r| matches!(r, Some(QuickReview::Runtime(row, _)) if *row == at))
    };
    let mut rows = Vec::new();
    match pin.state {
        GuidedPythonPinState::NotMade => {
            let make = w.clone();
            let open = reviewing(RuntimeRow::Omicverse);
            let line = super::row_d(PIN, offer_line(pin)).child(
                btn(
                    "Make…",
                    if open { Kind::Primary } else { Kind::Plain },
                    !busy,
                )
                .test_id("omicverse-make")
                .on_press(move || make.omicverse_make()),
            );
            rows.push(
                view()
                    .child(line)
                    .child(runtime_review(w, RuntimeRow::Omicverse))
                    .into_element(),
            );
        }
        GuidedPythonPinState::NeedsAttention => {
            // With a card, the card says it (`cards.rs`).
            let carded = q.cards.list.with(|l| {
                l.as_ref()
                    .and_then(|l| l.as_ref().ok())
                    .is_some_and(|cards| cards.iter().any(|card| is_pin_card(card, pin)))
            });
            if carded {
                return None;
            }
            let (status, _) = pin_status(pin);
            let mut line = row(
                PIN,
                Some(detail(status).text_color(wp().warn).into_element()),
            );
            if pin.can_repair {
                let repair = w.clone();
                line = line.child(
                    btn("Repair…", Kind::Plain, !busy)
                        .test_id("omicverse-repair")
                        .on_press(move || repair.omicverse_repair()),
                );
            }
            let items: Vec<Item> = pin.problems.iter().map(problem_item).collect();
            rows.push(
                view()
                    .child(line)
                    .child((!items.is_empty()).then(|| {
                        card_body().child(package_items(&items, &[], q.omicverse.card_all))
                    }))
                    .child(runtime_review(w, RuntimeRow::OmicverseRepair))
                    .into_element(),
            );
        }
        GuidedPythonPinState::Ready | GuidedPythonPinState::UnsupportedPlatform => return None,
    }
    Some(
        boxed(rows)
            .test_id("omicverse-offer")
            .element_ref(&q.omicverse.offer_ref),
    )
}

/// The pin card's Check and Repair: what differs from Sandhill's list,
/// Repair… when Sandhill made it, and the review.
pub(super) fn pin_check(w: &Welcome, answer: &GuidedPythonReadiness, busy: bool) -> View {
    let pin = &answer.pinned;
    let q = &w.ready;
    let host = q.host.get();
    let checking = q
        .omicverse
        .found
        .with(|f| f.get(&host).is_some_and(|f| f.checking));
    let mut body = card_body().test_id("omicverse-check");
    if checking {
        return body.child(detail("Checking sandhill-omicverse…"));
    }
    body = body.child(detail(check_line(pin)));
    let items: Vec<Item> = pin.problems.iter().map(problem_item).collect();
    if !items.is_empty() {
        body = body.child(package_items(&items, &[], q.omicverse.card_all).pl(px(0.0)));
    }
    // A broken scCODA add-on is repaired with the rest of the list.
    if pin.state != GuidedPythonPinState::Ready || pin.sccoda == GuidedScCodaState::NeedsAttention {
        if pin.can_repair {
            let repair = w.clone();
            body = body.child(
                view().flex_row().child(
                    btn("Repair…", Kind::Plain, !busy)
                        .test_id("omicverse-repair")
                        .on_press(move || repair.omicverse_repair()),
                ),
            );
        } else {
            body = body.child(detail(
                "Sandhill can repair only the sandhill-omicverse environment it made.",
            ));
        }
    }
    body.child(runtime_review(w, RuntimeRow::OmicverseRepair))
}

/// The scCODA add-on's row on the pin's card: its line, Add scCODA… while
/// it can be added, and its review under it.
pub(super) fn sccoda_row(w: &Welcome, pin: &GuidedPythonPin, busy: bool) -> Option<View> {
    let (words, warn, offer) = sccoda_line(pin)?;
    let mut under = detail(words);
    if warn {
        under = under.text_color(wp().warn);
    }
    let mut line = row("scCODA add-on", Some(under.into_element())).test_id("omicverse-sccoda");
    if offer {
        let reviewing = w.ready.reviewing.with(|r| {
            matches!(
                r,
                Some(QuickReview::Runtime(RuntimeRow::OmicverseScCoda, _))
            )
        });
        let add = w.clone();
        line = line.child(
            btn(
                "Add scCODA…",
                if reviewing {
                    Kind::Primary
                } else {
                    Kind::Plain
                },
                !busy,
            )
            .test_id("omicverse-add-sccoda")
            .on_press(move || add.omicverse_add_sccoda()),
        );
    }
    Some(
        view()
            .child(line)
            .children(runtime_review(w, RuntimeRow::OmicverseScCoda)),
    )
}

/// The guided analysis's row in a card's "Ready for", with its packages
/// when open.
pub(super) fn guided_row(
    guided: &Guided,
    open: bool,
    toggle: impl Fn() + 'static,
    all: Signal<bool>,
) -> View {
    let p = wp();
    let mut line = view()
        .flex_row()
        .items_center()
        .w_full()
        .min_h(move || px(look::row()))
        .gap(px(look::GAP_6))
        .cursor_pointer()
        .test_id(&format!("ready-for-{GUIDED_ID}"))
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .on_press(toggle);
    line = match guided.mark {
        Mark::Done => line.child(icon("step.done", look::icon, p.ok)),
        Mark::Warn => line.child(icon("warning", look::icon, p.warn)),
        Mark::Nothing => line,
    };
    line = line
        .child(text(guided.title.clone()).flex_1().min_w(px(0.0)))
        .child(super::disclosure_icon(open));
    let mut block = view().w_full().gap(px(look::GAP_2)).child(line);
    if open {
        block = block.child(
            package_items(&guided.items, &guided.rest, all)
                .test_id(&format!("{GUIDED_ID}-packages")),
        );
    }
    block
}

/// The quiet line rows after "Ready for": the pin's, or a person's own.
pub(super) fn quiet_line(words: &str, id: &str) -> View {
    view()
        .flex_row()
        .items_center()
        .w_full()
        .min_h(move || px(look::row()))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .test_id(id)
        .child(detail(words.to_owned()).flex_1().min_w(px(0.0)))
}

/// The check aid's view of the pin: `welcome ready-state`'s part.
pub(super) fn state_line(w: &Welcome) -> String {
    let q = &w.ready;
    let host = q.host.get_untracked();
    untracked(|| match q.omicverse.found.with(|f| f.get(&host).cloned()) {
        None => "omicverse unchecked".into(),
        Some(Found { checking, answer }) => {
            let answer = match answer {
                None => "none".into(),
                Some(Err(err)) => format!("failed({err})"),
                Some(Ok(answer)) => format!(
                    "pin {:?} kernel {:?} problems {} chosen {}",
                    answer.pin.pinned.state,
                    answer.pin.pinned.kernel,
                    answer.pin.pinned.problems.len(),
                    match &answer.chosen {
                        Ok((kernel, _)) => kernel.clone(),
                        Err(block) => block.text(),
                    }
                ),
            };
            format!(
                "omicverse {answer}{}",
                if checking { " (checking)" } else { "" }
            )
        }
    })
}

#[cfg(test)]
mod tests;
