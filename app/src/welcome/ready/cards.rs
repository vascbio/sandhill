//! One card per R or Python environment on the device
//! (`app/src/welcome/start_screen/quick_tools/cards.rs`): its name and
//! status, with the one fix a problem has; opened, "Ready for", Add
//! Packages…, Updates, Check and Repair and More, then Details.

use std::cell::Cell;
use std::collections::HashSet;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;

use super::lasting;
use sandhill_proto::{
    CORE_KIT, Call, EnvAction, EnvActionPlan, EnvCard, EnvKitPackage, EnvMode, InstallPrefs,
    InstallTarget, InstallTool, KITS, Kit, OmicversePrivacy, PackageAction, PackageChange,
    PackageHit, PackageUpdate, QuickPackage, QuickPackageSource, QuickReadiness, QuickTool,
    RUpgrade, UndoInfo,
};

use super::super::install_confirm::{self as review, Review};
use super::super::widgets::{self, Kind, Tip as _, wp};
use super::super::{Page, Welcome};
use super::{
    Confirm, PackageRow, QuickReview, RuntimeRow, Section, boxed, btn, card_body, check_again,
    detail, disclosure_icon, environment, install_in, ipykernel_review, ipykernel_row,
    kernel_review, label, more_enrichment_purpose, more_single_cell_purpose, omicverse,
    package_panel, python_rows, r_line, r_offers, reviews, row, row_d, section_title,
    terminal_here,
};
use crate::devices::Machine;
use crate::icons::icon;
use crate::look;

const SEARCH_PAUSE: Duration = Duration::from_millis(250);
const CARD_REASON: &str = "Installed from R and Python";

/// The open card.
#[derive(Clone, Debug, PartialEq)]
struct OpenCard {
    id: String,
    panel: Panel,
    details: bool,
    ready_open: HashSet<&'static str>,
    kits: HashSet<&'static str>,
    /// Updates were asked for since the card opened.
    updates_asked: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Panel {
    #[default]
    None,
    Add,
    Updates,
    Check,
    Kits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum More {
    New,
    Duplicate,
    Export,
    Import,
    Delete,
    Terminal,
    Undo,
}

#[derive(Clone, Debug, PartialEq)]
enum Destination {
    NewR,
    Duplicate { env: String },
    Import { file: String },
}

/// Where a new folder goes; its name is [`State::dest_name`].
#[derive(Clone, Debug, PartialEq)]
struct DestinationForm {
    action: Destination,
    parent: String,
}

/// The cards' state. The open card's search, picks and updates are kept
/// apart, so the search field keeps the keyboard as they change.
#[derive(Clone)]
pub(super) struct State {
    pub(super) list: Signal<Option<Result<Vec<EnvCard>, String>>>,
    generation: Rc<Cell<u64>>,
    pub(super) loading: Signal<bool>,
    pub(super) focus_explore: Signal<bool>,
    open: Signal<Option<OpenCard>>,
    job_card: Signal<Option<String>>,
    new_offers: Signal<bool>,
    destination: Signal<Option<DestinationForm>>,
    dest_name: Signal<String>,
    /// Why Open Terminal Here didn't open, for the environment it was for.
    terminal_error: Signal<Option<(String, String)>>,
    pub(super) query: Signal<String>,
    hits: Signal<Option<Result<Vec<PackageHit>, String>>>,
    picked: Signal<Vec<PackageHit>>,
    searches: Rc<Cell<u64>>,
    updates: Signal<Option<Result<Vec<PackageUpdate>, String>>>,
    update_reads: Rc<Cell<u64>>,
    /// More's menu, where it was pressed.
    pub(super) more_at: Signal<Option<Point<Points>>>,
    /// The PubOmixR version an update was asked from, for the prompt to
    /// restart R once the new one is in.
    pubomixr_from: Signal<Option<String>>,
}

impl State {
    pub(super) fn new() -> Self {
        State {
            list: signal(None),
            generation: Rc::default(),
            loading: signal(false),
            focus_explore: signal(false),
            open: signal(None),
            job_card: signal(None),
            new_offers: signal(false),
            destination: signal(None),
            dest_name: signal(String::new()),
            terminal_error: signal(None),
            query: signal(String::new()),
            hits: signal(None),
            picked: signal(Vec::new()),
            searches: Rc::default(),
            updates: signal(None),
            update_reads: Rc::default(),
            more_at: signal(None),
            pubomixr_from: signal(None),
        }
    }

    /// Another device: its cards are read afresh.
    pub(super) fn leave_device(&self) {
        self.generation.set(self.generation.get() + 1);
        self.searches.set(self.searches.get() + 1);
        self.update_reads.set(self.update_reads.get() + 1);
        batch(|| {
            self.list.set(None);
            self.loading.set(false);
            self.focus_explore.set(false);
            self.open.set(None);
            self.job_card.set(None);
            self.new_offers.set(false);
            self.destination.set(None);
            self.terminal_error.set(None);
            self.query.set(String::new());
            self.hits.set(None);
            self.picked.set(Vec::new());
            self.updates.set(None);
            self.more_at.set(None);
        });
    }

    pub(super) fn open_id(&self) -> Option<String> {
        self.open
            .with_untracked(|o| o.as_ref().map(|o| o.id.clone()))
    }

    fn edit_open(&self, f: impl FnOnce(&mut OpenCard)) {
        self.open.update(|o| {
            if let Some(o) = o {
                f(o);
            }
        });
    }

    /// The check aid's Details.
    pub(super) fn toggle_details(&self) {
        self.edit_open(|o| o.details = !o.details);
    }

    /// The check aid's "Ready for" row.
    pub(super) fn toggle_ready_row(&self, id: &str) {
        if let Some(id) = ready_id(id) {
            self.edit_open(|o| {
                if !o.ready_open.remove(id) {
                    o.ready_open.insert(id);
                }
            });
        }
    }

    /// The check aid's tick on search result `ix`.
    pub(super) fn pick_hit(&self, ix: usize) -> Result<(), String> {
        let hit = self
            .hits
            .with_untracked(|h| {
                h.as_ref()
                    .and_then(|h| h.as_ref().ok())
                    .and_then(|h| h.get(ix).cloned())
            })
            .ok_or(format!("no search result {ix}"))?;
        self.picked.update(|p| {
            if p.iter().any(|x| x.name == hit.name && x.tool == hit.tool) {
                p.retain(|x| x.name != hit.name);
            } else {
                p.retain(|x| x.name != hit.name);
                p.push(hit);
            }
        });
        Ok(())
    }
}

/// A "Ready for" row's id, as written.
pub(super) fn ready_id(name: &str) -> Option<&'static str> {
    if name == EXPLORE_TABLE {
        return Some(EXPLORE_TABLE);
    }
    KITS.iter().find(|kit| kit.id == name).map(|kit| kit.id)
}

fn is_r(card: &EnvCard) -> bool {
    card.language == "r"
}

fn conda_source(source: &str) -> bool {
    !matches!(source, "" | "CRAN" | "Bioconductor" | "GitHub" | "PyPI")
}

fn writable_libraries(card: &EnvCard) -> Vec<String> {
    card.libraries
        .iter()
        .filter(|lib| lib.writable)
        .map(|lib| lib.path.clone())
        .collect()
}

fn card_target(card: &EnvCard, prefs: &InstallPrefs, libraries: &[String]) -> InstallTarget {
    if is_r(card) {
        review::r_target(card.program.clone(), libraries, prefs)
    } else {
        InstallTarget::Python {
            prefix: card.folder.clone(),
            python: card.program.clone(),
        }
    }
}

fn update_changes(card: &EnvCard, updates: &[PackageUpdate]) -> Vec<PackageChange> {
    let mut groups: Vec<PackageChange> = Vec::new();
    for update in updates {
        let target = if is_r(card) {
            InstallTarget::R {
                r: card.program.clone(),
                library: update.library.clone(),
            }
        } else {
            InstallTarget::Python {
                prefix: card.folder.clone(),
                python: card.program.clone(),
            }
        };
        let tool = if conda_source(&update.source) {
            Some(InstallTool::Conda)
        } else if is_r(card) {
            Some(InstallTool::R)
        } else {
            card.tools
                .iter()
                .map(|info| info.tool)
                .find(|tool| matches!(tool, InstallTool::Uv | InstallTool::Pip))
        };
        if let Some(group) = groups
            .iter_mut()
            .find(|group| group.target == target && group.tool == tool)
        {
            group.packages.push(update.name.clone());
        } else {
            groups.push(PackageChange {
                action: PackageAction::Update,
                target,
                tool,
                packages: vec![update.name.clone()],
                reason: "Updated from R and Python".into(),
            });
        }
    }
    groups
}

fn package_names_for_kit(kit: &Kit, r: bool, conda: bool) -> impl Iterator<Item = &'static str> {
    kit.r
        .iter()
        .filter(move |_| r)
        .map(|&(name, _)| name)
        .chain(kit.python.iter().filter(move |_| !r).map(
            move |&(conda_name, pypi)| {
                if conda { conda_name } else { pypi }
            },
        ))
}

fn explore_program(found: &QuickReadiness) -> Option<&str> {
    found.r.as_ref().map(|r| r.path.as_str())
}

const EXPLORE_TABLE: &str = "explore-table";
const EXPLORE_LABEL: &str = "Explore a Table";
const QUARTO_NOTE: &str = "Quarto is installed separately. You can get it from quarto.org.";

fn uses_explore(card: &EnvCard, found: &QuickReadiness) -> bool {
    is_r(card) && explore_program(found) == Some(card.program.as_str())
}

fn explore_task(tool: QuickTool) -> &'static str {
    match tool {
        QuickTool::Plot => EXPLORE_TABLE,
        QuickTool::Differential | QuickTool::Symbols => "bulk",
        QuickTool::Enrichment | QuickTool::MoreEnrichment => "pathways",
        QuickTool::SingleCell | QuickTool::MoreSingleCell => "singlecell-r",
    }
}

fn applies(kit: &Kit, card: &EnvCard) -> bool {
    if is_r(card) {
        !kit.r.is_empty()
    } else {
        !kit.python.is_empty()
    }
}

fn kit_ready(kit: &Kit, card: &EnvCard, found: &QuickReadiness) -> bool {
    card.kits.iter().any(|id| id == kit.id)
        && (!uses_explore(card, found)
            || found
                .packages
                .iter()
                .filter(|package| explore_task(package.tool) == kit.id)
                .all(|package| package.version.is_some()))
}

struct ReadyPackage<'a> {
    name: &'a str,
    install_name: &'a str,
    explore: Option<&'a QuickPackage>,
    kit: Option<&'a EnvKitPackage>,
}

impl ReadyPackage<'_> {
    fn installed(&self) -> Option<bool> {
        self.explore
            .map(|pkg| pkg.version.is_some())
            .or_else(|| self.kit.map(|pkg| pkg.installed))
    }
}

fn ready_packages<'a>(
    card: &'a EnvCard,
    found: &'a QuickReadiness,
    id: &str,
) -> Vec<ReadyPackage<'a>> {
    let mut packages = Vec::new();
    if uses_explore(card, found) {
        packages.extend(
            found
                .packages
                .iter()
                .filter(|pkg| explore_task(pkg.tool) == id)
                .map(|pkg| ReadyPackage {
                    name: &pkg.name,
                    install_name: &pkg.name,
                    explore: Some(pkg),
                    kit: None,
                }),
        );
    }
    if let Some(kit) = KITS.iter().find(|kit| kit.id == id) {
        let r = is_r(card);
        let conda = card
            .tools
            .first()
            .is_some_and(|tool| tool.tool == InstallTool::Conda);
        for (name, install_name) in
            package_names_for_kit(kit, r, false).zip(package_names_for_kit(kit, r, conda))
        {
            if !packages.iter().any(|pkg| pkg.name == name) {
                packages.push(ReadyPackage {
                    name,
                    install_name,
                    explore: None,
                    kit: card.kit_packages.iter().find(|pkg| pkg.name == name),
                });
            }
        }
    }
    packages
}

fn ready_tasks<'a>(
    card: &'a EnvCard,
    found: &'a QuickReadiness,
) -> impl Iterator<Item = (&'static str, &'static str, bool)> + 'a {
    uses_explore(card, found)
        .then(|| {
            let ready = card.kernel.is_some()
                && found.r.as_ref().is_some_and(|r| r.new_enough)
                && found
                    .packages
                    .iter()
                    .filter(|pkg| pkg.tool == QuickTool::Plot)
                    .all(|pkg| pkg.version.is_some());
            (EXPLORE_TABLE, EXPLORE_LABEL, ready)
        })
        .into_iter()
        .chain(
            KITS.iter()
                .filter(move |kit| applies(kit, card))
                .map(move |kit| (kit.id, kit.label, kit_ready(kit, card, found))),
        )
}

