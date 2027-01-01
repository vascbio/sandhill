//! Project settings (`app/src/welcome/project_settings.rs`; Juanjose,
//! 2026-11-15): the R and Python each language runs in, where notebooks and
//! Quarto documents run, the env files kernels start with, and where agent
//! conversations are kept. The daemon saves them in
//! `.sandhill/project.toml`, so collaborators get them too. The first time
//! a project opens without saved settings this asks once; the title bar's
//! menu (Project Settings…) brings it back.
//!
//! With them, the project's package files ("Set Up This Project's
//! Packages", `panes/packages/project.rs`) and the offer of IRkernel to R
//! installations without it (`panes/packages/irkernel.rs`).

use crate::look::Floats as _;
use crate::look::motion::Moves as _;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, ChatHistory, DocumentsRunIn, FoundEnvironment, KernelspecInfo, ProjectSettings,
    ProjectSetup,
};

use super::widgets::{self, Kind, Size, wp};
use super::{host_label, prefs};
use crate::icons::{icon, picture};
use crate::look;
use crate::workbench::Workbench;

/// Why a language's list has no other kernel to pick.
fn only_kernel(language: &str) -> &'static str {
    if language == "r" {
        "Only R installations with a kernel (Ark, or IRkernel) are listed."
    } else {
        "Only environments with ipykernel are listed (for a conda env: `conda install -n <env> ipykernel`)."
    }
}

/// "Found renv.lock." or "Found environment.yml (conda env omicverse).",
/// then what to do when it has no kernel.
pub fn found_note(found: &FoundEnvironment) -> String {
    let what = if found.file == found.label {
        format!("Found {}.", found.file)
    } else {
        format!("Found {} ({}).", found.file, found.label)
    };
    match &found.hint {
        Some(hint) => format!("{what} {hint}"),
        None => what,
    }
}

/// Whether to ask on opening: nothing saved, and some kernel to pick.
pub fn worth_asking(setup: &ProjectSetup, specs: &[KernelspecInfo]) -> bool {
    !setup.saved && !specs.is_empty()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    R,
    Python,
}

/// The card while it is open.
#[derive(Clone, Debug, PartialEq)]
struct Dialog {
    setup: ProjectSetup,
    /// Asked unprompted, on opening the project: the way out is Not now.
    first: bool,
    kernels: Vec<KernelspecInfo>,
    /// The kernel picked for each language; "" for automatic.
    r: String,
    python: String,
    documents: DocumentsRunIn,
    history: ChatHistory,
    saving: bool,
    error: Option<String>,
}

/// One project's settings card.
#[derive(Clone)]
pub struct Card {
    wb: Workbench,
    dialog: Signal<Option<Dialog>>,
    menu: Signal<Option<Menu>>,
    env: Signal<String>,
}

thread_local! {
    /// Each project's card, by its workbench.
    static CARDS: RefCell<HashMap<usize, Card>> = RefCell::new(HashMap::new());
}

fn key(wb: &Workbench) -> usize {
    Rc::as_ptr(&wb.window) as usize
}

/// The project's settings and kernels read again (after its packages were
/// set up or saved): the open card shows them.
pub fn refreshed(
    wb: &Workbench,
    setup: Option<ProjectSetup>,
    kernels: Option<Vec<KernelspecInfo>>,
) {
    if let Some(card) = CARDS.with(|c| c.borrow().get(&key(wb)).cloned()) {
        card.edit(|d| {
            if let Some(setup) = setup {
                d.setup = setup;
            }
            if let Some(kernels) = kernels {
                d.kernels = kernels;
            }
        });
    }
}

/// Opens `wb`'s project settings (the title bar menu's Project Settings…).
pub fn show(wb: &Workbench) {
    if let Some(card) = CARDS.with(|c| c.borrow().get(&key(wb)).cloned()) {
        card.read(false);
    }
}

/// Closes `wb`'s project settings, as Not now or Cancel does (the check
/// aid's `settings close`).
pub fn close(wb: &Workbench) {
    if let Some(card) = CARDS.with(|c| c.borrow().get(&key(wb)).cloned()) {
        card.close();
    }
}

