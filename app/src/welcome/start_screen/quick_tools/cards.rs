//! One card per R or Python environment on this computer.

use std::path::Path;
use std::time::Duration;

use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use sandhill_proto::{
    CORE_KIT, EnvCard, EnvKitPackage, EnvMode, InstallTarget, KITS, Kit, PackageHit, PackageUpdate,
    QuickPackage, QuickPackageSource, RUpgrade, UndoInfo,
};

use super::*;

const SEARCH_PAUSE: Duration = Duration::from_millis(250);
const CARD_REASON: &str = "Installed from R and Python";

#[derive(Default)]
pub(super) struct State {
    pub(super) list: Option<Result<Vec<EnvCard>, String>>,
    generation: u64,
    pub(super) loading: bool,
    pub(super) focus_explore: bool,
    open: Option<OpenCard>,
    job_card: Option<String>,
    new_offers: bool,
    destination: Option<DestinationForm>,
    /// Why Open Terminal Here didn't open, for the environment it was for.
    terminal_error: Option<(String, String)>,
}

impl State {
    /// Another device: its cards are read afresh.
    pub(super) fn leave_device(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            ..Self::default()
        };
    }
}

struct OpenCard {
    id: String,
    panel: Panel,
    details: bool,
    ready_open: HashSet<&'static str>,
    input: Entity<InputState>,
    _watch: Subscription,
    search: Option<Task<()>>,
    hits: Option<Result<Vec<PackageHit>, String>>,
    selected: Vec<PackageHit>,
    update_request: Option<Task<()>>,
    updates: Option<Result<Vec<PackageUpdate>, String>>,
    kits: HashSet<&'static str>,
    /// The panel's list of packages, updates or problems.
    list_scroll: ScrollHandle,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Panel {
    #[default]
    None,
    Add,
    Updates,
    Check,
    Kits,
}

#[derive(Clone, Copy)]
enum More {
    New,
    Duplicate,
    Export,
    Import,
    Delete,
    Terminal,
    Undo,
}

#[derive(Clone)]
enum Destination {
    NewR,
    Duplicate { env: String },
    Import { file: String },
}

struct DestinationForm {
    action: Destination,
    parent: String,
    name: Entity<InputState>,
    _watch: Subscription,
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

fn python_title(version: &str, environment: &str) -> String {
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
        python_title(version, &card.folder)
    } else {
        python_title(version, environment)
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
}

impl CardFix {
    fn label(self) -> &'static str {
        match self {
            Self::ExplorePackages => "Install…",
            Self::Repair => "Repair…",
            Self::Reinstall => "Reinstall Packages…",
            Self::Irkernel => "Install IRkernel…",
            Self::Ipykernel => "Add ipykernel…",
            Self::NewR => "Install R…",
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

fn card_body() -> Div {
    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(look::GAP_6))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
}

/// The open panel's list scrolls on its own: the page stays put while the
/// pointer is over it and it can still move.
fn package_list(id: &'static str, scroll: &ScrollHandle) -> Stateful<Div> {
    look::inner_scroll(
        div()
            .id(id)
            .w_full()
            .min_w_0()
            .max_h(px(look::row() * 6.))
            .flex()
            .flex_col(),
        scroll,
    )
}

impl AppWindow {
    pub(super) fn quick_show_explore_r(&mut self, cx: &mut Context<Self>) {
        self.start.quick.cards.focus_explore = true;
        self.show_page(Page::Ready, cx);
    }

    pub(super) fn quick_focus_explore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = &self.start.quick;
        if !q.cards.focus_explore || q.busy() {
            return;
        }
        let (Some(Ok(cards)), Some(Ok(found))) = (&q.cards.list, &q.readiness) else {
            return;
        };
        let id = explore_program(found)
            .and_then(|program| {
                cards
                    .iter()
                    .find(|card| is_r(card) && card.program == program)
            })
            .map(|card| card.id.clone());
        self.start.quick.cards.focus_explore = false;
        if let Some(id) = id {
            if self
                .start
                .quick
                .cards
                .open
                .as_ref()
                .is_none_or(|open| open.id != id)
            {
                self.quick_toggle_card(id, window, cx);
            }
        } else {
            self.start.quick.cards.new_offers = true;
        }
    }