fn package_detail(pkg: &ReadyPackage<'_>, card: &EnvCard, found: &QuickReadiness) -> String {
    let mut detail = match pkg.installed() {
        Some(false) => match pkg.explore.map(|pkg| pkg.tool) {
            Some(QuickTool::Symbols) if pkg.name.starts_with("org.") => {
                let organism = if pkg.name == "org.Hs.eg.db" {
                    "human"
                } else {
                    "mouse"
                };
                format!("Not installed · gene symbols for {organism} genes, about 90 MB")
            }
            Some(QuickTool::MoreEnrichment) => {
                format!("Not installed · {}", more_enrichment_purpose(pkg.name))
            }
            Some(QuickTool::MoreSingleCell) => {
                format!("Not installed · {}", more_single_cell_purpose(pkg.name))
            }
            _ => "Not installed".into(),
        },
        Some(true) => {
            let version = pkg
                .explore
                .and_then(|pkg| pkg.version.as_deref())
                .or_else(|| pkg.kit.and_then(|pkg| pkg.version.as_deref()));
            let library = pkg
                .explore
                .and_then(|pkg| pkg.library.as_deref())
                .or_else(|| pkg.kit.and_then(|pkg| pkg.library.as_deref()));
            let r = is_r(card);
            let ours = pkg.explore.is_some_and(|pkg| pkg.by_sandhill)
                || found.installed.iter().any(|item| {
                    if !item.ours || version != Some(item.version.as_str()) {
                        return false;
                    }
                    match item.kind.as_str() {
                        "r-package" if r => {
                            item.name == pkg.name && library == Some(item.place.as_str())
                        }
                        "conda-package" if r => {
                            library.is_some_and(|lib| Path::new(lib).starts_with(&item.place))
                                && item
                                    .name
                                    .strip_prefix("r-")
                                    .or_else(|| item.name.strip_prefix("bioconductor-"))
                                    .is_some_and(|name| name.eq_ignore_ascii_case(pkg.name))
                        }
                        "conda-package" | "python-package" | "ipykernel" if !r => {
                            item.place == card.folder
                                && (item.name.eq_ignore_ascii_case(pkg.name)
                                    || KITS.iter().flat_map(|kit| kit.python).any(
                                        |&(conda, pypi)| item.name == conda && pkg.name == pypi,
                                    ))
                        }
                        _ => false,
                    }
                });
            let state = if ours {
                "installed by Sandhill"
            } else {
                "yours"
            };
            let mut detail = version.map_or_else(
                || state.to_owned(),
                |version| format!("{version} · {state}"),
            );
            if let Some(library) = library {
                detail.push_str(" · ");
                detail.push_str(library);
            }
            detail
        }
        None => "Not checked".into(),
    };
    if let Some(QuickPackageSource::Github { repo }) = pkg.explore.map(|pkg| &pkg.source) {
        detail.push_str(" · from GitHub (");
        detail.push_str(repo.split_once('@').map_or(repo.as_str(), |(repo, _)| repo));
        detail.push(')');
    }
    detail
}

fn python_parts(card: &EnvCard) -> (&str, &str) {
    let name = card.name.strip_prefix("Python").unwrap_or("");
    let version = name
        .trim_start()
        .split([' ', '(', '·'])
        .next()
        .unwrap_or_default();
    let environment = name
        .split_once(" (")
        .and_then(|(_, env)| env.strip_suffix(')'))
        .or_else(|| {
            Path::new(&card.folder)
                .file_name()
                .and_then(|folder| folder.to_str())
        })
        .unwrap_or(&card.folder);
    (version, environment)
}

fn python_title_parts(version: &str, environment: &str) -> String {
    if version.is_empty() {
        format!("Python · {environment}")
    } else {
        let version = version.split_once('.').map_or(version, |(major, minor)| {
            let end = minor
                .find('.')
                .map_or(version.len(), |end| major.len() + 1 + end);
            &version[..end]
        });
        format!("Python {version} · {environment}")
    }
}

fn card_title(card: &EnvCard, cards: &[EnvCard]) -> String {
    if is_r(card) {
        return card
            .name
            .split(" · ")
            .next()
            .unwrap_or(&card.name)
            .to_owned();
    }
    let (version, environment) = python_parts(card);
    if cards
        .iter()
        .any(|other| !is_r(other) && other.id != card.id && python_parts(other).1 == environment)
    {
        python_title_parts(version, &card.folder)
    } else {
        python_title_parts(version, environment)
    }
}

fn undo_label(undo: Option<&UndoInfo>) -> Option<String> {
    undo.map(|undo| format!("Undo {} ({})", undo.what, undo.date))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CardFix {
    ExplorePackages,
    Repair,
    Reinstall,
    Irkernel,
    Ipykernel,
    NewR,
    /// sandhill-omicverse differs from its list: reinstall the list.
    PinRepair,
    /// A person's OmicVerse is too old: the offer of sandhill-omicverse.
    UsePin,
}

impl CardFix {
    fn label(self) -> &'static str {
        match self {
            Self::ExplorePackages => "Install…",
            Self::Repair | Self::PinRepair => "Repair…",
            Self::Reinstall => "Reinstall Packages…",
            Self::Irkernel => "Install IRkernel…",
            Self::Ipykernel => "Add ipykernel…",
            Self::NewR => "Install R…",
            Self::UsePin => "Use sandhill-omicverse…",
        }
    }
}

/// A Python card's line and its one fix, from what it is to the guided
/// analysis (`omicverse::OnCard`): the pin's ("Ready for single-cell in
/// Python", or what differs, with Repair… when Sandhill made it), or a
/// person's own OmicVerse (ready, with a note, or too old, with Use
/// sandhill-omicverse… while the pin isn't made). `None` keeps the card's
/// own line. The `bool` is the warn colour.
fn guided_status(
    on: &omicverse::OnCard,
    pin_made: bool,
) -> Option<(String, bool, Option<CardFix>)> {
    match on {
        omicverse::OnCard::Pin(answer) => {
            let (status, problem) = omicverse::pin_status(&answer.pinned);
            let fix = (problem && answer.pinned.can_repair).then_some(CardFix::PinRepair);
            Some((status, problem, fix))
        }
        omicverse::OnCard::Own(selected, _) => {
            let (status, refused) = omicverse::own_status(selected)?;
            let fix = (refused && !pin_made).then_some(CardFix::UsePin);
            Some((status, refused, fix))
        }
    }
}

fn card_status(card: &EnvCard, found: &QuickReadiness) -> (String, Option<CardFix>) {
    if !card.needs_repair.is_empty()
        || card
            .check
            .as_ref()
            .is_some_and(|check| check.problems.iter().any(|p| p.fix.is_some()))
    {
        let detail = if card.status.starts_with("Needs repair") {
            card.status.clone()
        } else {
            "Needs repair".into()
        };
        return (detail, Some(CardFix::Repair));
    }
    if let Some(upgrade) = card.upgraded_from.as_ref().filter(|up| up.packages > 0) {
        return (
            format!("R was upgraded from {}", upgrade.version),
            Some(CardFix::Reinstall),
        );
    }
    let explore = uses_explore(card, found);
    if explore {
        let (new_enough, detail) = r_line(found);
        if !new_enough {
            return (detail, Some(CardFix::NewR));
        }
        let missing = found
            .packages
            .iter()
            .filter(|pkg| pkg.tool == QuickTool::Plot && pkg.version.is_none())
            .count();
        if missing != 0 {
            let packages = if missing == 1 { "package" } else { "packages" };
            return (
                format!("{missing} {packages} missing for {EXPLORE_LABEL}"),
                Some(CardFix::ExplorePackages),
            );
        }
    }
    if card.kernel.is_none() {
        let fix = if is_r(card) {
            CardFix::Irkernel
        } else {
            CardFix::Ipykernel
        };
        let detail = if explore {
            "Needs an R kernel for Explore a Table"
        } else {
            "No kernel found"
        };
        return (detail.into(), Some(fix));
    }
    let mut kits = KITS
        .iter()
        .filter(|kit| kit_ready(kit, card, found))
        .map(|kit| kit.label);
    let kit_count = kits.clone().count();
    let text = match (explore, kit_count) {
        (true, 0) => format!("Ready for {EXPLORE_LABEL}"),
        (true, 1) => format!("Ready for {EXPLORE_LABEL} and {}", kits.next().unwrap()),
        (true, _) => format!("Ready for {EXPLORE_LABEL} and {kit_count} kits"),
        (false, 0) => "Ready for notebooks".into(),
        (false, 1) => format!("Ready for {}", kits.next().unwrap()),
        (false, 2) => format!(
            "Ready for {} and {}",
            kits.next().unwrap(),
            kits.next().unwrap()
        ),
        (false, _) => format!("Ready for {kit_count} kits"),
    };
    (text, None)
}

/// The open panel's list scrolls on its own, at most six rows high.
fn package_list() -> Scroll {
    scroll().w_full().max_h(px(look::row() * 6.0))
}

// ---- Actions ---------------------------------------------------------------

impl Welcome {
    /// Opens the card of the R Explore a Table uses, once the cards and the
    /// check are read; with none, the New Environment offers.
    pub(super) fn quick_focus_explore(&self) {
        let q = &self.ready;
        if !q.cards.focus_explore.get_untracked() || q.busy_now() {
            return;
        }
        let (Some(Ok(cards)), Some(Ok(found))) =
            (q.cards.list.get_untracked(), q.readiness.get_untracked())
        else {
            return;
        };
        let id = explore_program(&found)
            .and_then(|program| {
                cards
                    .iter()
                    .find(|card| is_r(card) && card.program == program)
            })
            .map(|card| card.id.clone());
        q.cards.focus_explore.set(false);
        if let Some(id) = id {
            if q.cards.open_id().as_ref() != Some(&id) {
                self.quick_toggle_card(id);
            }
        } else {
            q.cards.new_offers.set(true);
        }
    }