impl Card {
    /// Reads the project's settings and kernels; with `ask`, offers the
    /// card when the project has none saved yet (once per project).
    fn read(&self, ask: bool) {
        let (Some(daemon), Some(project)) = (self.wb.daemon(), self.wb.project_path()) else {
            return;
        };
        let setup = daemon.call::<ProjectSetup>(Call::GetProjectSettings {
            path: project.clone(),
        });
        let kernels = daemon.call::<Vec<KernelspecInfo>>(Call::ListProjectKernelspecs {
            path: project.clone(),
        });
        let card = self.clone();
        self.wb.task(async move {
            let (setup, kernels) = (setup.await, kernels.await);
            if card.wb.project_path().as_deref() != Some(&project) {
                return;
            }
            match setup {
                Ok(setup) => {
                    let kernels = kernels.unwrap_or_else(|_| card.wb.kernels.get_untracked());
                    let offer =
                        ask && worth_asking(&setup, &kernels) && !prefs::settings_asked(&project);
                    if offer {
                        prefs::save_settings_asked(&project);
                        card.open(setup, kernels, true);
                    } else if !ask {
                        card.open(setup, kernels, false);
                    }
                }
                Err(err) if !ask => card
                    .wb
                    .notice
                    .problem(format!("Could not read the project's settings: {err:#}")),
                Err(_) => {}
            }
        });
    }

    fn open(&self, setup: ProjectSetup, kernels: Vec<KernelspecInfo>, first: bool) {
        // A language starts as saved ("" for automatic), else as the
        // project runs now, so saving keeps it.
        let initial = |saved: &Option<String>, now: &Option<String>| {
            if setup.saved {
                saved.clone().unwrap_or_default()
            } else {
                now.clone().unwrap_or_default()
            }
        };
        let r = initial(&setup.settings.r, &setup.r);
        let python = initial(&setup.settings.python, &setup.python);
        // Its package files and the R without IRkernel, as today's card
        // reads them on opening.
        crate::panes::packages::project::read_files(&self.wb, true);
        crate::panes::packages::irkernel::load(&self.wb);
        batch(|| {
            self.env.set(setup.settings.env_files.join(", "));
            self.menu.set(None);
            self.dialog.set(Some(Dialog {
                documents: setup.settings.documents,
                history: setup.settings.chat_history,
                setup,
                first,
                kernels,
                r,
                python,
                saving: false,
                error: None,
            }));
        });
    }

    fn close(&self) {
        self.wb.packages.project.card_closed();
        batch(|| {
            self.menu.set(None);
            self.dialog.set(None);
        });
    }

    fn edit(&self, f: impl FnOnce(&mut Dialog)) {
        self.dialog.update(|d| {
            if let Some(d) = d {
                f(d);
            }
        });
    }

    fn save(&self) {
        let (Some(daemon), Some(project)) = (self.wb.daemon(), self.wb.project_path()) else {
            return;
        };
        let Some(dialog) = self.dialog.get_untracked() else {
            return;
        };
        if dialog.saving {
            return;
        }
        let env_files: Vec<String> = self
            .env
            .get_untracked()
            .split(',')
            .map(|f| f.trim().to_string())
            .filter(|f| !f.is_empty())
            .collect();
        let settings = ProjectSettings {
            r: Some(dialog.r.clone()).filter(|k| !k.is_empty()),
            python: Some(dialog.python.clone()).filter(|k| !k.is_empty()),
            documents: dialog.documents,
            env_files,
            chat_history: dialog.history,
        };
        self.edit(|d| d.saving = true);
        let save = daemon.call::<ProjectSetup>(Call::SaveProjectSettings {
            path: project,
            settings,
        });
        let running = !matches!(
            self.wb.session.get_untracked(),
            crate::workbench::Session::None
        );
        let card = self.clone();
        // Save is drawn again as it turns to Saving….
        self.wb.task(async move {
            match save.await {
                Ok(setup) => {
                    // Documents opened from now on start in its kernels.
                    card.wb.setup.set(Some(setup));
                    card.close();
                    card.wb.notice.notice(if running {
                        "Saved in .sandhill/project.toml. New sessions follow it; running ones keep their kernel until restarted."
                    } else {
                        "Saved in .sandhill/project.toml."
                    });
                }
                Err(err) => card.edit(|d| {
                    d.saving = false;
                    d.error = Some(format!("Could not save the project's settings: {err:#}"));
                }),
            }
        });
    }
}

