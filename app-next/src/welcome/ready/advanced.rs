//! R and Python → Advanced (`app/src/welcome/start_screen/quick_tools/advanced.rs`):
//! the runtime choice, install tools and sources, the suggested tool,
//! Bioconductor releases, and Install Without Asking.

use std::cell::Cell;
use std::rc::Rc;

use nsh_core::prelude::*;

use super::lasting;
use sandhill_proto::{Call, InstallPrefs, InstallTool, QuickReadiness, SourceInfo, SourcePrefs};

use super::super::Welcome;
use super::super::widgets::{self, Kind};
use super::{boxed, btn, disclosure_icon, environment, row, row_d, section_title, tools_box};
use crate::look;

#[derive(Clone)]
pub(super) struct State {
    open: Signal<bool>,
    sources: Signal<Option<Result<Vec<SourceInfo>, String>>>,
    /// Reading the sources; `Some(true)` while they are checked again.
    loading: Signal<Option<bool>>,
    generation: Rc<Cell<u64>>,
}

impl State {
    pub(super) fn new() -> Self {
        State {
            open: signal(false),
            sources: signal(None),
            loading: signal(None),
            generation: Rc::default(),
        }
    }

    /// Another device: its sources are read afresh; the section stays as
    /// open as it was.
    pub(super) fn leave_device(&self) {
        self.generation.set(self.generation.get() + 1);
        batch(|| {
            self.sources.set(None);
            self.loading.set(None);
        });
    }
}

/// The kinds of package source, in the order shown.
const KINDS: [(&str, &str); 4] = [
    ("cran", "CRAN"),
    ("bioconductor", "Bioconductor"),
    ("conda", "conda-forge and bioconda"),
    ("pypi", "PyPI"),
];

/// The tools offered for each language, Automatic first.
const TOOLS: [(&str, &str, &[InstallTool]); 2] = [
    ("r", "R", &[InstallTool::R, InstallTool::Conda]),
    (
        "python",
        "Python",
        &[InstallTool::Conda, InstallTool::Uv, InstallTool::Pip],
    ),
];

fn kind_label(kind: &str) -> &str {
    KINDS
        .iter()
        .find(|(id, _)| *id == kind)
        .map_or(kind, |(_, label)| *label)
}

/// The preference for `kind`.
fn source_pref<'a>(sources: &'a mut SourcePrefs, kind: &str) -> Option<&'a mut String> {
    match kind {
        "cran" => Some(&mut sources.cran),
        "bioconductor" => Some(&mut sources.bioconductor),
        "conda" => Some(&mut sources.conda),
        "pypi" => Some(&mut sources.pypi),
        _ => None,
    }
}

/// "answered in 120 ms", "not answering", or nothing before a check.
fn timing(works: bool, ms: Option<u32>) -> Option<String> {
    match (works, ms) {
        (false, _) => Some("not answering".into()),
        (true, Some(ms)) => Some(format!("{ms} ms")),
        (true, None) => None,
    }
}

/// The line under a kind: what is used now and why.
fn source_status(info: &SourceInfo) -> String {
    let chosen = info.options.iter().find(|option| option.url == info.chosen);
    let name = chosen.map_or(info.chosen.as_str(), |option| option.name.as_str());
    let speed = chosen
        .and_then(|option| timing(option.works, option.ms))
        .map(|speed| format!(" ({speed})"))
        .unwrap_or_default();
    if info.automatic {
        format!("Automatic: {name}{speed}, the fastest that works.")
    } else {
        format!("Always {name}{speed}.")
    }
}

impl Welcome {
    /// Reads the sources when Advanced is open and they aren't read yet.
    pub(super) fn quick_load_advanced(&self) {
        let state = &self.ready.advanced;
        if state.open.get_untracked()
            && state.sources.with_untracked(Option::is_none)
            && state.loading.get_untracked().is_none()
        {
            self.quick_list_sources(false);
        }
    }

    /// Advanced's heading: opens or closes it.
    pub(super) fn quick_toggle_advanced(&self) {
        let state = &self.ready.advanced;
        state.open.set(!state.open.get_untracked());
        self.quick_load_advanced();
    }