    pub(super) fn quick_list_cards(&self) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let state = &self.ready.cards;
        if state.loading.get_untracked() {
            return;
        }
        state.loading.set(true);
        let generation = state.generation.get();
        let pending = daemon.call::<Vec<EnvCard>>(Call::ListEnvironments);
        let w = self.clone();
        lasting(async move {
            let result = pending.await;
            let state = &w.ready.cards;
            if state.generation.get() != generation {
                return;
            }
            let gone = match &result {
                Ok(cards) => state.open.with_untracked(|o| {
                    o.as_ref()
                        .is_some_and(|open| !cards.iter().any(|card| card.id == open.id))
                }),
                Err(_) => false,
            };
            batch(|| {
                state.loading.set(false);
                if gone {
                    state.open.set(None);
                    state.destination.set(None);
                    w.ready.clear_review();
                }
                state.list.set(Some(result.map_err(|err| err.to_string())));
            });
            w.omicverse_ask_cards();
        });
    }

    pub(super) fn quick_invalidate_cards(&self) {
        let state = &self.ready.cards;
        state.generation.set(state.generation.get() + 1);
        state.loading.set(false);
        state.update_reads.set(state.update_reads.get() + 1);
        batch(|| {
            state.updates.set(None);
            state.picked.set(Vec::new());
            state.edit_open(|o| o.updates_asked = false);
        });
        if self.page.get_untracked() == Page::Ready {
            self.quick_list_cards();
            self.quick_search_cards();
            if state
                .open
                .with_untracked(|o| o.as_ref().is_some_and(|o| o.panel == Panel::Updates))
            {
                self.quick_load_updates();
            }
        } else {
            state.list.set(None);
        }
    }

    pub(super) fn quick_toggle_card(&self, id: String) {
        let q = &self.ready;
        q.clear_review();
        let state = &q.cards;
        state.searches.set(state.searches.get() + 1);
        state.update_reads.set(state.update_reads.get() + 1);
        batch(|| {
            q.python_form.set(None);
            q.omicverse.card_all.set(false);
            state.new_offers.set(false);
            state.destination.set(None);
            state.terminal_error.set(None);
            state.more_at.set(None);
            state.query.set(String::new());
            state.hits.set(None);
            state.picked.set(Vec::new());
            state.updates.set(None);
            if state.open_id().as_ref() == Some(&id) {
                state.open.set(None);
            } else {
                state.open.set(Some(OpenCard {
                    id,
                    panel: Panel::None,
                    details: false,
                    ready_open: HashSet::new(),
                    kits: HashSet::new(),
                    updates_asked: false,
                }));
            }
        });
    }

    /// Searches for what is typed, after a short pause.
    pub(super) fn quick_search_cards(&self) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let state = &self.ready.cards;
        let Some(env) = state.open_id() else {
            return;
        };
        let n = state.searches.get() + 1;
        state.searches.set(n);
        state.hits.set(None);
        let query = state.query.get_untracked().trim().to_owned();
        if query.is_empty() {
            return;
        }
        let w = self.clone();
        lasting(async move {
            timer(SEARCH_PAUSE).await;
            let state = &w.ready.cards;
            if state.searches.get() != n {
                return;
            }
            let result = daemon
                .call::<Vec<PackageHit>>(Call::SearchPackages { env, query })
                .await;
            if state.searches.get() == n {
                state.hits.set(Some(result.map_err(|err| err.to_string())));
            }
        });
    }

    fn quick_load_updates(&self) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let state = &self.ready.cards;
        let Some(env) = state.open_id() else {
            return;
        };
        let n = state.update_reads.get() + 1;
        state.update_reads.set(n);
        batch(|| {
            state.updates.set(None);
            state.edit_open(|o| o.updates_asked = true);
        });
        let request = daemon.call::<Vec<PackageUpdate>>(Call::EnvUpdates { env });
        let state = state.clone();
        lasting(async move {
            let result = request.await;
            if state.update_reads.get() == n {
                state
                    .updates
                    .set(Some(result.map_err(|err| err.to_string())));
            }
        });
    }

    pub(super) fn quick_select_panel(&self, panel: Panel) {
        let q = &self.ready;
        q.clear_review();
        let state = &q.cards;
        batch(|| {
            q.python_form.set(None);
            state.destination.set(None);
            state.new_offers.set(false);
            state.edit_open(|o| o.panel = panel);
        });
        if panel == Panel::Updates
            && state
                .open
                .with_untracked(|o| o.as_ref().is_some_and(|o| !o.updates_asked))
        {
            self.quick_load_updates();
        }
    }

    fn quick_ensure_card(&self, id: &str) {
        if self.ready.cards.open_id().as_deref() != Some(id) {
            self.quick_toggle_card(id.to_owned());
        }
    }

    fn quick_fix_card(&self, id: &str, fix: CardFix) {
        self.quick_ensure_card(id);
        match fix {
            CardFix::ExplorePackages => self.quick_add_ready(EXPLORE_TABLE, None),
            CardFix::Repair => {
                let has_results =
                    self.quick_card()
                        .and_then(|card| card.check)
                        .is_some_and(|check| {
                            check.problems.iter().any(|problem| problem.fix.is_some())
                        });
                self.quick_select_panel(Panel::Check);
                if !has_results {
                    self.quick_ask_environment(EnvAction::Check { env: id.to_owned() });
                }
            }
            CardFix::Reinstall => self.quick_reinstall_old(id.to_owned()),
            CardFix::Irkernel | CardFix::Ipykernel => {
                let Some(card) = self.quick_card() else {
                    return;
                };
                let bare = self.ready.found_now().and_then(|found| {
                    found
                        .python
                        .bare
                        .iter()
                        .find(|env| env.prefix == card.folder)
                        .map(|env| env.prefix.clone())
                });
                if !is_r(&card)
                    && let Some(prefix) = bare
                {
                    self.quick_ask_ipykernel(prefix);
                } else if card.kind == "own" {
                    self.quick_begin_own_kits(fix == CardFix::Ipykernel, None);
                } else if is_r(&card) {
                    let canonical = card
                        .id
                        .strip_prefix("r:")
                        .unwrap_or(&card.program)
                        .to_owned();
                    self.quick_plan_kernel(card.program.clone(), canonical);
                }
            }
            CardFix::NewR => self.quick_more_action(More::New),
            CardFix::PinRepair => {
                self.quick_select_panel(Panel::Check);
                self.omicverse_repair();
            }
            CardFix::UsePin => self.omicverse_make(),
        }
    }

    /// Check and Repair on the pin's card: what differs from Sandhill's
    /// list, read again (not the environment check other cards run).
    fn quick_check_pin(&self) {
        self.quick_select_panel(Panel::Check);
        let host = self.ready.host.get_untracked();
        self.omicverse_check(&host, true);
    }

    /// The check aid's `ready-omicverse-repair`: Repair… on the pin's card
    /// (opened at its Check and Repair), or on its row when it has no card.
    pub(super) fn quick_fix_omicverse(&self) -> Result<(), String> {
        let q = &self.ready;
        let host = q.host.get_untracked();
        let answer =
            untracked(|| q.omicverse.answer(&host)).ok_or("sandhill-omicverse isn't read yet")?;
        if !answer.pin.pinned.can_repair {
            return Err(
                "Sandhill can repair only the sandhill-omicverse environment it made".into(),
            );
        }
        let card = q.cards.list.with_untracked(|l| {
            l.as_ref().and_then(|l| l.as_ref().ok()).and_then(|cards| {
                cards
                    .iter()
                    .find(|card| omicverse::is_pin_card(card, &answer.pin.pinned))
                    .map(|card| card.id.clone())
            })
        });
        match card {
            Some(id) => self.quick_fix_card(&id, CardFix::PinRepair),
            None => self.omicverse_repair(),
        }
        Ok(())
    }

    /// The open card's environment.
    /// Installs or updates PubOmixR for this R (`pubomixr_row`), through
    /// the package confirmation; `from` is the version an update leaves.
    fn quick_pubomixr(&self, card: &EnvCard, action: PackageAction, from: Option<String>) {
        let Some(found) = self.ready.found_now() else {
            return;
        };
        let libraries = writable_libraries(card);
        let target = card_target(card, &found.prefs, &libraries);
        self.ready.cards.pubomixr_from.set(from);
        self.quick_request_packages(
            PackageRow::Card,
            libraries,
            vec![PackageChange {
                action,
                target,
                packages: vec!["PubOmixR".into()],
                tool: None,
                reason: "Sandhill's plot style".into(),
            }],
            None,
        );
    }

    fn quick_card(&self) -> Option<EnvCard> {
        let state = &self.ready.cards;
        let id = state.open_id()?;
        state.list.with_untracked(|l| {
            l.as_ref()?
                .as_ref()
                .ok()?
                .iter()
                .find(|card| card.id == id)
                .cloned()
        })
    }

    pub(super) fn quick_install_selected_hits(&self) {
        let q = &self.ready;
        let (Some(card), Some(found)) = (self.quick_card(), q.found_now()) else {
            return;
        };
        let libraries = writable_libraries(&card);
        let target = card_target(&card, &found.prefs, &libraries);
        let mut changes: Vec<PackageChange> = Vec::new();
        for hit in q.cards.picked.get_untracked() {
            if let Some(change) = changes
                .iter_mut()
                .find(|change| change.tool == Some(hit.tool))
            {
                change.packages.push(hit.name.clone());
            } else {
                changes.push(PackageChange {
                    action: PackageAction::Install,
                    target: target.clone(),
                    packages: vec![hit.name.clone()],
                    tool: Some(hit.tool),
                    reason: CARD_REASON.into(),
                });
            }
        }
        self.quick_request_packages(PackageRow::Card, libraries, changes, None);
    }

    fn quick_plan_updates(&self, row: Option<usize>) {
        let Some(card) = self.quick_card() else {
            return;
        };
        let Some(Ok(updates)) = self.ready.cards.updates.get_untracked() else {
            return;
        };
        let updates = match row {
            Some(ix) => updates.get(ix).map_or(&[][..], std::slice::from_ref),
            None => updates.as_slice(),
        };
        let changes = update_changes(&card, updates);
        self.quick_request_packages(PackageRow::Card, Vec::new(), changes, None);
    }

    fn quick_install_package_file(&self) {
        let (Some(card), Some(found)) = (self.quick_card(), self.ready.found_now()) else {
            return;
        };
        let libraries = writable_libraries(&card);
        let target = card_target(&card, &found.prefs, &libraries);
        let plan_id = self.ready.plan_id.get();
        let choose = self.quick_choose_path("Choose a Downloaded Package", true, false);
        let w = self.clone();
        lasting(async move {
            let Some(file) = choose.await else { return };
            if w.ready.plan_id.get() == plan_id {
                w.quick_request_packages(
                    PackageRow::Card,
                    libraries,
                    vec![PackageChange {
                        action: PackageAction::Install,
                        target,
                        packages: vec![file],
                        tool: None,
                        reason: CARD_REASON.into(),
                    }],
                    None,
                );
            }
        });
    }

    fn quick_install_selected_kits(&self) {
        let q = &self.ready;
        let (Some(card), Some(found)) = (self.quick_card(), q.found_now()) else {
            return;
        };
        let kits = q
            .cards
            .open
            .with_untracked(|o| o.as_ref().map(|o| o.kits.clone()))
            .unwrap_or_default();
        if kits.is_empty() {
            return;
        }
        let libraries = writable_libraries(&card);
        let target = card_target(&card, &found.prefs, &libraries);
        let r = is_r(&card);
        let conda = card
            .tools
            .first()
            .is_some_and(|tool| tool.tool == InstallTool::Conda);
        let local = self.quick_local();
        let mut seen = HashSet::new();
        let (source, other): (Vec<_>, Vec<_>) = std::iter::once(&CORE_KIT)
            .chain(KITS.iter().filter(|kit| kits.contains(kit.id)))
            .flat_map(|kit| package_names_for_kit(kit, r, conda))
            .filter(|name| seen.insert(*name))
            .map(str::to_owned)
            .partition(|package| {
                // GSVA has no conda build for Apple silicon Macs.
                r && conda
                    && local
                    && cfg!(all(target_os = "macos", target_arch = "aarch64"))
                    && package == "GSVA"
            });
        let changes = [(other, None), (source, Some(InstallTool::R))]
            .into_iter()
            .filter(|(packages, _)| !packages.is_empty())
            .map(|(packages, tool)| PackageChange {
                action: PackageAction::Install,
                target: target.clone(),
                packages,
                tool,
                reason: "Added kits from R and Python".into(),
            })
            .collect();
        self.quick_request_packages(PackageRow::Card, libraries, changes, None);
    }

    pub(super) fn quick_add_ready(&self, id: &'static str, only: Option<&str>) {
        let (Some(card), Some(found)) = (self.quick_card(), self.ready.found_now()) else {
            return;
        };
        let packages = ready_packages(&card, &found, id);
        let missing = packages.iter().filter(|pkg| {
            pkg.installed() == Some(false)
                && only.is_none_or(|name| {
                    pkg.name == name || name.starts_with("org.") && pkg.name == "AnnotationDbi"
                })
        });
        let python = !is_r(&card);
        let own = card.kind == "own" && found.prefs.mode == Some(EnvMode::Own);
        if own
            && only.is_none()
            && let Some(kit) = KITS.iter().find(|kit| kit.id == id)
            && !kit_ready(kit, &card, &found)
            && missing
                .clone()
                .all(|pkg| package_names_for_kit(kit, !python, false).any(|name| name == pkg.name))
        {
            self.quick_begin_own_kits(python, Some(id));
            return;
        }
        let (target, libraries) = if own && !python {
            let Some(r) = found.own.as_ref().and_then(|own| own.r.as_ref()) else {
                return;
            };
            (environment::own_r_target(r), Vec::new())
        } else {
            let libraries = writable_libraries(&card);
            (card_target(&card, &found.prefs, &libraries), libraries)
        };
        let conda = card
            .tools
            .first()
            .is_some_and(|tool| tool.tool == InstallTool::Conda);
        let needs_r_for_gsva = !python
            && conda
            && self.quick_local()
            && cfg!(all(target_os = "macos", target_arch = "aarch64"));
        let mut regular = Vec::new();
        let mut with_r = Vec::new();
        for pkg in missing {
            let use_r = matches!(
                pkg.explore.map(|pkg| &pkg.source),
                Some(QuickPackageSource::Github { .. })
            ) || needs_r_for_gsva && pkg.name == "GSVA"
                || conda && sandhill_proto::NOT_ON_CONDA.contains(&pkg.name);
            let list = if use_r { &mut with_r } else { &mut regular };
            list.push(pkg.install_name.to_owned());
        }
        let reason = if id == EXPLORE_TABLE {
            "Explore a Table needs these packages to make plots"
        } else {
            "Added packages for a kit from R and Python"
        };
        let changes = [(regular, None), (with_r, Some(InstallTool::R))]
            .into_iter()
            .filter(|(packages, _)| !packages.is_empty())
            .map(|(packages, tool)| PackageChange {
                action: PackageAction::Install,
                target: target.clone(),
                packages,
                tool,
                reason: reason.into(),
            })
            .collect();
        self.quick_select_panel(Panel::None);
        self.quick_request_packages(PackageRow::ReadyFor(id), libraries, changes, None);
    }

    pub(super) fn quick_start_card_job(&self, call: Call, title: String, notice: Option<String>) {
        let q = &self.ready;
        if q.busy_now() {
            return;
        }
        q.cards.job_card.set(q.cards.open_id());
        self.quick_start_install(call, Section::Cards, title, notice);
    }

    fn quick_ask_environment(&self, action: EnvAction) {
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
            q.cards.destination.set(None);
            q.reviewing
                .set(Some(QuickReview::Environment(Review::Planning)));
        });
        let id = q.plan_id.get();
        let pending = daemon.call::<EnvActionPlan>(Call::PlanEnvAction { action });
        let w = self.clone();
        lasting(async move {
            let result = pending.await;
            if w.ready.plan_id.get() == id {
                w.ready
                    .reviewing
                    .set(Some(QuickReview::Environment(result.into())));
            }
        });
    }

    pub(super) fn quick_more_action(&self, action: More) {
        let q = &self.ready;
        q.clear_review();
        batch(|| {
            q.python_form.set(None);
            q.cards.destination.set(None);
            q.cards.new_offers.set(matches!(action, More::New));
            q.cards.more_at.set(None);
        });
        match (action, q.cards.open_id()) {
            (More::New, _) => {}
            (More::Import, env) => self.quick_choose_import(env),
            (More::Duplicate, Some(env)) => {
                self.quick_choose_destination(Destination::Duplicate { env })
            }
            (More::Export, Some(env)) => self.quick_choose_export(env),
            (More::Delete, Some(env)) => self.quick_ask_environment(EnvAction::Delete { env }),
            (More::Terminal, Some(env)) => self.quick_open_terminal(env),
            (More::Undo, Some(env)) => self.quick_ask_environment(EnvAction::Undo { env }),
            _ => {}
        }
    }

    /// Open Terminal Here: the environment's settings from its device's
    /// daemon, then a Terminal window with them (through ssh for a server).
    fn quick_open_terminal(&self, env: String) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let server = (!self.quick_local()).then(|| self.ready.host.get_untracked());
        let state = self.ready.cards.clone();
        state.terminal_error.set(None);
        let vars =
            daemon.call::<Vec<(String, Option<String>)>>(Call::EnvActivation { env: env.clone() });
        lasting(async move {
            let opened = match vars.await {
                Ok(vars) => crate::daemon::runtime()
                    .spawn_blocking(move || terminal_here::open(server.as_deref(), &vars))
                    .await
                    .unwrap_or_else(|error| Err(format!("Terminal didn't open: {error}"))),
                Err(error) => Err(format!(
                    "Sandhill couldn't read this environment's settings: {error:#}"
                )),
            };
            if let Err(error) = opened {
                state.terminal_error.set(Some((env, error)));
            }
        });
    }

    /// Reinstall into the R's one changeable folder, or ask which folder.
    fn quick_reinstall_old(&self, env: String) {
        let q = &self.ready;
        if q.busy_now() {
            return;
        }
        let Some(libraries) = q.cards.list.with_untracked(|l| {
            l.as_ref()
                .and_then(|l| l.as_ref().ok())
                .and_then(|cards| cards.iter().find(|card| card.id == env))
                .map(writable_libraries)
        }) else {
            return;
        };
        if let [library] = libraries.as_slice() {
            let library = library.clone();
            self.quick_ask_environment(EnvAction::ReinstallFromOldR { env, library });
        } else {
            q.clear_review();
            q.confirm.set(Some(Confirm::Reinstall(env)));
        }
    }

    fn quick_choose_import(&self, env: Option<String>) {
        let plan_id = self.ready.plan_id.get();
        let choose = self.quick_choose_path("Choose a Package List", true, false);
        let w = self.clone();
        lasting(async move {
            let Some(file) = choose.await else { return };
            if w.ready.plan_id.get() != plan_id {
                return;
            }
            let yaml = Path::new(&file)
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("yml") || ext.eq_ignore_ascii_case("yaml")
                });
            if yaml {
                w.quick_choose_destination(Destination::Import { file });
            } else {
                w.quick_ask_environment(EnvAction::Import {
                    file,
                    env,
                    prefix: None,
                });
            }
        });
    }

    fn quick_choose_destination(&self, action: Destination) {
        let q = &self.ready;
        q.clear_review();
        batch(|| {
            q.python_form.set(None);
            q.cards.destination.set(None);
        });
        let plan_id = q.plan_id.get();
        let default = match &action {
            Destination::NewR => "r-environment".into(),
            Destination::Import { .. } => "imported-environment".into(),
            Destination::Duplicate { .. } => self
                .quick_card()
                .and_then(|card| {
                    Path::new(&card.folder)
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                })
                .map_or_else(|| "environment-copy".into(), |name| format!("{name}-copy")),
        };
        let choose = self.quick_choose_path("Choose Where the New Folder Goes", false, true);
        let w = self.clone();
        lasting(async move {
            let Some(parent) = choose.await else { return };
            let q = &w.ready;
            if q.plan_id.get() != plan_id {
                return;
            }
            batch(|| {
                q.cards.dest_name.set(default);
                q.cards
                    .destination
                    .set(Some(DestinationForm { action, parent }));
            });
        });
    }

    pub(super) fn quick_choose_r_destination(&self) {
        self.quick_choose_destination(Destination::NewR);
    }

    fn quick_choose_export(&self, env: String) {
        let Some(card) = self.quick_card() else {
            return;
        };
        let filename = if is_r(&card) {
            "r-packages.csv"
        } else if matches!(card.kind.as_str(), "own" | "conda") {
            "environment.yml"
        } else {
            "requirements.txt"
        };
        let plan_id = self.ready.plan_id.get();
        let w = self.clone();
        let ask = move |path: String| {
            if w.ready.plan_id.get() == plan_id {
                w.quick_ask_environment(EnvAction::Export { env, path });
            }
        };
        if !self.quick_local() {
            // A server's chooser picks the folder; the list keeps its usual name.
            let choose =
                self.quick_choose_path("Choose a Folder for the Package List", false, true);
            lasting(async move {
                if let Some(folder) = choose.await {
                    let path = Path::new(&folder)
                        .join(filename)
                        .to_string_lossy()
                        .into_owned();
                    ask(path);
                }
            });
            return;
        }
        let folder = self.quick_home().unwrap_or_else(|| card.folder.clone());
        let choose = file_dialog()
            .file_name(filename)
            .directory(folder)
            .save_file();
        lasting(async move {
            if let Ok(Some(path)) = choose.await {
                ask(path.to_string_lossy().into_owned());
            }
        });
    }
}