/// `wb`'s settings card, over its project's view; asks once when the
/// project opens without saved settings.
pub fn card(wb: &Workbench) -> AnyElement {
    let card = Card {
        wb: wb.clone(),
        dialog: signal(None),
        menu: signal(None),
        env: signal(String::new()),
    };
    let k = key(wb);
    CARDS.with(|c| c.borrow_mut().insert(k, card.clone()));
    cleanup(move || {
        CARDS.with(|c| c.borrow_mut().remove(&k));
    });
    // Once the folder is open and trusted: the question, if it is worth
    // asking.
    let asked = Rc::new(std::cell::Cell::new(None::<String>));
    let (project, ask) = (wb.project, card.clone());
    effect(move || {
        let info = project.get();
        untracked(|| {
            if let Some(info) = info
                && info.exists
                && info.trusted
                && asked.replace(Some(info.path.clone())).as_deref() != Some(&info.path)
            {
                ask.read(true);
            }
        })
    });
    let dialog = card.dialog;
    when(
        move || dialog.with(Option::is_some),
        move || view_card(&card),
    )
    .into_element()
}

fn language_of(spec: &KernelspecInfo) -> String {
    spec.language.to_ascii_lowercase()
}

fn view_card(card: &Card) -> View {
    let p = wp();
    let close = card.clone();
    on_key("escape", move |_| close.close());
    let backdrop = card.clone();
    let body = card.clone();
    // All but the kernels picked, which their own rows draw
    // ([`kernel_rows`]): a pick closes its list, and a closing list's fade
    // (`look::motion`) takes along what is made again with it, so the other
    // groups flashed.
    let dialog = card.dialog;
    let rest = computed(move || {
        dialog.with(|d| {
            d.as_ref().map(|d| Dialog {
                r: String::new(),
                python: String::new(),
                ..d.clone()
            })
        })
    });
    view()
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .bg(p.scrim)
        .on_press(move || backdrop.close())
        // The card rises once as it opens; its contents change in place.
        .child(
            view()
                .rises_in()
                .child(dynamic(move || rest.get().map(|d| card_body(&body, &d)))),
        )
}

/// The room the card leaves above and below it in the window.
const CARD_MARGIN: f32 = 24.0;