    pub(super) fn quick_list_cards(&mut self, cx: &mut Context<Self>) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let state = &mut self.start.quick.cards;
        if state.loading {
            return;
        }
        state.loading = true;
        let generation = state.generation;
        let pending = daemon.call::<Vec<EnvCard>>(Call::ListEnvironments);
        cx.spawn(async move |this, cx| {
            let result = pending.await;
            let _ = this.update(cx, |this, cx| {
                let state = &mut this.start.quick.cards;
                if state.generation != generation {
                    return;
                }
                state.loading = false;
                if let Ok(cards) = &result
                    && state
                        .open
                        .as_ref()
                        .is_some_and(|open| !cards.iter().any(|card| card.id == open.id))
                {
                    state.open = None;
                    state.destination = None;
                    this.start.quick.clear_review();
                }
                this.start.quick.cards.list = Some(result.map_err(|err| err.to_string()));
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn quick_invalidate_cards(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.start.quick.cards;
        state.generation += 1;
        state.loading = false;
        if let Some(card) = &mut state.open {
            card.updates = None;
            card.update_request = None;
            card.selected.clear();
        }
        if self.start.page == Page::Ready {
            self.quick_list_cards(cx);
            self.quick_search_cards(cx);
            if self
                .start
                .quick
                .cards
                .open
                .as_ref()
                .is_some_and(|card| card.panel == Panel::Updates)
            {
                self.quick_load_updates(cx);
            }
        } else {
            state.list = None;
        }
    }

    fn quick_toggle_card(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let q = &mut self.start.quick;
        q.clear_review();
        q.python_form = None;
        q.cards.new_offers = false;
        q.cards.destination = None;
        q.cards.terminal_error = None;
        if q.cards.open.as_ref().is_some_and(|card| card.id == id) {
            q.cards.open = None;
        } else {
            let input =
                cx.new(|cx| InputState::new(window, cx).placeholder("Search for a package"));
            let watch = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.quick_search_cards(cx);
                }
            });
            q.cards.open = Some(OpenCard {
                id,
                panel: Panel::None,
                details: false,
                ready_open: HashSet::new(),
                input,
                _watch: watch,
                search: None,
                hits: None,
                selected: Vec::new(),
                update_request: None,
                updates: None,
                kits: HashSet::new(),
                list_scroll: ScrollHandle::new(),
            });
        }
        cx.notify();
    }

    fn quick_search_cards(&mut self, cx: &mut Context<Self>) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let Some(card) = &mut self.start.quick.cards.open else {
            return;
        };
        card.search = None;
        card.hits = None;
        let query = card.input.read(cx).value().trim().to_owned();
        if !query.is_empty() {
            let env = card.id.clone();
            let input = card.input.downgrade();
            card.search = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SEARCH_PAUSE).await;
                let result = daemon
                    .call::<Vec<PackageHit>>(Call::SearchPackages { env, query })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(card) = &mut this.start.quick.cards.open
                        && card.input.downgrade() == input
                    {
                        card.hits = Some(result.map_err(|err| err.to_string()));
                        cx.notify();
                    }
                });
            }));
        }
        cx.notify();
    }

    fn quick_load_updates(&mut self, cx: &mut Context<Self>) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let Some(card) = &mut self.start.quick.cards.open else {
            return;
        };
        card.updates = None;
        let input = card.input.downgrade();
        let request = daemon.call::<Vec<PackageUpdate>>(Call::EnvUpdates {
            env: card.id.clone(),
        });
        card.update_request = Some(cx.spawn(async move |this, cx| {
            let result = request.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(card) = &mut this.start.quick.cards.open
                    && card.input.downgrade() == input
                {
                    card.updates = Some(result.map_err(|err| err.to_string()));
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn quick_select_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        let q = &mut self.start.quick;
        q.clear_review();
        q.python_form = None;
        q.cards.destination = None;
        q.cards.new_offers = false;
        if let Some(card) = &mut q.cards.open {
            card.panel = panel;
            card.list_scroll = ScrollHandle::new();
            if panel == Panel::Updates && card.update_request.is_none() {
                self.quick_load_updates(cx);
            }
        }
        cx.notify();
    }

    fn quick_ensure_card(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .start
            .quick
            .cards
            .open
            .as_ref()
            .is_none_or(|open| open.id != id)
        {
            self.quick_toggle_card(id.to_owned(), window, cx);
        }
    }

    fn quick_fix_card(
        &mut self,
        id: &str,
        fix: CardFix,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.quick_ensure_card(id, window, cx);
        match fix {
            CardFix::ExplorePackages => self.quick_add_ready(EXPLORE_TABLE, None, cx),
            CardFix::Repair => {
                let has_results = self
                    .quick_card()
                    .and_then(|card| card.check.as_ref())
                    .is_some_and(|check| {
                        check.problems.iter().any(|problem| problem.fix.is_some())
                    });
                self.quick_select_panel(Panel::Check, cx);
                if !has_results {
                    self.quick_ask_environment(EnvAction::Check { env: id.to_owned() }, cx);
                }
            }
            CardFix::Reinstall => self.quick_reinstall_old(id.to_owned(), cx),
            CardFix::Irkernel | CardFix::Ipykernel => {
                let Some(card) = self.quick_card() else {
                    return;
                };
                if !is_r(card)
                    && let Some(prefix) = self
                        .start
                        .quick
                        .readiness
                        .as_ref()
                        .and_then(|result| result.as_ref().ok())
                        .and_then(|found| {
                            found
                                .python
                                .bare
                                .iter()
                                .find(|env| env.prefix == card.folder)
                        })
                        .map(|env| env.prefix.clone())
                {
                    self.quick_ask_ipykernel(prefix, cx);
                } else if card.kind == "own" {
                    self.quick_begin_own_kits(fix == CardFix::Ipykernel, None, cx);
                } else if is_r(card) {
                    let canonical = card
                        .id
                        .strip_prefix("r:")
                        .unwrap_or(&card.program)
                        .to_owned();
                    self.quick_plan_kernel(card.program.clone(), canonical, cx);
                }
            }
            CardFix::NewR => self.quick_more_action(More::New, window, cx),
        }
    }

    fn quick_card(&self) -> Option<&EnvCard> {
        let state = &self.start.quick.cards;
        let open = state.open.as_ref()?;
        state
            .list
            .as_ref()?
            .as_ref()
            .ok()?
            .iter()
            .find(|card| card.id == open.id)
    }

    fn quick_install_selected_hits(&mut self, cx: &mut Context<Self>) {
        let q = &self.start.quick;
        let (Some(card), Some(open), Some(Ok(found))) =
            (self.quick_card(), &q.cards.open, &q.readiness)
        else {
            return;
        };
        let libraries = writable_libraries(card);
        let target = card_target(card, &found.prefs, &libraries);
        let mut changes: Vec<PackageChange> = Vec::new();
        for hit in &open.selected {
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
        self.quick_request_packages(PackageRow::Card, libraries, changes, None, cx);
    }

    fn quick_plan_updates(&mut self, row: Option<usize>, cx: &mut Context<Self>) {
        let (Some(card), Some(open)) = (self.quick_card(), &self.start.quick.cards.open) else {
            return;
        };
        let Some(Ok(updates)) = &open.updates else {
            return;
        };
        let updates = match row {
            Some(ix) => updates.get(ix).map_or(&[][..], std::slice::from_ref),
            None => updates.as_slice(),
        };
        let changes = update_changes(card, updates);
        self.quick_request_packages(PackageRow::Card, Vec::new(), changes, None, cx);
    }

    fn quick_install_package_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(card), Some(Ok(found))) = (self.quick_card(), &self.start.quick.readiness) else {
            return;
        };
        let libraries = writable_libraries(card);
        let target = card_target(card, &found.prefs, &libraries);
        let plan_id = self.start.quick.plan_id;
        let choose = self.quick_choose_path("Choose a Downloaded Package", true, false, window, cx);
        cx.spawn(async move |this, cx| {
            let Some(file) = choose.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.start.quick.plan_id == plan_id {
                    this.quick_request_packages(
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
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    fn quick_install_selected_kits(&mut self, cx: &mut Context<Self>) {
        let q = &self.start.quick;
        let (Some(card), Some(open), Some(Ok(found))) =
            (self.quick_card(), &q.cards.open, &q.readiness)
        else {
            return;
        };
        if open.kits.is_empty() {
            return;
        }
        let libraries = writable_libraries(card);
        let target = card_target(card, &found.prefs, &libraries);
        let r = is_r(card);
        let conda = card
            .tools
            .first()
            .is_some_and(|tool| tool.tool == InstallTool::Conda);
        let local = self.quick_local();
        let mut seen = HashSet::new();
        let (source, other): (Vec<_>, Vec<_>) = std::iter::once(&CORE_KIT)
            .chain(KITS.iter().filter(|kit| open.kits.contains(kit.id)))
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
        self.quick_request_packages(PackageRow::Card, libraries, changes, None, cx);
    }

    fn quick_add_ready(&mut self, id: &'static str, only: Option<&str>, cx: &mut Context<Self>) {
        let (Some(card), Some(Ok(found))) = (self.quick_card(), &self.start.quick.readiness) else {
            return;
        };
        let packages = ready_packages(card, found, id);
        let missing = packages.iter().filter(|pkg| {
            pkg.installed() == Some(false)
                && only.is_none_or(|name| {
                    pkg.name == name || name.starts_with("org.") && pkg.name == "AnnotationDbi"
                })
        });
        let python = !is_r(card);
        let own = card.kind == "own" && found.prefs.mode == Some(EnvMode::Own);
        if own
            && only.is_none()
            && let Some(kit) = KITS.iter().find(|kit| kit.id == id)
            && !kit_ready(kit, card, found)
            && missing
                .clone()
                .all(|pkg| package_names_for_kit(kit, !python, false).any(|name| name == pkg.name))
        {
            self.quick_begin_own_kits(python, Some(id), cx);
            return;
        }
        let (target, libraries) = if own && !python {
            let Some(r) = found.own.as_ref().and_then(|own| own.r.as_ref()) else {
                return;
            };
            (environment::own_r_target(r), Vec::new())
        } else {
            let libraries = writable_libraries(card);
            (card_target(card, &found.prefs, &libraries), libraries)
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
            ) || needs_r_for_gsva && pkg.name == "GSVA";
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
        self.quick_select_panel(Panel::None, cx);
        self.quick_request_packages(PackageRow::ReadyFor(id), libraries, changes, None, cx);
    }

    pub(super) fn quick_start_card_job(
        &mut self,
        call: Call,
        title: String,
        notice: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.start.quick.busy() {
            return;
        }
        let cards = &mut self.start.quick.cards;
        cards.job_card = cards.open.as_ref().map(|open| open.id.clone());
        self.quick_start_install(call, Section::Cards, title, notice, cx);
    }

    fn quick_ask_environment(&mut self, action: EnvAction, cx: &mut Context<Self>) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let q = &mut self.start.quick;
        if q.busy() {
            return;
        }
        q.clear_review();
        q.python_form = None;
        q.cards.destination = None;
        q.reviewing = Some(QuickReview::Environment(Review::Planning));
        let id = q.plan_id;
        let pending = daemon.call::<EnvActionPlan>(Call::PlanEnvAction { action });
        cx.spawn(async move |this, cx| {
            let result = pending.await;
            let _ = this.update(cx, |this, cx| {
                let q = &mut this.start.quick;
                if q.plan_id == id {
                    q.reviewing = Some(QuickReview::Environment(result.into()));
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn quick_more_action(&mut self, action: More, window: &mut Window, cx: &mut Context<Self>) {
        let q = &mut self.start.quick;
        q.clear_review();
        q.python_form = None;
        q.cards.destination = None;
        q.cards.new_offers = matches!(action, More::New);
        let at = q.cards.open.as_ref().map(|card| card.id.clone());
        match (action, at) {
            (More::New, _) => cx.notify(),
            (More::Import, env) => self.quick_choose_import(env, window, cx),
            (More::Duplicate, Some(env)) => {
                self.quick_choose_destination(Destination::Duplicate { env }, window, cx)
            }
            (More::Export, Some(env)) => self.quick_choose_export(env, window, cx),
            (More::Delete, Some(env)) => self.quick_ask_environment(EnvAction::Delete { env }, cx),
            (More::Terminal, Some(env)) => self.quick_open_terminal(env, cx),
            (More::Undo, Some(env)) => self.quick_ask_environment(EnvAction::Undo { env }, cx),
            _ => {}
        }
    }

    /// Open Terminal Here: the environment's settings from its device's
    /// daemon, then a Terminal window with them (through ssh for a server).
    fn quick_open_terminal(&mut self, env: String, cx: &mut Context<Self>) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let server = (!self.quick_local()).then(|| self.start.quick.host.clone());
        self.start.quick.cards.terminal_error = None;
        let vars =
            daemon.call::<Vec<(String, Option<String>)>>(Call::EnvActivation { env: env.clone() });
        cx.spawn(async move |this, cx| {
            let opened = match vars.await {
                Ok(vars) => {
                    cx.background_executor()
                        .spawn(async move { super::terminal_here::open(server.as_deref(), &vars) })
                        .await
                }
                Err(error) => Err(format!(
                    "Sandhill couldn't read this environment's settings: {error:#}"
                )),
            };
            if let Err(error) = opened {
                this.update(cx, |this, cx| {
                    this.start.quick.cards.terminal_error = Some((env, error));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        cx.notify();
    }

    /// Reinstall into the R's one changeable folder, or ask which folder.
    fn quick_reinstall_old(&mut self, env: String, cx: &mut Context<Self>) {
        if self.start.quick.busy() {
            return;
        }
        let Some(libraries) = self
            .start
            .quick
            .cards
            .list
            .as_ref()
            .and_then(|list| list.as_ref().ok())
            .and_then(|cards| cards.iter().find(|card| card.id == env))
            .map(writable_libraries)
        else {
            return;
        };
        if let [library] = libraries.as_slice() {
            let library = library.clone();
            self.quick_ask_environment(EnvAction::ReinstallFromOldR { env, library }, cx);
        } else {
            self.start.quick.clear_review();
            self.start.quick.confirm = Some(Confirm::Reinstall(env));
            cx.notify();
        }
    }

    /// Details of the earlier R and, if asked, the choice of a destination.
    fn quick_upgrade_rows(
        &self,
        card: &EnvCard,
        upgrade: &RUpgrade,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let count = if upgrade.packages == 1 {
            format!("1 package from R {} isn't", upgrade.version)
        } else {
            format!(
                "{} packages from R {} aren't",
                upgrade.packages, upgrade.version
            )
        };
        let detail = v_flex()
            .gap(px(look::GAP_2))
            .child(look::settings_detail(
                format!("{count} installed for this R."),
                p,
            ))
            .when(!upgrade.libraries.is_empty(), |d| {
                d.child(look::settings_detail(
                    format!(
                        "Found in {}. Sandhill only reads them there.",
                        upgrade.libraries.join(", ")
                    ),
                    p,
                ))
            });
        let asking = self.start.quick.confirm == Some(Confirm::Reinstall(card.id.clone()));
        let mut rows = vec![
            look::settings_row(
                format!("R was upgraded from {}.", upgrade.version),
                Some(detail),
            )
            .into_any_element(),
        ];
        if asking {
            let libraries = writable_libraries(card);
            let question = if libraries.is_empty() {
                "This R has no package folder Sandhill can install into."
            } else {
                "Reinstall them into which folder?"
            };
            rows.push(
                card_body()
                    .child(section_title(question, p))
                    .children(libraries.into_iter().enumerate().map(|(ix, library)| {
                        let env = card.id.clone();
                        h_flex().child(
                            Button::new(("env-reinstall-folder", ix))
                                .small()
                                .label(library.clone())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.quick_ask_environment(
                                        EnvAction::ReinstallFromOldR {
                                            env: env.clone(),
                                            library: library.clone(),
                                        },
                                        cx,
                                    )
                                })),
                        )
                    }))
                    .child(
                        h_flex()
                            .justify_end()
                            .child(review::cancel_button().on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.start.quick.confirm = None;
                                    cx.notify();
                                },
                            ))),
                    )
                    .into_any_element(),
            );
        }
        rows
    }

    fn quick_choose_import(
        &mut self,
        env: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let plan_id = self.start.quick.plan_id;
        let choose = self.quick_choose_path("Choose a Package List", true, false, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let Some(file) = choose.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                if this.start.quick.plan_id != plan_id {
                    return;
                }
                let yaml = Path::new(&file)
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| {
                        ext.eq_ignore_ascii_case("yml") || ext.eq_ignore_ascii_case("yaml")
                    });
                if yaml {
                    this.quick_choose_destination(Destination::Import { file }, window, cx);
                } else {
                    this.quick_ask_environment(
                        EnvAction::Import {
                            file,
                            env,
                            prefix: None,
                        },
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    fn quick_choose_destination(
        &mut self,
        action: Destination,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let q = &mut self.start.quick;
        q.clear_review();
        q.python_form = None;
        q.cards.destination = None;
        let plan_id = self.start.quick.plan_id;
        let default = match &action {
            Destination::NewR => "r-environment".into(),
            Destination::Import { .. } => "imported-environment".into(),
            Destination::Duplicate { .. } => self
                .quick_card()
                .and_then(|card| Path::new(&card.folder).file_name())
                .map_or_else(
                    || "environment-copy".into(),
                    |name| format!("{}-copy", name.to_string_lossy()),
                ),
        };
        let choose =
            self.quick_choose_path("Choose Where the New Folder Goes", false, true, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let Some(parent) = choose.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                if this.start.quick.plan_id != plan_id {
                    return;
                }
                let name = cx.new(|cx| InputState::new(window, cx).default_value(default));
                let watch = cx.subscribe(&name, |_, _, _: &InputEvent, cx| cx.notify());
                name.update(cx, |input, cx| input.focus(window, cx));
                this.start.quick.cards.destination = Some(DestinationForm {
                    action,
                    parent,
                    name,
                    _watch: watch,
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn quick_choose_r_destination(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.quick_choose_destination(Destination::NewR, window, cx);
    }

    fn quick_choose_export(&mut self, env: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = self.quick_card() else {
            return;
        };
        let filename = if is_r(card) {
            "r-packages.csv"
        } else if matches!(card.kind.as_str(), "own" | "conda") {
            "environment.yml"
        } else {
            "requirements.txt"
        };
        let plan_id = self.start.quick.plan_id;
        let ask = move |this: &mut Self, path: String, cx: &mut Context<Self>| {
            if this.start.quick.plan_id == plan_id {
                this.quick_ask_environment(EnvAction::Export { env, path }, cx);
            }
        };
        if !self.quick_local() {
            // A server's chooser picks the folder; the list keeps its usual name.
            let choose = self.quick_choose_path(
                "Choose a Folder for the Package List",
                false,
                true,
                window,
                cx,
            );
            cx.spawn(async move |this, cx| {
                if let Some(folder) = choose.await {
                    let path = Path::new(&folder)
                        .join(filename)
                        .to_string_lossy()
                        .into_owned();
                    this.update(cx, |this, cx| ask(this, path, cx)).ok();
                }
            })
            .detach();
            return;
        }
        let folder = self.quick_home().unwrap_or_else(|| card.folder.clone());
        let choose = cx.prompt_for_new_path(Path::new(&folder), Some(filename));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = choose.await {
                let path = path.to_string_lossy().into_owned();
                this.update(cx, |this, cx| ask(this, path, cx)).ok();
            }
        })
        .detach();
    }

    pub(super) fn quick_environment_cards(
        &self,
        found: &QuickReadiness,
        busy: bool,
        own: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let q = &self.start.quick;
        let state = &q.cards;
        let open = state.open.as_ref();
        let cards = state.list.as_ref().and_then(|result| result.as_ref().ok());
        let show_new = !q.cards.new_offers && open.is_none() && cards.is_some();
        let mut head = h_flex().gap(px(look::GAP_6)).px(px(look::PANE_PAD_X));
        if show_new {
            head = head.child(
                Button::new("env-new-top")
                    .small()
                    .label("New Environment…")
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.quick_more_action(More::New, window, cx)
                    })),
            );
        }
        if cards.is_some_and(Vec::is_empty) {
            head = head.child(
                Button::new("env-import-empty")
                    .small()
                    .label("Import…")
                    .disabled(busy || q.reviewing.is_some())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.quick_more_action(More::Import, window, cx)
                    })),
            );
        }
        let mut content = v_flex().gap(px(look::GAP_6));
        if open.is_none() || state.job_card.as_deref() != open.map(|card| card.id.as_str()) {
            content = content.children(self.quick_install_in(Section::Cards, p, cx));
        }
        if open.is_none() {
            if state.new_offers {
                content = content.child(self.quick_new_environment(found, busy, own, p, cx));
            }
            if let Some(panel) = self.quick_card_confirmation("the environment", busy, p, cx) {
                content = content.child(look::settings_box(vec![panel.into_any_element()], p));
            }
        }
        content = match &state.list {
            None => content.child(look::settings_box(vec![look::settings_row("Looking for R and Python…", None).into_any_element()], p)),
            Some(Err(error)) => content.child(look::settings_box(vec![look::settings_row("Couldn't list environments", Some(look::settings_detail(error.clone(), p))).into_any_element()], p)),
            Some(Ok(cards)) if cards.is_empty() && found.python.bare.is_empty() => content.child(look::settings_box(vec![look::settings_row(
                "No environments found",
                Some(look::settings_detail(if own { "Choose where R and Python come from above to set up Sandhill's folder." }
                    else { "Set up R or add a Python environment to get started." }, p)),
            ).into_any_element()], p)),
            Some(Ok(cards)) => content.children(cards.iter().map(|card| {
                self.quick_environment_card(card, card_title(card, cards), found, busy, p, cx)
            })),
        };
        if let Some(cards) = cards.filter(|_| !state.new_offers) {
            content = content.children(
                found
                    .python
                    .bare
                    .iter()
                    .filter(|env| {
                        !cards
                            .iter()
                            .any(|card| !is_r(card) && card.folder == env.prefix)
                    })
                    .map(|env| {
                        let duplicate = found
                            .python
                            .bare
                            .iter()
                            .any(|other| other.prefix != env.prefix && other.name == env.name)
                            || cards
                                .iter()
                                .any(|other| !is_r(other) && python_parts(other).1 == env.name);
                        let title = python_title(
                            &env.python,
                            if duplicate { &env.prefix } else { &env.name },
                        );
                        let row = look::settings_row(
                            title,
                            Some(look::settings_detail("No kernel found", p).text_color(p.warn)),
                        );
                        let rows = vec![self.quick_ipykernel_row(env, row, busy, p, cx)];
                        look::settings_box(rows, p)
                            .id(SharedString::from(format!("bare-python-{}", env.prefix)))
                    }),
            );
        }
        content.child(head.child(check_again(cx)))
    }

    fn quick_new_environment(
        &self,
        found: &QuickReadiness,
        busy: bool,
        own: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut rows = vec![look::settings_row("New Environment", own.then(|| look::settings_detail(
            "To see other environments on this page, choose Use what's on this computer above.", p,
        ))).child(Button::new("env-close-new").small().label("Close").on_click(cx.listener(|this, _, _, cx| {
            this.start.quick.cards.new_offers = false;
            this.start.quick.python_form = None;
            this.start.quick.cards.destination = None;
            this.start.quick.clear_review();
            cx.notify();
        }))).into_any_element()];
        if own && let Some(folder) = &found.own {
            rows.extend(
                [
                    (false, "R", folder.r.is_none()),
                    (true, "Python", folder.python.is_none()),
                ]
                .into_iter()
                .filter(|(_, _, missing)| *missing)
                .map(|(python, language, _)| {
                    look::settings_row(format!("{language} in Sandhill's folder"), None)
                        .child(
                            Button::new(("env-new-own-runtime", usize::from(python)))
                                .small()
                                .label("Set Up…")
                                .disabled(busy)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.quick_begin_own_kits(python, None, cx);
                                })),
                        )
                        .into_any_element()
                }),
            );
        }
        rows.extend(self.quick_r_offers(found, busy, p, cx));
        rows.extend(self.quick_python_rows(found, busy, p, cx));
        look::settings_box(rows, p)
    }

    fn quick_environment_card(
        &self,
        card: &EnvCard,
        title: String,
        found: &QuickReadiness,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let q = &self.start.quick;
        let open = q.cards.open.as_ref().filter(|open| open.id == card.id);
        let blocked = busy || q.reviewing.is_some() || q.cards.destination.is_some();
        let (status, fix) = card_status(card, found);
        let id = card.id.clone();
        let head = look::settings_row(
            title,
            Some(look::settings_detail(status, p).when(fix.is_some(), |d| d.text_color(p.warn))),
        )
        .id(SharedString::from(format!("environment-{}", card.id)))
        .cursor_pointer()
        .hover(|d| d.bg(p.ink(look::ROW_HOVER)))
        .on_click(
            cx.listener(move |this, _, window, cx| this.quick_toggle_card(id.clone(), window, cx)),
        )
        .when_some(fix, |head, fix| {
            let id = card.id.clone();
            head.child(
                Button::new("env-fix")
                    .small()
                    .label(fix.label())
                    .disabled(blocked)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.quick_fix_card(&id, fix, window, cx);
                    })),
            )
        })
        .child(
            Button::new("env-disclosure")
                .small()
                .ghost()
                .accessibility_label(if open.is_some() {
                    "Close environment"
                } else {
                    "Open environment"
                })
                .child(
                    icon(if open.is_some() {
                        "chevron.down"
                    } else {
                        "chevron.right"
                    })
                    .size(px(look::ICON)),
                )
                .on_click({
                    let id = card.id.clone();
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.quick_toggle_card(id.clone(), window, cx);
                    })
                }),
        );
        let mut rows = vec![head.into_any_element()];
        if let Some(open) = open {
            rows.push(self.quick_ready_for(card, open, found, blocked, p, cx));
            rows.push(self.quick_card_actions(card, open, blocked, cx));
            rows.push(
                self.quick_card_details(card, open, blocked, p, cx)
                    .into_any_element(),
            );
            if let Some(upgrade) = card.upgraded_from.as_ref().filter(|up| up.packages > 0) {
                rows.extend(self.quick_upgrade_rows(card, upgrade, p, cx));
            }
            if let Some(QuickReview::Kernel(plan)) = &q.reviewing {
                rows.push(self.quick_kernel_review(card, plan, busy, p, cx));
            }
            if let Some(env) = found
                .python
                .bare
                .iter()
                .find(|env| env.prefix == card.folder)
            {
                rows.extend(self.quick_ipykernel_review(env, busy, p, cx));
            }
        }
        if let Some((_, error)) = self
            .start
            .quick
            .cards
            .terminal_error
            .as_ref()
            .filter(|(env, _)| *env == card.id)
        {
            rows.push(
                look::settings_row(
                    "Terminal didn't open",
                    Some(look::settings_detail(error.clone(), p)),
                )
                .into_any_element(),
            );
        }
        if let Some(open) = open {
            if q.cards.job_card.as_deref() == Some(card.id.as_str()) {
                rows.extend(self.quick_install_in(Section::Cards, p, cx));
            }
            rows.extend(
                self.quick_card_confirmation(&card.name, busy, p, cx)
                    .map(IntoElement::into_any_element),
            );
            if q.cards.new_offers {
                rows.push(
                    card_body()
                        .child(self.quick_new_environment(
                            found,
                            busy,
                            found.prefs.mode == Some(EnvMode::Own),
                            p,
                            cx,
                        ))
                        .into_any_element(),
                );
            } else {
                let panel = match open.panel {
                    Panel::None => None,
                    Panel::Add => {
                        Some(self.quick_add_packages(card, open, found.prefs.mode, blocked, p, cx))
                    }
                    Panel::Updates => Some(self.quick_env_updates(card, open, blocked, p, cx)),
                    Panel::Check => Some(self.quick_env_check(card, open, blocked, p, cx)),
                    Panel::Kits => Some(self.quick_env_kits(card, open, blocked, p, cx)),
                };
                rows.extend(panel.map(IntoElement::into_any_element));
            }
        }
        look::settings_box(rows, p).id(SharedString::from(format!("env-card-{}", card.id)))
    }

    fn quick_ready_for(
        &self,
        card: &EnvCard,
        open: &OpenCard,
        found: &QuickReadiness,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut body = card_body().child(section_title("Ready for", p));
        for (id, title, ready) in ready_tasks(card, found) {
            let expanded = open.ready_open.contains(id);
            let packages = (!ready || expanded).then(|| ready_packages(card, found, id));
            let can_add = packages
                .as_ref()
                .is_some_and(|packages| packages.iter().any(|pkg| pkg.installed() == Some(false)));
            let needs_quarto =
                !ready && id == "plots" && is_r(card) && !card.kits.iter().any(|id| id == "plots");
            let row = h_flex()
                .id(id)
                .w_full()
                .min_h(px(look::row()))
                .gap(px(look::GAP_6))
                .cursor_pointer()
                .hover(|row| row.bg(p.ink(look::ROW_HOVER)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(card) = &mut this.start.quick.cards.open {
                        if !card.ready_open.remove(id) {
                            card.ready_open.insert(id);
                        }
                        cx.notify();
                    }
                }))
                .when(ready, |row| {
                    row.child(icon("check").size(px(look::ICON)).text_color(p.ok))
                })
                .child(div().flex_1().min_w_0().child(title))
                .when(!ready && (can_add || needs_quarto), |row| {
                    let separate_quarto = needs_quarto && !can_add && card.kind != "own";
                    row.child(
                        Button::new("env-ready-add")
                            .small()
                            .label("Add…")
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if separate_quarto {
                                    cx.open_url("https://quarto.org/");
                                } else {
                                    this.quick_add_ready(id, None, cx);
                                }
                            })),
                    )
                })
                .child(disclosure_icon(expanded, p));
            body = body.child(row);
            if expanded && let Some(packages) = packages {
                let list = v_flex()
                    .pl(px(look::GAP_12))
                    .gap(px(look::GAP_2))
                    .when(id == "plots" && is_r(card) && card.kind != "own", |list| {
                        list.child(look::settings_detail(QUARTO_NOTE, p))
                    })
                    .children(packages.iter().enumerate().map(|(ix, pkg)| {
                        let optional = pkg.installed() == Some(false)
                            && pkg.explore.is_some_and(|pkg| {
                                matches!(
                                    pkg.tool,
                                    QuickTool::MoreEnrichment | QuickTool::MoreSingleCell
                                ) || pkg.tool == QuickTool::Symbols && pkg.name.starts_with("org.")
                            });
                        h_flex()
                            .gap(px(look::GAP_8))
                            .child(look::settings_label(
                                pkg.name.to_owned(),
                                Some(look::settings_detail(package_detail(pkg, card, found), p)),
                            ))
                            .when(optional, |row| {
                                let name = pkg.name.to_owned();
                                row.child(
                                    Button::new(("env-ready-package-add", ix))
                                        .small()
                                        .label("Install…")
                                        .disabled(busy)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.quick_add_ready(id, Some(&name), cx);
                                        })),
                                )
                            })
                    }));
                body = body.child(list.id(SharedString::from(format!("{id}-packages"))));
            }
            body = body.children(self.quick_package_panel(&PackageRow::ReadyFor(id), p, cx));
        }
        body.into_any_element()
    }

    fn quick_card_details(
        &self,
        card: &EnvCard,
        open: &OpenCard,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let head = look::settings_row("Details", None)
            .id("env-details-toggle")
            .cursor_pointer()
            .hover(|row| row.bg(p.ink(look::ROW_HOVER)))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(open) = &mut this.start.quick.cards.open {
                    open.details = !open.details;
                    cx.notify();
                }
            }))
            .child(disclosure_icon(open.details, p));
        let body = v_flex().id("env-details").child(head);
        if !open.details {
            return body;
        }
        let kernel = look::settings_row(
            "Kernel",
            Some(look::settings_detail(
                card.kernel
                    .as_deref()
                    .unwrap_or("No kernel found")
                    .to_owned(),
                p,
            )),
        );
        let id = card.id.clone();
        let kernel = kernel.when(is_r(card) && card.kernel.is_none(), |row| {
            row.child(
                Button::new("env-install-irkernel")
                    .small()
                    .label(CardFix::Irkernel.label())
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.quick_fix_card(&id, CardFix::Irkernel, window, cx);
                    })),
            )
        });
        let mut details = card_body().child(kernel.px(px(0.)).py(px(0.)));
        // Finder shows this computer's folders only.
        let local = self.quick_local();
        if is_r(card) {
            details = details.child(section_title("Where R keeps packages", p));
            if card.libraries.is_empty() {
                details = details.child(look::settings_detail("No package folders found.", p));
            }
            details = details.children(card.libraries.iter().enumerate().map(|(ix, lib)| {
                let folder = lib.path.clone();
                h_flex()
                    .gap(px(look::GAP_6))
                    .child(
                        look::settings_detail(
                            format!(
                                "{} · {} packages{}",
                                lib.path,
                                lib.packages,
                                if lib.writable { "" } else { ", read only" }
                            ),
                            p,
                        )
                        .flex_1()
                        .min_w_0(),
                    )
                    .when(local, |d| {
                        d.child(
                            Button::new(("env-reveal-library", ix))
                                .small()
                                .label(look::mac_or("Show in Finder", "Show in Folder"))
                                .on_click(move |_, _, cx| cx.reveal_path(Path::new(&folder))),
                        )
                    })
            }));
        }
        let folder = card.folder.clone();
        let size = if card.size_mb == 0 {
            "Less than 1 MB".into()
        } else {
            format!("{} MB", card.size_mb)
        };
        body.child(
            details.child(
                h_flex()
                    .gap(px(look::GAP_6))
                    .child(
                        look::settings_detail(format!("{size} · {}", card.folder), p)
                            .flex_1()
                            .min_w_0(),
                    )
                    .when(local, |d| {
                        d.child(
                            Button::new("env-reveal-folder")
                                .small()
                                .label(look::mac_or("Show in Finder", "Show in Folder"))
                                .on_click(move |_, _, cx| cx.reveal_path(Path::new(&folder))),
                        )
                    }),
            ),
        )
    }

    fn quick_card_actions(
        &self,
        card: &EnvCard,
        open: &OpenCard,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let owner = cx.weak_entity();
        let env = card.id.clone();
        let undo = undo_label(card.undo.as_ref());
        card_body()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(look::GAP_6))
                    .children(
                        [(Panel::Add, "Add Packages…"), (Panel::Updates, "Updates")]
                            .into_iter()
                            .map(|(panel, label)| {
                                Button::new(label)
                                    .small()
                                    .label(label)
                                    .disabled(busy)
                                    .when(
                                        !self.start.quick.cards.new_offers
                                            && (open.panel == panel
                                                || panel == Panel::Add
                                                    && open.panel == Panel::Kits),
                                        |b| b.primary(),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.quick_select_panel(panel, cx)
                                    }))
                            }),
                    )
                    .child(
                        Button::new("env-check")
                            .small()
                            .label("Check and Repair")
                            .disabled(busy)
                            .when(
                                open.panel == Panel::Check && !self.start.quick.cards.new_offers,
                                |b| b.primary(),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.quick_select_panel(Panel::Check, cx);
                                this.quick_ask_environment(
                                    EnvAction::Check { env: env.clone() },
                                    cx,
                                );
                            })),
                    )
                    .child(
                        Button::new("env-more")
                            .small()
                            .label("More")
                            .disabled(busy)
                            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                                let menu = [
                                    (More::New, "New Environment…"),
                                    (More::Duplicate, "Duplicate…"),
                                    (More::Export, "Export…"),
                                    (More::Import, "Import…"),
                                    (More::Delete, "Delete…"),
                                ]
                                .into_iter()
                                .map(|(action, label)| (action, SharedString::from(label)))
                                .chain(undo.iter().map(|label| (More::Undo, SharedString::from(label.clone()))))
                                .fold(
                                    menu,
                                    |menu, (action, label)| {
                                        let owner = owner.clone();
                                        menu.item(PopupMenuItem::new(label).on_click(
                                            move |_, window, cx| {
                                                let _ = owner.update(cx, |this, cx| {
                                                    this.quick_more_action(action, window, cx)
                                                });
                                            },
                                        ))
                                    },
                                );
                                let owner = owner.clone();
                                menu.separator().item(
                                    PopupMenuItem::element(|_, _| {
                                        div()
                                            .id("env-terminal-here")
                                            .tooltip(|window, cx| {
                                                Tooltip::new("Optional. Opens a Terminal window set up for this environment, for typing commands yourself.")
                                                    .build(window, cx)
                                            })
                                            .child("Open Terminal Here")
                                    })
                                    .on_click(move |_, window, cx| {
                                        let _ = owner.update(cx, |this, cx| {
                                            this.quick_more_action(More::Terminal, window, cx)
                                        });
                                    }),
                                )
                            }),
                    ),
            )
            .into_any_element()
    }

    fn quick_card_confirmation(
        &self,
        name: &str,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if let Some(QuickReview::Environment(plan)) = &self.start.quick.reviewing {
            return Some(review::environment(
                plan,
                name,
                Self::quick_review_buttons(cx),
                Self::quick_space_button(cx),
                p,
            ));
        }
        if let Some(plan) = self.quick_package_panel(&PackageRow::Card, p, cx) {
            return Some(plan);
        }
        self.quick_destination_form(false, busy, p, cx)
    }

    pub(super) fn quick_destination_form(
        &self,
        new_r: bool,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let form = self.start.quick.cards.destination.as_ref()?;
        if matches!(&form.action, Destination::NewR) != new_r {
            return None;
        }
        let name = form.name.read(cx).value();
        let name = name.trim();
        let valid = !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\']);
        let prefix = Path::new(&form.parent)
            .join(name)
            .to_string_lossy()
            .into_owned();
        let action = form.action.clone();
        let label = match action {
            Destination::NewR => "Create…",
            Destination::Duplicate { .. } => "Duplicate…",
            Destination::Import { .. } => "Import…",
        };
        Some(
            card_body()
                .child(section_title("Name the new folder", p))
                .child(Input::new(&form.name).small())
                .child(look::settings_detail(prefix.clone(), p))
                .child(
                    h_flex()
                        .justify_end()
                        .gap(px(look::GAP_6))
                        .child(
                            Button::new("env-destination-cancel")
                                .small()
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start.quick.cards.destination = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("env-destination-plan")
                                .small()
                                .primary()
                                .label(label)
                                .disabled(busy || !valid)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let prefix = prefix.clone();
                                    match &action {
                                        Destination::NewR => {
                                            this.start.quick.cards.destination = None;
                                            this.quick_plan_runtime(
                                                RuntimeRow::CondaR,
                                                NewRuntime::RConda { prefix },
                                                cx,
                                            );
                                        }
                                        Destination::Duplicate { env } => {
                                            this.quick_ask_environment(
                                                EnvAction::Duplicate {
                                                    env: env.clone(),
                                                    prefix,
                                                },
                                                cx,
                                            );
                                        }
                                        Destination::Import { file } => {
                                            this.quick_ask_environment(
                                                EnvAction::Import {
                                                    file: file.clone(),
                                                    env: None,
                                                    prefix: Some(prefix),
                                                },
                                                cx,
                                            );
                                        }
                                    }
                                })),
                        ),
                ),
        )
    }

    fn quick_add_packages(
        &self,
        card: &EnvCard,
        open: &OpenCard,
        mode: Option<EnvMode>,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let value = open.input.read(cx).value();
        let own = card.kind == "own" && mode == Some(EnvMode::Own);
        let python = !is_r(card);
        let mut body = card_body().child(Input::new(&open.input).small())
            .child(look::settings_detail(if python { "Search by package name, or enter the full path to a downloaded package." }
                else { "Search by package name, enter a GitHub owner/repo, or enter the full path to a downloaded package." }, p))
            .child(h_flex().flex_wrap().gap(px(look::GAP_6))
                .child(Button::new("env-package-file").small().label("Choose a File…").disabled(busy)
                    .on_click(cx.listener(|this, _, window, cx| this.quick_install_package_file(window, cx))))
                .child(Button::new("env-package-kits").small().label("Add Kits…").disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if own { this.quick_begin_own_kits(python, None, cx) } else { this.quick_select_panel(Panel::Kits, cx) }
                    }))));
        if !open.selected.is_empty() {
            body = body.child(
                h_flex()
                    .flex_wrap()
                    .gap(px(look::GAP_6))
                    .child(
                        look::settings_detail(
                            format!(
                                "Selected: {}",
                                open.selected
                                    .iter()
                                    .map(|hit| hit.name.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ),
                            p,
                        )
                        .flex_1()
                        .min_w_0(),
                    )
                    .child(
                        Button::new("env-clear-hits")
                            .small()
                            .label("Clear Selection")
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(open) = &mut this.start.quick.cards.open {
                                    open.selected.clear();
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        Button::new("env-install-hits")
                            .small()
                            .label("Install…")
                            .primary()
                            .disabled(busy)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.quick_install_selected_hits(cx)),
                            ),
                    ),
            );
        }
        match &open.hits {
            None if !value.trim().is_empty() => body.child(look::settings_detail("Searching…", p)),
            None => body,
            Some(Err(error)) => body.child(
                look::settings_detail(format!("Couldn't search: {error}"), p).text_color(p.err),
            ),
            Some(Ok(hits)) if hits.is_empty() => {
                body.child(look::settings_detail("No packages found.", p))
            }
            Some(Ok(hits)) => body.child(
                package_list("env-search-results", &open.list_scroll).children(
                    hits.iter().enumerate().map(|(ix, hit)| {
                        let checked = open
                            .selected
                            .iter()
                            .any(|picked| picked.name == hit.name && picked.tool == hit.tool);
                        let meta = [
                            hit.version.as_deref(),
                            Some(hit.source.as_str()),
                            hit.installed.as_ref().map(|_| "installed"),
                        ]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" · ");
                        let checkbox = Checkbox::new(("env-package-hit", ix))
                            .label(hit.name.clone())
                            .checked(checked)
                            .disabled(busy)
                            .on_click({
                                let hit = hit.clone();
                                cx.listener(move |this, on: &bool, _, cx| {
                                    if let Some(open) = &mut this.start.quick.cards.open {
                                        open.selected.retain(|picked| picked.name != hit.name);
                                        if *on {
                                            open.selected.push(hit.clone());
                                        }
                                        cx.notify();
                                    }
                                })
                            });
                        v_flex()
                            .border_t_1()
                            .border_color(p.line)
                            .py(px(look::GAP_6))
                            .pr(px(look::GAP_8))
                            .min_w_0()
                            .child(
                                h_flex()
                                    .gap(px(look::GAP_8))
                                    .justify_between()
                                    .child(checkbox)
                                    .child(look::settings_detail(meta, p)),
                            )
                            .when(!hit.title.is_empty(), |d| {
                                d.child(look::settings_detail(hit.title.clone(), p).truncate())
                            })
                    }),
                ),
            ),
        }
    }

    fn quick_env_kits(
        &self,
        card: &EnvCard,
        open: &OpenCard,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let r = is_r(card);
        let conda = card
            .tools
            .first()
            .is_some_and(|tool| tool.tool == InstallTool::Conda);
        let mut body =
            card_body()
                .child(section_title("Add Kits", p))
                .child(look::settings_detail(
                    "Core packages are included with every kit.",
                    p,
                ));
        for (ix, kit) in KITS.iter().enumerate() {
            let packages = package_names_for_kit(kit, r, conda).collect::<Vec<_>>();
            if packages.is_empty() {
                continue;
            }
            if card.kits.iter().any(|id| id == kit.id) {
                body = body.child(
                    h_flex()
                        .gap(px(look::GAP_6))
                        .child(icon("check").size(px(look::ICON)).text_color(p.ok))
                        .child(kit.label),
                );
                continue;
            }
            body = body.child(environment::kit_choice(
                Checkbox::new(("env-kit", ix))
                    .label(kit.label)
                    .checked(open.kits.contains(kit.id))
                    .disabled(busy)
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        if let Some(open) = &mut this.start.quick.cards.open {
                            if *on {
                                open.kits.insert(kit.id);
                            } else {
                                open.kits.remove(kit.id);
                            }
                            cx.notify();
                        }
                    })),
                kit.about,
                packages.join(", "),
                p,
            ));
        }
        if r && open.kits.contains("plots") {
            body = body.child(look::settings_detail(QUARTO_NOTE, p));
        }
        body.child(
            h_flex()
                .justify_end()
                .gap(px(look::GAP_6))
                .child(
                    Button::new("env-kits-back")
                        .small()
                        .label("Back")
                        .disabled(busy)
                        .on_click(
                            cx.listener(|this, _, _, cx| this.quick_select_panel(Panel::Add, cx)),
                        ),
                )
                .child(
                    Button::new("env-kits-review")
                        .small()
                        .primary()
                        .label("Add Kits…")
                        .disabled(busy || open.kits.is_empty())
                        .on_click(
                            cx.listener(|this, _, _, cx| this.quick_install_selected_kits(cx)),
                        ),
                ),
        )
    }

    fn quick_env_updates(
        &self,
        card: &EnvCard,
        open: &OpenCard,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let body = card_body();
        let refresh = Button::new("env-recheck-updates")
            .small()
            .label("Check Again")
            .disabled(busy || open.updates.is_none())
            .on_click(cx.listener(|this, _, _, cx| this.quick_load_updates(cx)));
        let updates = match &open.updates {
            None => return body.child(look::settings_detail("Checking for updates…", p)),
            Some(Err(error)) => {
                return body
                    .child(
                        look::settings_detail(format!("Couldn't check for updates: {error}"), p)
                            .text_color(p.err),
                    )
                    .child(h_flex().child(refresh));
            }
            Some(Ok(updates)) if updates.is_empty() => {
                return body
                    .child(look::settings_detail("No updates found.", p))
                    .child(h_flex().child(refresh));
            }
            Some(Ok(updates)) => updates,
        };
        let mut libraries = updates
            .iter()
            .map(|update| update.library.as_str())
            .collect::<Vec<_>>();
        libraries.sort_unstable();
        libraries.dedup();
        let mut list = package_list("env-update-results", &open.list_scroll);
        for library in libraries {
            if is_r(card) {
                list = list.child(
                    look::settings_detail(library.to_owned(), p)
                        .py(px(look::GAP_4))
                        .font_weight(FontWeight::SEMIBOLD),
                );
            }
            for (ix, update) in updates
                .iter()
                .enumerate()
                .filter(|(_, update)| update.library == library)
            {
                let detail = if update.source == "GitHub" {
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
                list = list.child(
                    look::settings_row(update.name.clone(), Some(look::settings_detail(detail, p)))
                        // A row's least height is one line; in the capped
                        // list it would shrink to that and its lines overlap.
                        .flex_shrink_0()
                        .border_t_1()
                        .border_color(p.line)
                        .pl(px(0.))
                        .pr(px(look::GAP_8))
                        .child(
                            Button::new(("env-update-one", ix))
                                .small()
                                .label("Update…")
                                .disabled(busy)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.quick_plan_updates(Some(ix), cx)
                                })),
                        ),
                );
            }
        }
        body.child(
            h_flex()
                .flex_wrap()
                .gap(px(look::GAP_6))
                .child(refresh)
                .child(
                    Button::new("env-update-all")
                        .small()
                        .primary()
                        .label("Update All…")
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.quick_plan_updates(None, cx))),
                ),
        )
        .child(list)
    }

    fn quick_env_check(
        &self,
        card: &EnvCard,
        open: &OpenCard,
        busy: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let body = card_body();
        let Some(check) = &card.check else {
            return body.child(look::settings_detail("No check results yet.", p));
        };
        let mut problems = package_list("env-check-results", &open.list_scroll);
        for (ix, problem) in check.problems.iter().enumerate() {
            let problem_row = look::settings_row(
                problem.package.clone(),
                Some(look::settings_detail(problem.reason.clone(), p)),
            )
            .flex_shrink_0()
            .pl(px(0.))
            .pr(px(look::GAP_8))
            .border_t_1()
            .border_color(p.line);
            problems =
                problems.child(problem_row.when_some(problem.fix.as_ref(), |row, change| {
                    let change = change.clone();
                    let libraries = if change.action == PackageAction::Install {
                        writable_libraries(card)
                    } else {
                        Vec::new()
                    };
                    row.child(
                        Button::new(("env-repair", ix))
                            .small()
                            .label("Repair…")
                            .disabled(busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.quick_request_packages(
                                    PackageRow::Card,
                                    libraries.clone(),
                                    vec![change.clone()],
                                    None,
                                    cx,
                                )
                            })),
                    )
                }));
        }
        body.child(look::settings_detail(
            format!("Checked {} packages on {}.", check.checked, check.date),
            p,
        ))
        .child(
            look::settings_detail(
                match &check.kernel {
                    Some(reason) => format!("The kernel didn't start: {reason}"),
                    None if card.kernel.is_some() => "The kernel started.".into(),
                    None => "There was no kernel to start.".into(),
                },
                p,
            )
            .when(check.kernel.is_some(), |d| d.text_color(p.err)),
        )
        .when(check.problems.is_empty(), |d| {
            d.child(look::settings_detail("No package problems found.", p))
        })
        .when(!check.problems.is_empty(), |d| d.child(problems))
    }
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
                ("singlecell-r", "Single-cell in R", false),
                ("plots", "Plots and reports", false),
                ("pathways", "Pathways and gene sets", false),
            ]
        );
        assert_eq!(
            ready_packages(&r, &found, "bulk")
                .iter()
                .filter(|pkg| pkg.name == "DESeq2")
                .count(),
            1
        );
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