// ---- Drawing ---------------------------------------------------------------

pub(super) fn environment_cards(
    w: &Welcome,
    found: &QuickReadiness,
    busy: bool,
    own: bool,
) -> View {
    let q = &w.ready;
    let state = &q.cards;
    let open = state.open.get();
    let list = state.list.get();
    let cards = list.as_ref().and_then(|result| result.as_ref().ok());
    let new_offers = state.new_offers.get();
    let show_new = !new_offers && open.is_none() && cards.is_some();
    let mut head = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .px(px(look::PANE_PAD_X));
    if show_new {
        let w = w.clone();
        head = head.child(
            btn("New Environment…", Kind::Plain, !busy)
                .test_id("env-new-top")
                .on_press(move || w.quick_more_action(More::New)),
        );
    }
    if cards.is_some_and(Vec::is_empty) {
        let w = w.clone();
        head = head.child(
            btn(
                "Import…",
                Kind::Plain,
                !busy && q.reviewing.with(Option::is_none),
            )
            .test_id("env-import-empty")
            .on_press(move || w.quick_more_action(More::Import)),
        );
    }
    let mut content = view().gap(px(look::GAP_6));
    let job_card = state.job_card.get();
    if open.is_none() || job_card.as_deref() != open.as_ref().map(|card| card.id.as_str()) {
        content = content.child(install_in(w, Section::Cards));
    }
    if open.is_none() {
        if new_offers {
            content = content.child(new_environment(w, found, busy, own));
        }
        if let Some(panel) = card_confirmation(w, "the environment", busy) {
            content = content.child(boxed(vec![panel.into_element()]));
        }
    }
    content = match &list {
        None => content.child(boxed(vec![
            row("Looking for R and Python…", None).into_element(),
        ])),
        Some(Err(error)) => content.child(boxed(vec![
            row_d("Couldn't list environments", error.clone()).into_element(),
        ])),
        Some(Ok(cards)) if cards.is_empty() && found.python.bare.is_empty() => {
            content.child(boxed(vec![
                row_d(
                    "No environments found",
                    if own {
                        "Choose where R and Python come from above to set up Sandhill's folder."
                    } else {
                        "Set up R or add a Python environment to get started."
                    },
                )
                .into_element(),
            ]))
        }
        Some(Ok(cards)) => {
            for card in cards {
                content = content.child(environment_card(
                    w,
                    card,
                    card_title(card, cards),
                    found,
                    busy,
                    open.as_ref().filter(|o| o.id == card.id),
                ));
            }
            content
        }
    };
    if let Some(cards) = cards.filter(|_| !new_offers) {
        let p = wp();
        for env in found.python.bare.iter().filter(|env| {
            !cards
                .iter()
                .any(|card| !is_r(card) && card.folder == env.prefix)
        }) {
            let duplicate = found
                .python
                .bare
                .iter()
                .any(|other| other.prefix != env.prefix && other.name == env.name)
                || cards
                    .iter()
                    .any(|other| !is_r(other) && python_parts(other).1 == env.name);
            let title =
                python_title_parts(&env.python, if duplicate { &env.prefix } else { &env.name });
            let line = row(
                title,
                Some(detail("No kernel found").text_color(p.warn).into_element()),
            );
            content = content.child(
                boxed(vec![ipykernel_row(w, env, line, busy)])
                    .test_id(&format!("bare-python-{}", env.prefix)),
            );
        }
    }
    content.child(head.child(check_again(w)))
}

fn new_environment(w: &Welcome, found: &QuickReadiness, busy: bool, own: bool) -> View {
    let close = w.clone();
    let mut rows = vec![
        row(
            "New Environment",
            own.then(|| {
                detail(
                    "To see other environments on this page, choose Use what's on this computer above.",
                )
                .into_element()
            }),
        )
        .child(
            btn("Close", Kind::Plain, true)
                .test_id("env-close-new")
                .on_press(move || {
                    let q = &close.ready;
                    batch(|| {
                        q.cards.new_offers.set(false);
                        q.python_form.set(None);
                        q.cards.destination.set(None);
                    });
                    q.clear_review();
                }),
        )
        .into_element(),
    ];
    if own && let Some(folder) = &found.own {
        for (python, language, missing) in [
            (false, "R", folder.r.is_none()),
            (true, "Python", folder.python.is_none()),
        ] {
            if !missing {
                continue;
            }
            let w = w.clone();
            rows.push(
                row(format!("{language} in Sandhill's folder"), None)
                    .child(
                        btn("Set Up…", Kind::Plain, !busy)
                            .test_id(&format!("env-new-own-runtime-{}", usize::from(python)))
                            .on_press(move || w.quick_begin_own_kits(python, None)),
                    )
                    .into_element(),
            );
        }
    }
    rows.extend(r_offers(w, found, busy));
    rows.extend(python_rows(w, found, busy));
    boxed(rows)
}