    /// `check`: each source is asked again now, not from the day's check.
    fn quick_list_sources(&self, check: bool) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let state = self.ready.advanced.clone();
        if state.loading.get_untracked().is_some() {
            return;
        }
        state.loading.set(Some(check));
        let generation = state.generation.get();
        let read = daemon.call::<Vec<SourceInfo>>(Call::ListSources { check });
        lasting(async move {
            let read = read.await;
            if state.generation.get() == generation {
                batch(|| {
                    state.loading.set(None);
                    state
                        .sources
                        .set(Some(read.map_err(|error| format!("{error:#}"))));
                });
            }
        });
    }

    /// Saves a choice of this device's install settings; the reply is the
    /// settings as saved.
    fn quick_save_prefs(&self, call: Call, sources: bool) {
        let Some(daemon) = self.quick_daemon() else {
            return;
        };
        let q = &self.ready;
        if q.setting_prefs.get_untracked() {
            return;
        }
        batch(|| {
            q.setting_prefs.set(true);
            q.prefs_error.set(None);
        });
        let saved = daemon.call::<InstallPrefs>(call);
        let w = self.clone();
        lasting(async move {
            let saved = saved.await;
            let q = &w.ready;
            q.setting_prefs.set(false);
            match saved {
                Ok(prefs) => {
                    q.readiness.update(|r| {
                        if let Some(Ok(found)) = r {
                            found.prefs = prefs;
                        }
                    });
                    if sources {
                        // The source in use changed: read them again.
                        let state = &q.advanced;
                        state.generation.set(state.generation.get() + 1);
                        batch(|| {
                            state.loading.set(None);
                            state.sources.set(None);
                        });
                        w.quick_list_sources(false);
                    }
                }
                Err(error) => q.prefs_error.set(Some(format!("{error:#}"))),
            }
        });
    }

    /// `value`: `auto`, or a source's URL.
    fn quick_set_source(&self, kind: &'static str, value: String) {
        let Some(found) = self.ready.found_now() else {
            return;
        };
        let mut sources = found.prefs.sources.clone();
        let Some(pref) = source_pref(&mut sources, kind) else {
            return;
        };
        *pref = value;
        self.quick_save_prefs(Call::SetSources { sources }, true);
    }
}

/// Advanced, closed under its heading until opened.
pub(super) fn section(w: &Welcome, found: &QuickReadiness, busy: bool) -> View {
    let q = &w.ready;
    let open = q.advanced.open.get();
    let toggle = w.clone();
    let head = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_6))
        .px(px(look::PANE_PAD_X))
        .pt(px(look::GAP_12))
        .cursor_pointer()
        .test_id("quick-advanced")
        .on_press(move || toggle.quick_toggle_advanced())
        .child(disclosure_icon(open))
        .child(section_title("Advanced"));
    let section = view().gap(px(look::GAP_6)).child(head);
    if !open {
        return section;
    }
    let busy = busy || q.setting_prefs.get();
    section
        .child(environment::mode_choices(w, found, busy, "advanced-mode"))
        .child(tools_box(found))
        .child(boxed(source_rows(w, busy)))
        .child(boxed(tool_rows(w, found, busy)))
        .child(boxed(bioconductor_rows(w)))
        .child(boxed(vec![prefs_row(w, found)]))
}

fn choice_row() -> View {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(look::GAP_6))
        .px(px(look::PANE_PAD_X))
        .pb(px(look::PANE_PAD_Y))
}

fn source_rows(w: &Welcome, busy: bool) -> Vec<AnyElement> {
    let state = &w.ready.advanced;
    let loading = state.loading.get();
    let again = w.clone();
    let mut rows = vec![
        row_d(
            "Where packages come from",
            "Sandhill picks the fastest source that works, checked once a day, including the mirrors in mainland China. Choose one to always use it.",
        )
        .child(
            btn(
                if loading == Some(true) {
                    "Checking…"
                } else {
                    "Check Again"
                },
                Kind::Plain,
                loading.is_none(),
            )
            .test_id("quick-sources-check")
            .on_press(move || again.quick_list_sources(true)),
        )
        .into_element(),
    ];
    let infos = match state.sources.get() {
        None => {
            rows.push(row("Checking the sources…", None).into_element());
            return rows;
        }
        Some(Err(error)) => {
            rows.push(row_d("Couldn't check the sources", error).into_element());
            return rows;
        }
        Some(Ok(infos)) => infos,
    };
    for (kind, _) in KINDS {
        let Some(info) = infos.iter().find(|info| info.kind == kind) else {
            continue;
        };
        let automatic = info.automatic;
        let auto = w.clone();
        let mut choices = choice_row().child(
            btn(
                "Automatic",
                if automatic {
                    Kind::Primary
                } else {
                    Kind::Plain
                },
                !busy && !automatic,
            )
            .test_id(&format!("source-{kind}-auto"))
            .on_press(move || auto.quick_set_source(kind, "auto".into())),
        );
        for (ix, option) in info.options.iter().enumerate() {
            let chosen = !automatic && option.url == info.chosen;
            let name = match timing(option.works, option.ms) {
                Some(speed) => format!("{} · {speed}", option.name),
                None => option.name.clone(),
            };
            let (pick, url) = (w.clone(), option.url.clone());
            choices = choices.child(
                btn(
                    &name,
                    if chosen { Kind::Primary } else { Kind::Plain },
                    !busy && !chosen && option.works,
                )
                .test_id(&format!("source-{kind}-{ix}"))
                .on_press(move || pick.quick_set_source(kind, url.clone())),
            );
        }
        rows.push(
            view()
                .child(row_d(
                    kind_label(&info.kind).to_owned(),
                    source_status(info),
                ))
                .child(choices)
                .into_element(),
        );
    }
    if let Some(proxy) = infos.iter().find_map(|info| info.proxy.as_ref()) {
        rows.push(
            row_d(
                "Proxy",
                format!("Downloads go through the system's proxy, {proxy}."),
            )
            .into_element(),
        );
    }
    rows
}