/// R's and Python's rows, each with its list of kernels.
fn kernel_rows(card: &Card, d: &Dialog) -> Vec<AnyElement> {
    let p = wp();
    let mut kernels: Vec<AnyElement> = Vec::new();
    for (menu, id, title) in [(Menu::R, "r", "R"), (Menu::Python, "python", "Python")] {
        let specs: Vec<&KernelspecInfo> =
            d.kernels.iter().filter(|k| language_of(k) == id).collect();
        let chosen = if id == "r" { &d.r } else { &d.python };
        let found: Vec<&FoundEnvironment> =
            d.setup.found.iter().filter(|f| f.language == id).collect();
        let automatic = {
            let found_kernel = found.iter().find(|f| f.kernel.is_some());
            let spec = match found_kernel {
                Some(f) => d
                    .kernels
                    .iter()
                    .find(|k| Some(&k.name) == f.kernel.as_ref()),
                None => specs.first().copied(),
            };
            let shown = spec
                .map(|s| s.display_name.clone())
                .or_else(|| found_kernel.and_then(|f| f.kernel.clone()));
            match (shown, found_kernel) {
                (None, _) => "none installed".to_string(),
                (Some(n), Some(f)) if !n.contains(&f.file) => format!("{n}, from {}", f.file),
                (Some(n), _) => n,
            }
        };
        let mut options: Vec<(String, String)> =
            vec![(String::new(), format!("Automatic: {automatic}"))];
        options.extend(
            specs
                .iter()
                .map(|k| (k.name.clone(), k.display_name.clone())),
        );
        // A saved kernel this machine doesn't have stays listed, so it shows.
        if !chosen.is_empty() && !specs.iter().any(|k| &k.name == chosen) {
            options.push((chosen.clone(), format!("{chosen} (not installed here)")));
        }
        // A package file not yet set up points at its button below.
        let packages = &card.wb.packages.project;
        let mut said: Vec<String> = found
            .iter()
            .map(|f| {
                if f.hint.is_some() && packages.needs_setup(&f.file) {
                    format!(
                        "Found {}. Use Set Up This Project's Packages below.",
                        f.file
                    )
                } else {
                    found_note(f)
                }
            })
            .collect();
        if id == "r" && found.iter().any(|f| f.file == "renv.lock") {
            said.push(
                "Once set up, R starts in the project's folder and uses the project's packages."
                    .into(),
            );
        }
        if said.is_empty() && specs.len() < 2 {
            said.push(only_kernel(id).into());
        }
        let warn = found.iter().any(|f| f.hint.is_some());
        let detail = said.join(" ");
        let row = view()
            .flex_row()
            .items_center()
            .w_full()
            .min_h(move || px(look::row()))
            .gap(px(look::GAP_12))
            .px(px(look::PANE_PAD_X))
            .py(px(look::PANE_PAD_Y))
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(look::GAP_2))
                    .child(text(title))
                    .child((!detail.is_empty()).then(|| {
                        widgets::small(detail.clone(), if warn { p.warn } else { p.muted })
                    })),
            )
            .child(select(card, menu, options, chosen.clone(), id));
        let mut cell = view().w_full().child(row);
        // R installations without IRkernel, each with its install.
        if id == "r" {
            use crate::panes::packages::irkernel;
            for offer in card.wb.packages.irkernel.list.get() {
                let wb = card.wb.clone();
                cell = cell.child(
                    view()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .gap(px(look::GAP_12))
                        .px(px(look::PANE_PAD_X))
                        .pb(px(look::PANE_PAD_Y))
                        .child(
                            widgets::small(
                                format!(
                                    "{} ({}) has no IRkernel.",
                                    irkernel::r_name(&offer),
                                    irkernel::r_place(&offer)
                                ),
                                p.muted,
                            )
                            .flex_1()
                            .min_w(px(0.0)),
                        )
                        .child(
                            widgets::button("Install IRkernel…", None, Kind::Plain, Size::Card)
                                .test_id("settings-install-irkernel")
                                .on_press(move || irkernel::ask_install(&wb, offer.clone())),
                        ),
                );
            }
        }
        kernels.push(cell.into_element());
    }
    kernels
}