fn environment_card(
    w: &Welcome,
    card: &EnvCard,
    title: String,
    found: &QuickReadiness,
    busy: bool,
    open: Option<&OpenCard>,
) -> View {
    let q = &w.ready;
    let p = wp();
    let blocked =
        busy || q.reviewing.with(Option::is_some) || q.cards.destination.with(Option::is_some);
    // What the card is to the guided analysis in Python: the pin's card,
    // or a person's own OmicVerse.
    let on = if is_r(card) {
        None
    } else {
        omicverse::on_card(w, card)
    };
    let pin_made = q
        .omicverse
        .answer(&q.host.get())
        .is_some_and(|a| a.pin.pinned.state != sandhill_proto::GuidedPythonPinState::NotMade);
    let (mut status, mut fix) = card_status(card, found);
    let mut warn = fix.is_some();
    if fix.is_none()
        && let Some((guided, problem, guided_fix)) =
            on.as_ref().and_then(|on| guided_status(on, pin_made))
    {
        (status, warn, fix) = (guided, problem, guided_fix);
    }
    let pin = matches!(on, Some(omicverse::OnCard::Pin(_)));
    let toggle = (w.clone(), card.id.clone());
    let mut status_line = detail(status);
    if warn {
        status_line = status_line.text_color(p.warn);
    }
    let mut head = row(title, Some(status_line.into_element()))
        .test_id(&format!("environment-{}", card.id))
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .on_press(move || toggle.0.quick_toggle_card(toggle.1.clone()));
    if let Some(fix) = fix {
        let (w, id) = (w.clone(), card.id.clone());
        head = head.child(
            btn(fix.label(), Kind::Plain, !blocked)
                .test_id(&format!("env-fix-{}", card.id))
                .on_press(move || w.quick_fix_card(&id, fix)),
        );
    }
    let (w2, id2) = (w.clone(), card.id.clone());
    head = head.child(
        view()
            .w(move || px(look::control_card()))
            .h(move || px(look::control_card()))
            .items_center()
            .justify_center()
            .rounded(px(look::CONTROL_RADIUS))
            .role(AccessibilityRole::Button)
            .label(if open.is_some() {
                "Close environment"
            } else {
                "Open environment"
            })
            .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
            .child(disclosure_icon(open.is_some()))
            .on_press(move || w2.quick_toggle_card(id2.clone())),
    );
    let mut rows = vec![head.into_element()];
    if let Some(open) = open {
        let guided = on.as_ref().and_then(omicverse::OnCard::guided);
        rows.push(ready_for(w, card, open, found, blocked, guided));
        if pin {
            rows.push(
                omicverse::quiet_line(omicverse::PINNED_LINE, "omicverse-pinned").into_element(),
            );
            // The optional scCODA add-on, offered on the pin Sandhill made.
            if let Some(omicverse::OnCard::Pin(answer)) = &on {
                rows.extend(
                    omicverse::sccoda_row(w, &answer.pinned, blocked)
                        .map(IntoElement::into_element),
                );
            }
        }
        rows.extend(pubomixr_row(w, card, found, blocked).map(IntoElement::into_element));
        rows.extend(omicverse_privacy_row(card, found).map(IntoElement::into_element));
        if matches!(on, Some(omicverse::OnCard::Own(..))) {
            rows.push(omicverse::quiet_line(omicverse::OWN_LINE, "omicverse-own").into_element());
        }
        rows.push(card_actions(w, card, open, blocked, pin));
        rows.push(card_details(w, card, open, blocked).into_element());
        if let Some(upgrade) = card.upgraded_from.as_ref().filter(|up| up.packages > 0) {
            rows.extend(upgrade_rows(w, card, upgrade));
        }
        if let Some(QuickReview::Kernel(plan)) = q.reviewing.get() {
            rows.push(kernel_review(w, card, &plan, busy));
        }
        if let Some(env) = found
            .python
            .bare
            .iter()
            .find(|env| env.prefix == card.folder)
        {
            rows.extend(ipykernel_review(w, env, busy));
        }
    }
    if let Some((_, error)) = q
        .cards
        .terminal_error
        .get()
        .filter(|(env, _)| *env == card.id)
    {
        rows.push(row_d("Terminal didn't open", error).into_element());
    }
    if let Some(open) = open {
        if q.cards.job_card.get().as_deref() == Some(card.id.as_str()) {
            rows.extend(install_in(w, Section::Cards));
        }
        rows.extend(card_confirmation(w, &card.name, busy).map(IntoElement::into_element));
        if q.cards.new_offers.get() {
            rows.push(
                card_body()
                    .child(new_environment(
                        w,
                        found,
                        busy,
                        found.prefs.mode == Some(EnvMode::Own),
                    ))
                    .into_element(),
            );
        } else {
            let panel = match open.panel {
                Panel::None => None,
                Panel::Add => Some(add_packages(w, card, found.prefs.mode, blocked)),
                Panel::Updates => Some(env_updates(w, card, blocked)),
                Panel::Check => Some(match &on {
                    Some(omicverse::OnCard::Pin(answer)) => {
                        omicverse::pin_check(w, answer, blocked)
                    }
                    _ => env_check(w, card, blocked),
                }),
                Panel::Kits => Some(env_kits(w, card, open, blocked)),
            };
            rows.extend(panel.map(IntoElement::into_element));
        }
    }
    boxed(rows).test_id(&format!("env-card-{}", card.id))
}

fn ready_for(
    w: &Welcome,
    card: &EnvCard,
    open: &OpenCard,
    found: &QuickReadiness,
    busy: bool,
    guided: Option<omicverse::Guided>,
) -> AnyElement {
    let p = wp();
    let mut body = card_body().child(section_title("Ready for"));
    // The guided analysis in Python first (drawn as "Made" and "Your own").
    if let Some(guided) = guided {
        let id = omicverse::GUIDED_ID;
        let expanded = open.ready_open.contains(id) != guided.open;
        let cards = w.ready.cards.clone();
        body = body.child(omicverse::guided_row(
            &guided,
            expanded,
            move || {
                cards.edit_open(|o| {
                    if !o.ready_open.remove(id) {
                        o.ready_open.insert(id);
                    }
                })
            },
            w.ready.omicverse.card_all,
        ));
    }
    for (id, title, ready) in ready_tasks(card, found) {
        let expanded = open.ready_open.contains(id);
        let packages = (!ready || expanded).then(|| ready_packages(card, found, id));
        let can_add = packages
            .as_ref()
            .is_some_and(|packages| packages.iter().any(|pkg| pkg.installed() == Some(false)));
        let needs_quarto =
            !ready && id == "plots" && is_r(card) && !card.kits.iter().any(|id| id == "plots");
        let cards = w.ready.cards.clone();
        let mut line = view()
            .flex_row()
            .items_center()
            .w_full()
            .min_h(move || px(look::row()))
            .gap(px(look::GAP_6))
            .test_id(&format!("ready-for-{id}"))
            .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
            .on_press(move || {
                cards.edit_open(|o| {
                    if !o.ready_open.remove(id) {
                        o.ready_open.insert(id);
                    }
                })
            });
        if ready {
            line = line.child(icon("step.done", look::icon, p.ok));
        }
        line = line.child(text(title).flex_1().min_w(px(0.0)));
        if !ready && (can_add || needs_quarto) {
            let separate_quarto = needs_quarto && !can_add && card.kind != "own";
            let w = w.clone();
            line = line.child(
                btn("Add…", Kind::Plain, !busy)
                    .test_id(&format!("env-ready-add-{id}"))
                    .on_press(move || {
                        if separate_quarto {
                            drop(open_url("https://quarto.org/"));
                        } else {
                            w.quick_add_ready(id, None);
                        }
                    }),
            );
        }
        line = line.child(disclosure_icon(expanded));
        body = body.child(line);
        if expanded && let Some(packages) = packages {
            let mut list = view()
                .pl(px(look::GAP_12))
                .gap(px(look::GAP_2))
                .test_id(&format!("{id}-packages"));
            if id == "plots" && is_r(card) && card.kind != "own" {
                list = list.child(detail(QUARTO_NOTE));
            }
            for (ix, pkg) in packages.iter().enumerate() {
                let optional = pkg.installed() == Some(false)
                    && pkg.explore.is_some_and(|pkg| {
                        matches!(
                            pkg.tool,
                            QuickTool::MoreEnrichment | QuickTool::MoreSingleCell
                        ) || pkg.tool == QuickTool::Symbols && pkg.name.starts_with("org.")
                    });
                let mut item = view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_8))
                    .child(label(
                        pkg.name.to_owned(),
                        Some(detail(package_detail(pkg, card, found)).into_element()),
                    ));
                if optional {
                    let (w, name) = (w.clone(), pkg.name.to_owned());
                    item = item.child(
                        btn("Install…", Kind::Plain, !busy)
                            .test_id(&format!("env-ready-package-add-{ix}"))
                            .on_press(move || w.quick_add_ready(id, Some(&name))),
                    );
                }
                list = list.child(item);
            }
            body = body.child(list);
        }
        body = body.child(package_panel(w, &PackageRow::ReadyFor(id)));
    }
    body.into_element()
}

/// PubOmixR, for the R that Explore and the agents' R plots use (Juanjose,
/// 2026-11-26; `docs/design/plot-style-plan.md`): Install PubOmixR while it
/// is missing, its version and Update to the pinned one while it is older,
/// its version once ready; nothing when the check wasn't available (an
/// older background program). Install and Update go through the package
/// confirmation for this R and its library; nothing changes without the
/// user's press there. After an update, R that was running keeps the old
/// copy until it starts again, so the row says to restart it.
fn pubomixr_row(w: &Welcome, card: &EnvCard, found: &QuickReadiness, busy: bool) -> Option<View> {
    if !uses_explore(card, found) {
        return None;
    }
    let status = found.r.as_ref()?.pubomixr.clone()?;
    let from = w.ready.cards.pubomixr_from.get();
    let (w, card) = (w.clone(), card.clone());
    let running = r_running(&w);
    Some(pubomixr_view(
        &status,
        from.filter(|_| running),
        busy,
        move |action, from| w.quick_pubomixr(&card, action, from),
    ))
}

/// [`pubomixr_row`]'s row for `status`; `restart_from`, the version an
/// update just replaced while R runs; `press` asks for the change.
fn pubomixr_view(
    status: &sandhill_proto::PubOmixRStatus,
    restart_from: Option<String>,
    busy: bool,
    press: impl Fn(PackageAction, Option<String>) + 'static,
) -> View {
    use sandhill_proto::PubOmixRStatus;
    let pinned = sandhill_daemon::quick::setup::PUBOMIXR_VERSION;
    let about =
        "Sandhill's plots, and the R plots agents make, take their theme and colours from it.";
    let (title, action) = match status {
        PubOmixRStatus::Missing => (
            "PubOmixR isn't installed".to_owned(),
            Some((PackageAction::Install, "Install PubOmixR".to_owned(), None)),
        ),
        PubOmixRStatus::Older { version } => (
            format!("PubOmixR {version} installed"),
            Some((
                PackageAction::Update,
                format!("Update to {pinned}"),
                Some(version.clone()),
            )),
        ),
        PubOmixRStatus::Ready { version } => (format!("PubOmixR {version} installed"), None),
    };
    // Restart R: an update just put the new copy in, and R that was
    // running may still have the old one loaded.
    let under = match (status, restart_from) {
        (PubOmixRStatus::Ready { version }, Some(old)) => format!(
            "Restart R in your open projects to use PubOmixR {version}: R that was running still has {old} loaded."
        ),
        _ => about.to_owned(),
    };
    let mut line = row(title, Some(detail(under).into_element())).test_id("env-pubomixr");
    if let Some((action, label, from)) = action {
        line = line.child(
            btn(&label, Kind::Plain, !busy)
                .test_id("env-pubomixr-go")
                .on_press(move || press(action, from.clone())),
        );
    }
    line
}

/// OmicVerse privacy on a Python card (Juanjose, 2026-11-26;
/// `docs/decisions/editor-and-kernels.md`, "Kernels and the Console"): the
/// decision's words for its kernel's state, from
/// `QuickReadiness.python.omicverse_privacy`; nothing without a kernel,
/// without an entry (an absent entry carries no assurance) or without
/// OmicVerse.
fn omicverse_privacy_row(card: &EnvCard, found: &QuickReadiness) -> Option<View> {
    if is_r(card) {
        return None;
    }
    let state = found
        .python
        .omicverse_privacy
        .get(card.kernel.as_deref()?)?;
    omicverse_privacy_view(*state, &card.name)
}

/// The words for an OmicVerse privacy `state`; `kernel`, the kernel's name.
fn omicverse_privacy_words(state: OmicversePrivacy, kernel: &str) -> Option<String> {
    Some(match state {
        OmicversePrivacy::Reviewed => "Sandhill sets up a block for OmicVerse’s known location \
             lookup and usage report in every Python session it starts."
            .to_owned(),
        OmicversePrivacy::NotReviewed => "Sandhill sets up a block for the known OmicVerse usage \
             report, but this version has not been reviewed for other reporting."
            .to_owned(),
        OmicversePrivacy::ProtectionNotConfirmed => format!(
            "Protection not confirmed for this kernel ({kernel}): its launcher may drop \
             Sandhill’s OmicVerse block."
        ),
        OmicversePrivacy::NotInstalled => return None,
    })
}