fn tool_rows(w: &Welcome, found: &QuickReadiness, busy: bool) -> Vec<AnyElement> {
    let mut rows = vec![
        row_d(
            "Suggested tool",
            "The tool shown first when Sandhill plans an install, if it suits the environment. Every plan still lets you pick another.",
        )
        .into_element(),
    ];
    for (language, name, tools) in TOOLS {
        let preferred = found
            .prefs
            .preferred_tools
            .iter()
            .find(|choice| choice.language == language)
            .map(|choice| choice.tool);
        let mut choices = choice_row().child(text(name).flex_shrink_0());
        for tool in std::iter::once(None).chain(tools.iter().copied().map(Some)) {
            let chosen = preferred == tool;
            let save = w.clone();
            choices = choices.child(
                btn(
                    tool.map_or("Automatic", InstallTool::label),
                    if chosen { Kind::Primary } else { Kind::Plain },
                    !busy && !chosen,
                )
                .test_id(&format!(
                    "suggested-{language}-{}",
                    tool.map_or("auto", InstallTool::id)
                ))
                .on_press(move || {
                    save.quick_save_prefs(
                        Call::SetPreferredTool {
                            language: language.into(),
                            tool,
                        },
                        false,
                    )
                }),
            );
        }
        rows.push(choices.into_element());
    }
    rows
}

/// Each R's Bioconductor release, shown, not chosen.
fn bioconductor_rows(w: &Welcome) -> Vec<AnyElement> {
    let mut rows = vec![
        row_d(
            "Bioconductor release",
            "Each R has its own Bioconductor release. It follows the R version: BiocManager picks the release made for that R, so it moves up when R is upgraded.",
        )
        .into_element(),
    ];
    let cards = match w.ready.cards.list.get() {
        Some(Ok(cards)) => cards,
        Some(Err(_)) => return rows,
        None => {
            rows.push(row("Looking for R…", None).into_element());
            return rows;
        }
    };
    let mut any = false;
    for card in cards.iter().filter(|card| card.language == "r") {
        any = true;
        rows.push(
            row_d(
                card.name.clone(),
                match &card.bioconductor {
                    Some(release) => format!("Bioconductor {release}"),
                    None => "Bioconductor isn't set up for this R yet.".into(),
                },
            )
            .into_element(),
        );
    }
    if !any {
        rows.push(row("No R found", None).into_element());
    }
    rows
}

fn prefs_row(w: &Welcome, found: &QuickReadiness) -> AnyElement {
    let q = &w.ready;
    let name = "Install Without Asking";
    let usable = !q.setting_prefs.get()
        && !q.checking.get()
        && !q.busy()
        && q.reviewing.with(Option::is_none);
    let save = w.clone();
    let switch = widgets::switch(found.prefs.without_asking, usable, name, move |on| {
        save.quick_save_prefs(Call::SetInstallPrefs { without_asking: on }, false)
    })
    .test_id("quick-without-asking");
    view()
        .child(
            row_d(
                name,
                "Only installs that use the same folder and tool as last time can run without asking. Add Packages always shows a plan.",
            )
            .child(switch),
        )
        .child(
            q.prefs_error
                .get()
                .map(|error| row_d("Couldn't save this choice", error)),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use sandhill_proto::{SourceInfo, SourceOption, SourcePrefs};

    use super::{source_pref, source_status};

    fn info(automatic: bool, chosen: &str) -> SourceInfo {
        SourceInfo {
            kind: "cran".into(),
            chosen: chosen.into(),
            automatic,
            options: vec![
                SourceOption {
                    name: "CRAN, worldwide".into(),
                    url: "https://cloud.r-project.org".into(),
                    ms: Some(420),
                    works: true,
                },
                SourceOption {
                    name: "Tsinghua University, China".into(),
                    url: "https://mirrors.tuna.tsinghua.edu.cn/CRAN".into(),
                    ms: None,
                    works: false,
                },
            ],
            proxy: None,
        }
    }

    #[test]
    fn the_status_names_the_source_and_its_speed() {
        assert_eq!(
            source_status(&info(true, "https://cloud.r-project.org")),
            "Automatic: CRAN, worldwide (420 ms), the fastest that works."
        );
        assert_eq!(
            source_status(&info(false, "https://mirrors.tuna.tsinghua.edu.cn/CRAN")),
            "Always Tsinghua University, China (not answering)."
        );
    }

    #[test]
    fn each_kind_changes_its_own_preference() {
        let mut sources = SourcePrefs::default();
        *source_pref(&mut sources, "pypi").unwrap() = "https://pypi.org/simple".into();
        assert_eq!(sources.pypi, "https://pypi.org/simple");
        assert_eq!(sources.cran, "auto");
        assert!(source_pref(&mut sources, "other").is_none());
    }
}