fn card_body(card: &Card, d: &Dialog) -> View {
    let p = wp();
    let path = card.wb.project_path().unwrap_or_default();
    let name = path
        .rsplit('/')
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or("the project")
        .to_string();
    let host = card.wb.host.clone();
    let kernels = card.clone();
    let tabs = |labels: [&str; 2], on: usize, set: fn(&mut Dialog, usize)| {
        let c = card.clone();
        widgets::choice_tabs(&labels, Some(on), move |i| c.edit(|d| set(d, i)))
    };
    let documents = tabs(
        ["Their folder", "Project folder"],
        usize::from(d.documents == DocumentsRunIn::Project),
        |d, i| {
            d.documents = if i == 0 {
                DocumentsRunIn::Document
            } else {
                DocumentsRunIn::Project
            }
        },
    );
    let history = tabs(
        ["With the project", "On this device"],
        usize::from(d.history == ChatHistory::Machine),
        |d, i| {
            d.history = if i == 0 {
                ChatHistory::Project
            } else {
                ChatHistory::Machine
            }
        },
    );
    let submit = card.clone();
    let running = vec![
        widgets::settings_row(
            "Notebooks and Quarto run in",
            Some("Their own folder is what quarto render does. The Console and scripts run in the project's folder."),
        )
        .child(documents)
        .into_element(),
        widgets::settings_row(
            "Env files",
            Some("NAME=value lines new R and Python sessions start with, comma-separated. Missing files are skipped."),
        )
        .child(
            view().w(px(200.0)).flex_shrink_0().child(
                widgets::on_escape(widgets::field(card.env, "none"), {
                    let c = card.clone();
                    move || c.close()
                })
                    .test_id("settings-env")
                    .on_submit(move |_: &str| submit.save()),
            ),
        )
        .into_element(),
    ];
    let ai = vec![
        widgets::settings_row(
            "Conversations are kept",
            Some(if d.history == ChatHistory::Project {
                "In .sandhill/agents/, so they go with the folder to another computer and go on there. Git ignores them."
            } else {
                "They stay on the device the project is on."
            }),
        )
        .child(history)
        .into_element(),
    ];
    let (cancel, save) = (card.clone(), card.clone());
    // Never taller than the window, whose opening size is two thirds of
    // the screen (Juanjose's design for the window, 2026-11-28): the groups
    // scroll, the title and the buttons stay in view.
    let layout = card.wb.layout;
    let mut body = view()
        .w(px(look::CARD_FORM_WIDTH))
        .max_w(percentage(0.95))
        .max_h(move || px((layout.window.get().1 - 2.0 * CARD_MARGIN).max(200.0)))
        .gap(px(look::GAP_12))
        .p(px(look::CARD_PAD))
        .on_float()
        .test_id("settings-card")
        .on_press(|| {})
        // The project's icon beside its title, as the quit card has the
        // crane.
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_12))
                .child(picture(
                    &super::project_icon(&host, &path),
                    look::icon_large,
                ))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(look::GAP_2))
                        .child(widgets::dialog_title(if d.first {
                            format!("Which R and Python should {name} use?")
                        } else {
                            "Project Settings".to_string()
                        }))
                        .child(
                            widgets::line(format!("{name} · {}", host_label(&host)))
                                .text_size(move || px(look::small()))
                                .text_color(p.muted),
                        ),
                ),
        );
    if let Some(problem) = &d.setup.problem {
        body = body.child(text(format!("Couldn't read the file: {problem}")).text_color(p.err));
    }
    body = body.child(
        scroll().flex_shrink(1.0).min_h(px(0.0)).child(
            view()
                .gap(px(look::GAP_12))
                .child(dynamic(move || {
                    let rows = kernels.dialog.get().map(|d| kernel_rows(&kernels, &d))?;
                    Some(widgets::settings_group("Kernels", rows))
                }))
                .child(crate::panes::packages::project::settings_group(&card.wb))
                .child(widgets::settings_group("Running", running))
                .child(widgets::settings_group("AI", ai)),
        ),
    );
    if let Some(e) = &d.error {
        body = body.child(text(e.clone()).text_color(p.err));
    }
    body.child(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(
                widgets::small(
                    "Saved in .sandhill/project.toml. Commit it to share these with collaborators.",
                    p.muted,
                )
                .flex_1()
                .min_w(px(0.0)),
            )
            .child(
                widgets::button(
                    if d.first { "Not now" } else { "Cancel" },
                    None,
                    Kind::Plain,
                    Size::Card,
                )
                .test_id("settings-cancel")
                .on_press(move || cancel.close()),
            )
            .child(
                widgets::enabled(
                    widgets::button("Save", None, Kind::Primary, Size::Card),
                    !d.saving && !card.wb.packages.project.active(),
                )
                .test_id("settings-save")
                .on_press(move || save.save()),
            ),
    )
}