/// [`omicverse_privacy_row`]'s quiet line for `state`, with no button.
fn omicverse_privacy_view(state: OmicversePrivacy, kernel: &str) -> Option<View> {
    let words = omicverse_privacy_words(state, kernel)?;
    Some(
        view()
            .flex_row()
            .items_center()
            .w_full()
            .min_h(move || px(look::row()))
            .px(px(look::PANE_PAD_X))
            .py(px(look::PANE_PAD_Y))
            .test_id("env-omicverse-privacy")
            .child(detail(words).flex_1().min_w(px(0.0))),
    )
}

/// An R session runs on the device shown (it may have PubOmixR loaded).
fn r_running(w: &Welcome) -> bool {
    let (w, host) = (w.clone(), w.ready.host.get());
    let running = move |m: Machine| {
        m.sessions.iter().any(|s| {
            s.status != sandhill_proto::SessionStatus::Ended && s.language.eq_ignore_ascii_case("r")
        })
    };
    // The answer alone, so that the page isn't drawn again for the rest.
    computed(move || w.machine(&host).is_some_and(running)).get()
}

fn card_details(w: &Welcome, card: &EnvCard, open: &OpenCard, busy: bool) -> View {
    let p = wp();
    let cards = w.ready.cards.clone();
    let head = row("Details", None)
        .test_id("env-details-toggle")
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .on_press(move || cards.edit_open(|o| o.details = !o.details))
        .child(disclosure_icon(open.details));
    let body = view().test_id("env-details").child(head);
    if !open.details {
        return body;
    }
    let mut kernel = view()
        .flex_row()
        .items_center()
        .w_full()
        .gap(px(look::GAP_12))
        .child(label(
            "Kernel",
            Some(detail(card.kernel.as_deref().unwrap_or("No kernel found")).into_element()),
        ));
    if is_r(card) && card.kernel.is_none() {
        let (w, id) = (w.clone(), card.id.clone());
        kernel = kernel.child(
            btn(CardFix::Irkernel.label(), Kind::Plain, !busy)
                .test_id("env-install-irkernel")
                .on_press(move || w.quick_fix_card(&id, CardFix::Irkernel)),
        );
    }
    let mut details = card_body().child(kernel);
    // Finder shows this Mac's folders only.
    let local = w.ready.host.get() == sandhill_link::LOCAL;
    let reveal = |folder: String| {
        btn("Show in Finder", Kind::Plain, true).on_press(move || {
            drop(reveal_path(std::path::PathBuf::from(&folder)));
        })
    };
    if is_r(card) {
        details = details.child(section_title("Where R keeps packages"));
        if card.libraries.is_empty() {
            details = details.child(detail("No package folders found."));
        }
        for lib in &card.libraries {
            details = details.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .child(
                        detail(format!(
                            "{} · {} packages{}",
                            lib.path,
                            lib.packages,
                            if lib.writable { "" } else { ", read only" }
                        ))
                        .flex_1()
                        .min_w(px(0.0)),
                    )
                    .child(local.then(|| reveal(lib.path.clone()))),
            );
        }
    }
    let size = if card.size_mb == 0 {
        "Less than 1 MB".into()
    } else {
        format!("{} MB", card.size_mb)
    };
    body.child(
        details.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(
                    detail(format!("{size} · {}", card.folder))
                        .flex_1()
                        .min_w(px(0.0)),
                )
                .child(local.then(|| reveal(card.folder.clone()))),
        ),
    )
}

/// A menu item of words only (Kit's `PopupMenuItem`).
fn menu_word(name: &str, act: impl Fn() + 'static) -> View {
    let p = wp();
    view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::row()))
        .px(px(look::GAP_8))
        .rounded(px(look::CONTROL_RADIUS))
        .role(AccessibilityRole::Menuitem)
        .label(name.to_string())
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .active(|s| s.opacity(0.8))
        .on_press(act)
        .child(text(name.to_string()))
}

fn card_actions(w: &Welcome, card: &EnvCard, open: &OpenCard, busy: bool, pin: bool) -> AnyElement {
    let q = &w.ready;
    let new_offers = q.cards.new_offers.get();
    let undo = undo_label(card.undo.as_ref());
    let mut buttons = view().flex_row().flex_wrap().gap(px(look::GAP_6));
    for (panel, name, id) in [
        (Panel::Add, "Add Packages…", "env-add"),
        (Panel::Updates, "Updates", "env-updates"),
    ] {
        let chosen = !new_offers
            && (open.panel == panel || panel == Panel::Add && open.panel == Panel::Kits);
        let w = w.clone();
        buttons = buttons.child(
            btn(
                name,
                if chosen { Kind::Primary } else { Kind::Plain },
                !busy,
            )
            .test_id(id)
            .on_press(move || w.quick_select_panel(panel)),
        );
    }
    let (check_w, env) = (w.clone(), card.id.clone());
    buttons = buttons.child(
        btn(
            "Check and Repair",
            if open.panel == Panel::Check && !new_offers {
                Kind::Primary
            } else {
                Kind::Plain
            },
            !busy,
        )
        .test_id("env-check")
        .on_press(move || {
            if pin {
                check_w.quick_check_pin();
            } else {
                check_w.quick_select_panel(Panel::Check);
                check_w.quick_ask_environment(EnvAction::Check { env: env.clone() });
            }
        }),
    );
    let more_at = q.cards.more_at;
    buttons = buttons.child(
        btn("More", Kind::Plain, !busy)
            .test_id("env-more")
            .on_press(move |e: &PressEvent| more_at.set(Some(e.page_position))),
    );
    // More's menu, under where it was pressed.
    let menu_w = w.clone();
    let menu = dynamic(move || {
        let at = menu_w.ready.cards.more_at.get()?;
        let mut items = Vec::new();
        let mut actions: Vec<(More, String)> = [
            (More::New, "New Environment…"),
            (More::Duplicate, "Duplicate…"),
            (More::Export, "Export…"),
            (More::Import, "Import…"),
            (More::Delete, "Delete…"),
        ]
        .into_iter()
        .map(|(action, name)| (action, name.to_string()))
        .collect();
        if let Some(undo) = &undo {
            actions.push((More::Undo, undo.clone()));
        }
        for (action, name) in actions {
            let w = menu_w.clone();
            items.push(menu_word(&name, move || w.quick_more_action(action)));
        }
        items.push(widgets::menu_separator());
        let w = menu_w.clone();
        items.push(
            menu_word("Open Terminal Here", move || {
                w.quick_more_action(More::Terminal)
            })
            .tip("Optional. Opens a Terminal window set up for this environment, for typing commands yourself."),
        );
        let close = menu_w.ready.cards.more_at;
        Some(widgets::popup_menu(at, items, move || close.set(None)))
    });
    card_body().child(buttons).child(menu).into_element()
}

fn card_confirmation(w: &Welcome, name: &str, busy: bool) -> Option<View> {
    if let Some(QuickReview::Environment(plan)) = w.ready.reviewing.get() {
        return Some(reviews::environment(&plan, name, &w.quick_actions()));
    }
    if let Some(plan) = package_panel(w, &PackageRow::Card) {
        return Some(plan);
    }
    destination_form(w, false, busy)
}

/// Names the new folder of a new R, a duplicate or an import.
pub(super) fn destination_form(w: &Welcome, new_r: bool, busy: bool) -> Option<View> {
    let state = &w.ready.cards;
    let form = state.destination.get()?;
    if matches!(&form.action, Destination::NewR) != new_r {
        return None;
    }
    let button = match form.action {
        Destination::NewR => "Create…",
        Destination::Duplicate { .. } => "Duplicate…",
        Destination::Import { .. } => "Import…",
    };
    let field = widgets::field(state.dest_name, "")
        .auto_focus(true)
        .test_id("env-destination-name");
    // What follows the typed name, so the field keeps the keyboard.
    let (names, parent) = (state.dest_name, form.parent.clone());
    let path = dynamic(move || {
        let name = names.get();
        detail(
            Path::new(&parent)
                .join(name.trim())
                .to_string_lossy()
                .into_owned(),
        )
    });
    let (go_w, cancel) = (w.clone(), state.destination);
    let buttons = dynamic(move || {
        let name = names.get();
        let name = name.trim().to_owned();
        let valid = !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\']);
        let prefix = Path::new(&form.parent)
            .join(&name)
            .to_string_lossy()
            .into_owned();
        let action = form.action.clone();
        let w = go_w.clone();
        view()
            .flex_row()
            .justify_end()
            .gap(px(look::GAP_6))
            .child(
                btn("Cancel", Kind::Plain, true)
                    .test_id("env-destination-cancel")
                    .on_press(move || cancel.set(None)),
            )
            .child(
                btn(button, Kind::Primary, !busy && valid)
                    .test_id("env-destination-plan")
                    .on_press(move || {
                        let prefix = prefix.clone();
                        match &action {
                            Destination::NewR => {
                                w.ready.cards.destination.set(None);
                                w.quick_plan_runtime(
                                    RuntimeRow::CondaR,
                                    sandhill_proto::NewRuntime::RConda { prefix },
                                );
                            }
                            Destination::Duplicate { env } => {
                                w.quick_ask_environment(EnvAction::Duplicate {
                                    env: env.clone(),
                                    prefix,
                                })
                            }
                            Destination::Import { file } => {
                                w.quick_ask_environment(EnvAction::Import {
                                    file: file.clone(),
                                    env: None,
                                    prefix: Some(prefix),
                                })
                            }
                        }
                    }),
            )
    });
    Some(
        card_body()
            .child(section_title("Name the new folder"))
            .child(field)
            .child(path)
            .child(buttons),
    )
}

fn add_packages(w: &Welcome, card: &EnvCard, mode: Option<EnvMode>, busy: bool) -> View {
    let state = w.ready.cards.clone();
    let own = card.kind == "own" && mode == Some(EnvMode::Own);
    let python = !is_r(card);
    let query = state.query;
    let search_w = w.clone();
    let field = widgets::field(query, "Search for a package")
        .on_change(move |t: &str| {
            query.set(t.to_string());
            search_w.quick_search_cards();
        })
        .test_id("env-package-search");
    let (file_w, kits_w) = (w.clone(), w.clone());
    let body = card_body()
        .child(field)
        .child(detail(if python {
            "Search by package name, or enter the full path to a downloaded package."
        } else {
            "Search by package name, enter a GitHub owner/repo, or enter the full path to a downloaded package."
        }))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(look::GAP_6))
                .child(
                    btn("Choose a File…", Kind::Plain, !busy)
                        .test_id("env-package-file")
                        .on_press(move || file_w.quick_install_package_file()),
                )
                .child(
                    btn("Add Kits…", Kind::Plain, !busy)
                        .test_id("env-package-kits")
                        .on_press(move || {
                            if own {
                                kits_w.quick_begin_own_kits(python, None)
                            } else {
                                kits_w.quick_select_panel(Panel::Kits)
                            }
                        }),
                ),
        );
    // The picks and results follow the search, below the field.
    let results_w = w.clone();
    let results = dynamic(move || {
        let p = wp();
        let state = &results_w.ready.cards;
        let picked = state.picked.get();
        let mut out = view().gap(px(look::GAP_6));
        if !picked.is_empty() {
            let (clear, install) = (state.picked, results_w.clone());
            out = out.child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .child(
                        detail(format!(
                            "Selected: {}",
                            picked
                                .iter()
                                .map(|hit| hit.name.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ))
                        .flex_1()
                        .min_w(px(0.0)),
                    )
                    .child(
                        btn("Clear Selection", Kind::Plain, !busy)
                            .test_id("env-clear-hits")
                            .on_press(move || clear.set(Vec::new())),
                    )
                    .child(
                        btn("Install…", Kind::Primary, !busy)
                            .test_id("env-install-hits")
                            .on_press(move || install.quick_install_selected_hits()),
                    ),
            );
        }
        let typed = !state.query.get().trim().is_empty();
        match state.hits.get() {
            None if typed => out = out.child(detail("Searching…")),
            None => {}
            Some(Err(error)) => {
                out = out.child(detail(format!("Couldn't search: {error}")).text_color(p.err))
            }
            Some(Ok(hits)) if hits.is_empty() => out = out.child(detail("No packages found.")),
            Some(Ok(hits)) => {
                let mut list = view().w_full();
                for (ix, hit) in hits.iter().enumerate() {
                    let checked = picked
                        .iter()
                        .any(|x| x.name == hit.name && x.tool == hit.tool);
                    let meta = [
                        hit.version.as_deref(),
                        Some(hit.source.as_str()),
                        hit.installed.as_ref().map(|_| "installed"),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" · ");
                    let (sel, hit_c) = (state.picked, hit.clone());
                    let tick = widgets::enabled(
                        widgets::checkbox(checked, &hit.name, move |on| {
                            sel.update(|s| {
                                s.retain(|x| x.name != hit_c.name);
                                if on {
                                    s.push(hit_c.clone());
                                }
                            })
                        })
                        .test_id(&format!("env-package-hit-{ix}")),
                        !busy,
                    );
                    let mut item = view()
                        .border_t(px(look::HAIRLINE))
                        .border_t_color(p.line)
                        .py(px(look::GAP_6))
                        .pr(px(look::GAP_8))
                        .min_w(px(0.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(look::GAP_8))
                                .child(tick)
                                .child(detail(meta)),
                        );
                    if !hit.title.is_empty() {
                        item = item.child(
                            detail(hit.title.clone())
                                .number_of_lines(1)
                                .text_overflow(nsh_core::EllipsizeMode::Tail),
                        );
                    }
                    list = list.child(item);
                }
                out = out.child(package_list().child(list));
            }
        }
        out
    });
    body.child(results)
}