/// A kernel choice: the round picker the Console uses, its list below it
/// in an overlay anchored to the picker, as the app's other menus are, so
/// it is drawn above the rows after it and the card's section and scroll
/// area don't cut it (Juanjose, 2026-12-14: the R list sat under the
/// "Install IRkernel…" rows and the Python list under the next section).
fn select(
    card: &Card,
    menu: Menu,
    options: Vec<(String, String)>,
    chosen: String,
    language: &str,
) -> View {
    let p = wp();
    let shown = options
        .iter()
        .find(|(value, _)| *value == chosen)
        .map(|(_, label)| label.clone())
        .unwrap_or_default();
    let lead = match language {
        "r" => "lang/r",
        _ => "lang/python",
    };
    let toggle = card.menu;
    let anchor = element_ref();
    let trigger = view()
        .flex_row()
        .items_center()
        .max_w(px(240.0))
        .h(move || px(look::control_row()))
        .gap(px(look::GAP_4))
        .pl(px(look::GAP_6))
        .pr(px(look::GAP_8))
        .rounded_full()
        .bg(p.cap_bg)
        .hover(move |s| s.bg(p.ink(look::BUTTON_HOVER)))
        .element_ref(&anchor)
        .test_id(&format!("settings-{language}"))
        .child(picture(lead, look::icon))
        .child(widgets::line(shown).text_size(move || px(look::label())))
        .child(icon("chevron.down", look::icon_small, p.muted))
        .on_press(move || toggle.update(|m| *m = if *m == Some(menu) { None } else { Some(menu) }));
    let (card, language) = (card.clone(), language.to_string());
    // The list alone follows whether it is open: the card isn't made again
    // for it.
    let list = move || {
        // The one kernel picker's list (`panes::kernels::picker`): each
        // kernel with its language's mark, the chosen one tinted with its
        // check at the right.
        let mut list =
            crate::panes::kernels::picker::surface().test_id(&format!("settings-{language}-menu"));
        for (ix, (value, label)) in options.iter().cloned().enumerate() {
            let c = card.clone();
            list = list.child(crate::panes::kernels::picker::row(
                crate::panes::kernels::picker::Row {
                    picked: value == chosen,
                    language: language.clone(),
                    name: label,
                    test_id: format!("settings-{language}-{ix}"),
                    ..Default::default()
                },
                move || {
                    let value = value.clone();
                    c.edit(|d| match menu {
                        Menu::R => d.r = value,
                        Menu::Python => d.python = value,
                    });
                    c.menu.set(None);
                },
            ));
        }
        // A press elsewhere closes it; one on the picker toggles it.
        overlay()
            .anchor(&anchor)
            .placement(Placement::Bottom)
            .align(Align::End)
            .offset(px(look::GAP_2))
            .on_press_outside(move |_: &Point<Points>| toggle.set(None))
            .child(list)
    };
    view()
        .relative()
        .flex_shrink_0()
        .child(trigger)
        .child(when(move || toggle.get() == Some(menu), list))
}

#[cfg(test)]
mod tests {
    use super::{found_note, worth_asking};
    use sandhill_proto::{FoundEnvironment, KernelspecInfo, ProjectSettings, ProjectSetup};

    mod lists {
        use std::time::Duration;

        use nsh_core::prelude::*;
        use nsh_testing::Headless;
        use sandhill_proto::{
            ChatHistory, DocumentsRunIn, KernelspecInfo, ProjectSettings, ProjectSetup,
            RWithoutIrkernel,
        };

        use super::super::{Card, Dialog, view_card};
        use crate::workbench::Workbench;

        fn spec(name: &str, shown: &str, language: &str) -> KernelspecInfo {
            serde_json::from_value(serde_json::json!({
                "name": name, "display_name": shown, "language": language,
            }))
            .unwrap()
        }

        /// The card as Juanjose saw it (2026-12-14): two R kernels, an R
        /// without IRkernel under them, two Pythons.
        #[component]
        fn Shown() -> impl IntoElement {
            let wb = Workbench::new("local".into());
            let offer: RWithoutIrkernel = serde_json::from_value(serde_json::json!({
                "r": "/usr/bin/R", "version": "4.6.2", "plan": "Install IRkernel into it.",
            }))
            .unwrap();
            wb.packages.irkernel.list.set(vec![offer]);
            let dialog = Dialog {
                setup: ProjectSetup {
                    settings: ProjectSettings::default(),
                    saved: false,
                    problem: None,
                    found: Vec::new(),
                    r: None,
                    python: None,
                },
                first: true,
                kernels: vec![
                    spec("ark", "R 4.6.2 · Ark", "R"),
                    spec("ir", "R 4.6.2 · IRkernel", "R"),
                    spec("python3", "Python 3.12 (simple)", "python"),
                    spec("tests", "Python 3.9 (tests)", "python"),
                ],
                r: String::new(),
                python: String::new(),
                documents: DocumentsRunIn::default(),
                history: ChatHistory::default(),
                saving: false,
                error: None,
            };
            let card = Card {
                wb,
                dialog: signal(Some(dialog)),
                menu: signal(None),
                env: signal(String::new()),
            };
            view().size_full().child(view_card(&card))
        }

        /// Juanjose, 2026-12-14: the R list opened under the "Install
        /// IRkernel…" row after it, and the Python list was cut by its
        /// section and hidden under the next. Each list is above
        /// everything in the card now, and nothing cuts it.
        #[test]
        fn an_open_list_is_above_the_rows_after_it_and_not_cut() {
            let limit = Duration::from_secs(10);
            let mut config = nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Shown>());
            config.environment.os = nsh_core::platform::Os::MacOs;
            config.viewport = nsh_core::geometry::size(px(1100.0), px(800.0));
            let mut app = Headless::start(config).unwrap();
            app.wait_for_within("id:settings-r", limit).unwrap();