fn env_kits(w: &Welcome, card: &EnvCard, open: &OpenCard, busy: bool) -> View {
    let p = wp();
    let r = is_r(card);
    let conda = card
        .tools
        .first()
        .is_some_and(|tool| tool.tool == InstallTool::Conda);
    let mut body = card_body()
        .child(section_title("Add Kits"))
        .child(detail("Core packages are included with every kit."));
    for kit in KITS.iter() {
        let packages = package_names_for_kit(kit, r, conda).collect::<Vec<_>>();
        if packages.is_empty() {
            continue;
        }
        if card.kits.iter().any(|id| id == kit.id) {
            body = body.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(look::GAP_6))
                    .child(icon("step.done", look::icon, p.ok))
                    .child(text(kit.label)),
            );
            continue;
        }
        let cards = w.ready.cards.clone();
        let id = kit.id;
        let tick = widgets::enabled(
            widgets::checkbox(open.kits.contains(kit.id), kit.label, move |on| {
                cards.edit_open(|o| {
                    if on {
                        o.kits.insert(id);
                    } else {
                        o.kits.remove(id);
                    }
                })
            })
            .test_id(&format!("env-kit-{id}")),
            !busy,
        );
        body = body.child(environment::kit_choice(
            tick,
            kit.about,
            packages.join(", "),
            environment::kit_line(kit),
        ));
    }
    if r && open.kits.contains("plots") {
        body = body.child(detail(QUARTO_NOTE));
    }
    let (back, go) = (w.clone(), w.clone());
    body.child(
        view()
            .flex_row()
            .justify_end()
            .gap(px(look::GAP_6))
            .child(
                btn("Back", Kind::Plain, !busy)
                    .test_id("env-kits-back")
                    .on_press(move || back.quick_select_panel(Panel::Add)),
            )
            .child(
                btn("Add Kits…", Kind::Primary, !busy && !open.kits.is_empty())
                    .test_id("env-kits-review")
                    .on_press(move || go.quick_install_selected_kits()),
            ),
    )
}

fn env_updates(w: &Welcome, card: &EnvCard, busy: bool) -> View {
    let p = wp();
    let body = card_body();
    let updates = w.ready.cards.updates.get();
    let refresh_w = w.clone();
    let refresh = btn("Check Again", Kind::Plain, !busy && updates.is_some())
        .test_id("env-recheck-updates")
        .on_press(move || refresh_w.quick_load_updates());
    let updates = match updates {
        None => return body.child(detail("Checking for updates…")),
        Some(Err(error)) => {
            return body
                .child(detail(format!("Couldn't check for updates: {error}")).text_color(p.err))
                .child(view().flex_row().child(refresh));
        }
        Some(Ok(updates)) if updates.is_empty() => {
            return body
                .child(detail("No updates found."))
                .child(view().flex_row().child(refresh));
        }
        Some(Ok(updates)) => updates,
    };
    let mut libraries = updates
        .iter()
        .map(|update| update.library.as_str())
        .collect::<Vec<_>>();
    libraries.sort_unstable();
    libraries.dedup();
    let mut list = view().w_full();
    for library in libraries {
        if is_r(card) {
            list = list.child(
                detail(library.to_owned())
                    .py(px(look::GAP_4))
                    .font_weight(FontWeight::SEMIBOLD),
            );
        }
        for (ix, update) in updates
            .iter()
            .enumerate()
            .filter(|(_, update)| update.library == library)
        {
            let about = if update.source == "GitHub" {
                format!(
                    "{} · Update to Sandhill's version from GitHub",
                    update.installed
                )
            } else if update.source.is_empty() {
                format!("{} to {}", update.installed, update.available)
            } else {
                format!(
                    "{} to {} · {}",
                    update.installed, update.available, update.source
                )
            };
            let w = w.clone();
            list = list.child(
                row_d(update.name.clone(), about)
                    .flex_shrink_0()
                    .border_t(px(look::HAIRLINE))
                    .border_t_color(p.line)
                    .pl(px(0.0))
                    .pr(px(look::GAP_8))
                    .child(
                        btn("Update…", Kind::Plain, !busy)
                            .test_id(&format!("env-update-one-{ix}"))
                            .on_press(move || w.quick_plan_updates(Some(ix))),
                    ),
            );
        }
    }
    let all = w.clone();
    body.child(
        view()
            .flex_row()
            .flex_wrap()
            .gap(px(look::GAP_6))
            .child(refresh)
            .child(
                btn("Update All…", Kind::Primary, !busy)
                    .test_id("env-update-all")
                    .on_press(move || all.quick_plan_updates(None)),
            ),
    )
    .child(package_list().child(list))
}

fn env_check(w: &Welcome, card: &EnvCard, busy: bool) -> View {
    let p = wp();
    let body = card_body();
    let Some(check) = &card.check else {
        return body.child(detail("No check results yet."));
    };
    let mut problems = view().w_full();
    for (ix, problem) in check.problems.iter().enumerate() {
        let mut line = row_d(problem.package.clone(), problem.reason.clone())
            .flex_shrink_0()
            .pl(px(0.0))
            .pr(px(look::GAP_8))
            .border_t(px(look::HAIRLINE))
            .border_t_color(p.line);
        if let Some(change) = problem.fix.clone() {
            let libraries = if change.action == PackageAction::Install {
                writable_libraries(card)
            } else {
                Vec::new()
            };
            let w = w.clone();
            line = line.child(
                btn("Repair…", Kind::Plain, !busy)
                    .test_id(&format!("env-repair-{ix}"))
                    .on_press(move || {
                        w.quick_request_packages(
                            PackageRow::Card,
                            libraries.clone(),
                            vec![change.clone()],
                            None,
                        )
                    }),
            );
        }
        problems = problems.child(line);
    }
    let kernel_line = match &check.kernel {
        Some(reason) => format!("The kernel didn't start: {reason}"),
        None if card.kernel.is_some() => "The kernel started.".into(),
        None => "There was no kernel to start.".into(),
    };
    let mut kernel = detail(kernel_line);
    if check.kernel.is_some() {
        kernel = kernel.text_color(p.err);
    }
    body.child(detail(format!(
        "Checked {} packages on {}.",
        check.checked, check.date
    )))
    .child(kernel)
    .child(
        check
            .problems
            .is_empty()
            .then(|| detail("No package problems found.")),
    )
    .child((!check.problems.is_empty()).then(|| package_list().child(problems)))
}

/// Details of the earlier R and, if asked, the choice of a destination.
fn upgrade_rows(w: &Welcome, card: &EnvCard, upgrade: &RUpgrade) -> Vec<AnyElement> {
    let count = if upgrade.packages == 1 {
        format!("1 package from R {} isn't", upgrade.version)
    } else {
        format!(
            "{} packages from R {} aren't",
            upgrade.packages, upgrade.version
        )
    };
    let about = view()
        .gap(px(look::GAP_2))
        .child(detail(format!("{count} installed for this R.")))
        .child((!upgrade.libraries.is_empty()).then(|| {
            detail(format!(
                "Found in {}. Sandhill only reads them there.",
                upgrade.libraries.join(", ")
            ))
        }));
    let asking = w.ready.confirm.get() == Some(Confirm::Reinstall(card.id.clone()));
    let mut rows = vec![
        row(
            format!("R was upgraded from {}.", upgrade.version),
            Some(about.into_element()),
        )
        .into_element(),
    ];
    if asking {
        let libraries = writable_libraries(card);
        let question = if libraries.is_empty() {
            "This R has no package folder Sandhill can install into."
        } else {
            "Reinstall them into which folder?"
        };
        let mut body = card_body().child(section_title(question));
        for (ix, library) in libraries.into_iter().enumerate() {
            let (w, env) = (w.clone(), card.id.clone());
            body = body.child(
                view().flex_row().child(
                    btn(&library, Kind::Plain, true)
                        .test_id(&format!("env-reinstall-folder-{ix}"))
                        .on_press(move || {
                            w.quick_ask_environment(EnvAction::ReinstallFromOldR {
                                env: env.clone(),
                                library: library.clone(),
                            })
                        }),
                ),
            );
        }
        let cancel = w.ready.confirm;
        body = body.child(
            view()
                .flex_row()
                .justify_end()
                .child(btn("Cancel", Kind::Plain, true).on_press(move || cancel.set(None))),
        );
        rows.push(body.into_element());
    }
    rows
}

#[cfg(test)]
mod tests {
    use sandhill_proto::{
        EnvCard, EnvKitPackage, InstallTarget, InstallTool, PackageUpdate, QuickPackage,
        QuickPackageSource, QuickReadiness, QuickTool, RUpgrade, UndoInfo,
    };

    use super::{
        CardFix, EXPLORE_TABLE, card_status, card_title, ready_packages, ready_tasks, undo_label,
        update_changes,
    };

    fn environment(language: &str) -> EnvCard {
        serde_json::from_value(serde_json::json!({
            "id": "test", "language": language, "name": "Test",
            "kind": "conda", "program": "/test/bin/runtime", "folder": "/test",
            "status": "Ready", "kernel": "test", "tools": [
                {"tool": "conda", "path": "/test/bin/conda"},
                {"tool": "pip", "path": "/test/bin/python"}
            ]
        }))
        .unwrap()
    }

    fn readiness(card: &EnvCard) -> QuickReadiness {
        serde_json::from_value(serde_json::json!({
            "r": (card.language == "r").then(|| serde_json::json!({
                "path": card.program, "version": "4.6.2", "new_enough": true,
            })),
            "packages": [],
        }))
        .unwrap()
    }

    fn explore_package(name: &str, tool: QuickTool, installed: bool) -> QuickPackage {
        QuickPackage {
            name: name.into(),
            tool,
            source: QuickPackageSource::Cran,
            version: installed.then(|| "1".into()),
            library: installed.then(|| "/test/library".into()),
            by_sandhill: false,
        }
    }

    #[test]
    fn a_ready_card_has_no_fix_button() {
        let mut r = environment("r");
        let found = readiness(&r);
        r.kits = ["bulk", "singlecell-r", "plots", "pathways"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            card_status(&r, &found),
            ("Ready for Explore a Table and 4 kits".into(), None)
        );
        let python = environment("python");
        assert_eq!(
            card_status(&python, &readiness(&python)),
            ("Ready for notebooks".into(), None)
        );
    }

    #[test]
    fn each_card_problem_has_one_fix() {
        let mut r = environment("r");
        let mut found = readiness(&r);
        found
            .packages
            .push(explore_package("ggplot2", QuickTool::Plot, false));
        assert_eq!(
            card_status(&r, &found),
            (
                "1 package missing for Explore a Table".into(),
                Some(CardFix::ExplorePackages)
            )
        );
        assert_eq!(CardFix::ExplorePackages.label(), "Install…");
        r.needs_repair.push("ggplot2".into());
        assert_eq!(card_status(&r, &found).1, Some(CardFix::Repair));
        assert_eq!(CardFix::Repair.label(), "Repair…");
        r.needs_repair.clear();
        r.upgraded_from = Some(RUpgrade {
            version: "4.5".into(),
            libraries: Vec::new(),
            packages: 1,
        });
        assert_eq!(card_status(&r, &found).1, Some(CardFix::Reinstall));
        assert_eq!(CardFix::Reinstall.label(), "Reinstall Packages…");
        r.upgraded_from = None;
        found.packages[0].version = Some("1".into());
        r.kernel = None;
        assert_eq!(card_status(&r, &found).1, Some(CardFix::Irkernel));
        assert_eq!(CardFix::Irkernel.label(), "Install IRkernel…");
        found.r.as_mut().unwrap().new_enough = false;
        assert_eq!(card_status(&r, &found).1, Some(CardFix::NewR));
        let mut python = environment("python");
        python.kernel = None;
        assert_eq!(
            card_status(&python, &readiness(&python)).1,
            Some(CardFix::Ipykernel)
        );
        assert_eq!(CardFix::Ipykernel.label(), "Add ipykernel…");
    }