            app.press("id:settings-r").unwrap();
            app.wait_for_within("id:settings-r-menu", limit).unwrap();
            let at = |app: &Headless, id: &str| {
                app.screen()
                    .layout(&format!("id:{id}"))
                    .unwrap()
                    .unwrap_or_else(|| panic!("{id} is not drawn"))
            };
            let list = at(&app, "settings-r-menu");
            assert!(!list.clipped, "the R list is cut");
            let install = at(&app, "settings-install-irkernel").bounds;
            let (lb, ib) = (list.bounds, install);
            let overlap = lb.origin.y.0 < ib.origin.y.0 + ib.size.height.0
                && ib.origin.y.0 < lb.origin.y.0 + lb.size.height.0
                && lb.origin.x.0 < ib.origin.x.0 + ib.size.width.0
                && ib.origin.x.0 < lb.origin.x.0 + lb.size.width.0;
            assert!(
                overlap,
                "the list {lb:?} and the button {ib:?} don't meet here"
            );
            // The button under the list can't be pressed through it...
            let through = app.press("id:settings-install-irkernel");
            let rows = [
                "Automatic: R 4.6.2 · Ark",
                "R 4.6.2 · Ark",
                "R 4.6.2 · IRkernel",
            ];
            assert!(
                through.as_ref().is_err_and(|e| e.contains("is covered")
                    && rows
                        .iter()
                        .any(|row| e.contains(&format!("reaches `{row}`")))),
                "the Install IRkernel… button is over the list: {through:?}"
            );
            // ...and every row of the list can.
            for row in ["settings-r-0", "settings-r-1", "settings-r-2"] {
                assert!(!at(&app, row).clipped, "{row} is cut");
            }
            app.press("id:settings-r-2").unwrap();
            assert!(!app.screen().matches("id:settings-r-menu").unwrap());

            app.press("id:settings-python").unwrap();
            app.wait_for_within("id:settings-python-menu", limit)
                .unwrap();
            assert!(
                !at(&app, "settings-python-menu").clipped,
                "the Python list is cut"
            );
            for row in [
                "settings-python-0",
                "settings-python-1",
                "settings-python-2",
            ] {
                assert!(!at(&app, row).clipped, "{row} is cut");
            }
            app.press("id:settings-python-2").unwrap();
            assert!(!app.screen().matches("id:settings-python-menu").unwrap());

            // A list opens and closes over the card as it stands, whether
            // one is picked or not: what was made again with it flashed
            // (2027-01-01).
            for closes in ["id:settings-r", "id:settings-r-1"] {
                let gone = crate::look::motion::tests::gone_during(&mut app, |app| {
                    app.press("id:settings-r").unwrap();
                    app.wait_for_within("id:settings-r-menu", limit).unwrap();
                    app.press(closes).unwrap();
                    app.wait_for_gone("id:settings-r-menu", limit).unwrap();
                });
                assert!(gone.is_empty(), "{closes}: {gone:?} went with the list");
            }
        }
    }

    #[test]
    fn notes_what_the_folder_suggests() {
        let found = FoundEnvironment {
            language: "python".into(),
            file: "environment.yml".into(),
            label: "conda env omicverse".into(),
            kernel: None,
            hint: Some("Install ipykernel in it.".into()),
        };
        assert_eq!(
            found_note(&found),
            "Found environment.yml (conda env omicverse). Install ipykernel in it."
        );
        let renv = FoundEnvironment {
            language: "r".into(),
            file: "renv.lock".into(),
            label: "renv.lock".into(),
            kernel: Some("ark".into()),
            hint: None,
        };
        assert_eq!(found_note(&renv), "Found renv.lock.");
        let setup = ProjectSetup {
            settings: ProjectSettings::default(),
            saved: false,
            problem: None,
            found: Vec::new(),
            r: None,
            python: None,
        };
        let spec: KernelspecInfo = serde_json::from_value(serde_json::json!({
            "name": "python3", "display_name": "Python 3", "language": "python"
        }))
        .unwrap();
        assert!(worth_asking(&setup, &[spec]));
        assert!(!worth_asking(&setup, &[]));
    }
}