    #[test]
    fn ready_for_joins_explore_and_kits_and_only_ticks_complete_rows() {
        let mut r = environment("r");
        let mut found = readiness(&r);
        r.kits = vec!["bulk".into(), "pathways".into()];
        r.kit_packages.push(EnvKitPackage {
            name: "DESeq2".into(),
            installed: true,
            version: Some("1".into()),
            library: None,
        });
        found.packages.extend([
            explore_package("DESeq2", QuickTool::Differential, true),
            explore_package("ggplot2", QuickTool::Plot, true),
            explore_package("tibble", QuickTool::Enrichment, false),
        ]);
        assert_eq!(
            ready_tasks(&r, &found).collect::<Vec<_>>(),
            [
                (EXPLORE_TABLE, "Explore a Table", true),
                ("bulk", "Bulk RNA-seq", true),
                ("atac", "Bulk ATAC-seq", false),
                ("singlecell-r", "Single-cell in R", false),
                ("plots", "Plots and reports", false),
                ("pathways", "Pathways and gene sets", false),
                ("statistics", "Statistics", false),
            ]
        );
        assert_eq!(
            ready_packages(&r, &found, "bulk")
                .iter()
                .filter(|pkg| pkg.name == "DESeq2")
                .count(),
            1
        );
        let atac = ready_packages(&r, &found, "atac");
        for name in ["ChIPseeker", "txdbmaker"] {
            assert!(atac.iter().any(|pkg| pkg.name == name), "{name}");
        }
        let pathways = ready_packages(&r, &found, "pathways");
        assert!(
            pathways
                .iter()
                .any(|pkg| pkg.name == "tibble" && pkg.installed() == Some(false))
        );
        found.packages[2].version = Some("1".into());
        assert!(ready_tasks(&r, &found).any(|(id, _, ready)| id == "pathways" && ready));
    }

    #[test]
    fn python_titles_distinguish_the_environment_even_with_the_same_short_name() {
        let python = |folder: &str, name: &str| EnvCard {
            id: format!("python:{folder}"),
            name: format!("Python 3.12 ({name})"),
            folder: folder.into(),
            ..environment("python")
        };
        let cards = [
            python("/envs/omicverse", "omicverse"),
            python("/envs/scanpy", "scanpy"),
        ];
        assert_eq!(card_title(&cards[0], &cards), "Python 3.12 · omicverse");
        assert_eq!(card_title(&cards[1], &cards), "Python 3.12 · scanpy");
        let cards = [python("/one/.venv", ".venv"), python("/two/.venv", ".venv")];
        assert_ne!(card_title(&cards[0], &cards), card_title(&cards[1], &cards));
    }

    #[test]
    fn more_includes_undo_only_when_there_is_a_change() {
        assert_eq!(undo_label(None), None);
        let undo = UndoInfo {
            what: "Install GSVA".into(),
            date: "2026-11-22".into(),
        };
        assert_eq!(
            undo_label(Some(&undo)).as_deref(),
            Some("Undo Install GSVA (2026-11-22)")
        );
    }

    fn update(name: &str, library: &str, source: &str) -> PackageUpdate {
        PackageUpdate {
            name: name.into(),
            installed: "1.0".into(),
            available: "2.0".into(),
            library: library.into(),
            bioconductor: source == "Bioconductor",
            source: source.into(),
        }
    }

    #[test]
    fn r_updates_stay_in_their_library() {
        let card = environment("r");
        let changes = update_changes(
            &card,
            &[
                update("readxl", "/one", "CRAN"),
                update("DESeq2", "/two", "Bioconductor"),
                update("writexl", "/one", "CRAN"),
            ],
        );
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].packages, ["readxl", "writexl"]);
        assert_eq!(changes[1].packages, ["DESeq2"]);
        assert!(
            matches!(&changes[1].target, InstallTarget::R { library, .. } if library == "/two")
        );
    }

    #[test]
    fn an_r_update_from_github_uses_rs_own_installer() {
        let card = environment("r");
        let changes = update_changes(&card, &[update("PubOmixR", "/one", "GitHub")]);
        assert_eq!(changes[0].packages, ["PubOmixR"]);
        assert_eq!(changes[0].tool, Some(InstallTool::R));
    }

    #[test]
    fn python_updates_keep_conda_and_pypi_separate() {
        let card = environment("python");
        let changes = update_changes(
            &card,
            &[
                update("numpy", "/test", "conda-forge"),
                update("gseapy", "/test", "some-other-conda-source"),
                update("scanpy", "/test", "PyPI"),
            ],
        );
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].packages, ["numpy", "gseapy"]);
        assert_eq!(changes[0].tool, Some(InstallTool::Conda));
        assert_eq!(changes[1].packages, ["scanpy"]);
        assert_eq!(changes[1].tool, Some(InstallTool::Pip));
    }
}

/// Getting Ready's PubOmixR row, headless (Juanjose, 2026-11-26;
/// `docs/design/plot-style-plan.md`): each state shows its words, and
/// only Missing and Older offer a change, which goes to the package
/// confirmation (here, the press is only recorded).
#[cfg(test)]
mod pubomixr_tests {
    use std::time::Duration;

    use nsh_core::prelude::*;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;
    use sandhill_proto::{PackageAction, PubOmixRStatus};

    use super::pubomixr_view;

    #[component]
    fn Rows() -> impl IntoElement {
        let asked = signal(String::new());
        let ask = move |action: PackageAction, from: Option<String>| {
            asked.set(format!("{action:?} from {}", from.unwrap_or_default()))
        };
        view()
            .child(view().test_id("missing").child(pubomixr_view(
                &PubOmixRStatus::Missing,
                None,
                false,
                ask,
            )))
            .child(view().test_id("older").child(pubomixr_view(
                &PubOmixRStatus::Older {
                    version: "0.1.0".into(),
                },
                None,
                false,
                ask,
            )))
            .child(view().test_id("ready").child(pubomixr_view(
                &PubOmixRStatus::Ready {
                    version: "0.2.0".into(),
                },
                None,
                false,
                ask,
            )))
            .child(view().test_id("restart").child(pubomixr_view(
                &PubOmixRStatus::Ready {
                    version: "0.2.0".into(),
                },
                Some("0.1.0".into()),
                false,
                ask,
            )))
            .child(text(move || format!("asked: {}", asked.get())))
    }

    #[test]
    fn each_state_says_its_words() {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Rows>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(700.0), px(500.0));
        let mut app = Headless::start(config).unwrap();
        let limit = Duration::from_secs(5);
        app.wait_for_within("id:missing >> text:PubOmixR isn't installed", limit)
            .unwrap();
        app.wait_for_within("id:missing >> text:Install PubOmixR", limit)
            .unwrap();
        app.wait_for_within("id:older >> text:PubOmixR 0.1.0 installed", limit)
            .unwrap();
        let update = format!(
            "id:older >> text:Update to {}",
            sandhill_daemon::quick::setup::PUBOMIXR_VERSION
        );
        app.wait_for_within(&update, limit).unwrap();
        app.wait_for_within("id:ready >> text:PubOmixR 0.2.0 installed", limit)
            .unwrap();
        // Ready offers nothing to press.
        assert!(
            !app.screen()
                .matches("id:ready >> id:env-pubomixr-go")
                .unwrap()
        );
        // After an update while R ran, the row says to restart it.
        app.wait_for_within(
            "id:restart >> text:/^Restart R in your open projects/",
            limit,
        )
        .unwrap();
        // The presses ask for the change, never make it.
        app.press("id:missing >> id:env-pubomixr-go").unwrap();
        app.wait_for_within("text:asked: Install from ", limit)
            .unwrap();
        app.press("id:older >> id:env-pubomixr-go").unwrap();
        app.wait_for_within("text:asked: Update from 0.1.0", limit)
            .unwrap();
    }
}

/// OmicVerse privacy on a Python card: the decision's words for each state
/// (Juanjose, 2026-11-26), and none without OmicVerse.
#[cfg(test)]
mod omicverse_privacy_tests {
    use std::time::Duration;

    use nsh_core::prelude::*;
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;
    use sandhill_proto::{EnvCard, OmicversePrivacy, QuickReadiness};

    use super::{omicverse_privacy_row, omicverse_privacy_view};

    const KERNEL: &str = "Python 3.12 (omicverse)";

    #[component]
    fn Rows() -> impl IntoElement {
        let mut rows = view();
        for (id, state) in [
            ("reviewed", OmicversePrivacy::Reviewed),
            ("not-reviewed", OmicversePrivacy::NotReviewed),
            ("unconfirmed", OmicversePrivacy::ProtectionNotConfirmed),
            ("not-installed", OmicversePrivacy::NotInstalled),
        ] {
            rows = rows.child(
                view()
                    .test_id(id)
                    .min_h(px(4.0))
                    .child(omicverse_privacy_view(state, KERNEL)),
            );
        }
        rows
    }

    #[test]
    fn each_state_says_the_decisions_words() {
        let mut config = EngineConfig::new(nsh_testing::windowed_root::<Rows>());
        config.environment.os = nsh_core::platform::Os::MacOs;
        config.viewport = nsh_core::geometry::size(px(900.0), px(500.0));
        let mut app = Headless::start(config).unwrap();
        let limit = Duration::from_secs(5);
        app.wait_for_within(
            "id:reviewed >> text:Sandhill sets up a block for OmicVerse’s known location lookup and usage report in every Python session it starts.",
            limit,
        )
        .unwrap();
        app.wait_for_within(
            "id:not-reviewed >> text:Sandhill sets up a block for the known OmicVerse usage report, but this version has not been reviewed for other reporting.",
            limit,
        )
        .unwrap();
        app.wait_for_within(
            "id:unconfirmed >> text:Protection not confirmed for this kernel (Python 3.12 (omicverse)): its launcher may drop Sandhill’s OmicVerse block.",
            limit,
        )
        .unwrap();
        // Without OmicVerse there is no line, and no state has a button.
        let screen = app.screen();
        assert!(
            !screen
                .matches("id:not-installed >> id:env-omicverse-privacy")
                .unwrap()
        );
        assert!(
            screen
                .matches("id:reviewed >> id:env-omicverse-privacy")
                .unwrap()
        );
        for id in ["reviewed", "not-reviewed", "unconfirmed"] {
            assert!(
                !screen.matches(&format!("id:{id} >> role:button")).unwrap(),
                "{id} has a button"
            );
        }
    }

    fn card(language: &str, kernel: Option<&str>) -> EnvCard {
        serde_json::from_value(serde_json::json!({
            "id": "python:/test", "language": language, "name": KERNEL,
            "kind": "conda", "program": "/test/bin/python", "folder": "/test",
            "status": "Ready", "kernel": kernel,
        }))
        .unwrap()
    }

    fn readiness(states: serde_json::Value) -> QuickReadiness {
        serde_json::from_value(serde_json::json!({
            "packages": [], "python": {"omicverse_privacy": states},
        }))
        .unwrap()
    }

    /// A card's line follows its own kernel's entry, by kernel ID: none for
    /// another kernel's, for a card without a kernel, for R, or from an older
    /// daemon that sends no entries.
    #[test]
    fn a_card_reads_its_own_kernels_entry() {
        let found = readiness(
            serde_json::json!({"omicverse": "reviewed", "other": "protection_not_confirmed"}),
        );
        assert!(omicverse_privacy_row(&card("python", Some("omicverse")), &found).is_some());
        assert!(omicverse_privacy_row(&card("python", Some("python3")), &found).is_none());
        assert!(omicverse_privacy_row(&card("python", None), &found).is_none());
        assert!(omicverse_privacy_row(&card("r", Some("omicverse")), &found).is_none());
        let older: QuickReadiness =
            serde_json::from_value(serde_json::json!({"packages": []})).unwrap();
        assert!(omicverse_privacy_row(&card("python", Some("omicverse")), &older).is_none());
        let none = readiness(serde_json::json!({"omicverse": "not_installed"}));
        assert!(omicverse_privacy_row(&card("python", Some("omicverse")), &none).is_none());
    }
}
