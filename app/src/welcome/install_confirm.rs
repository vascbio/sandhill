//! The review shown before Sandhill changes R, Python or their packages
//! (`app/src/install_confirm.rs`): what it will do and why, each package,
//! the tool and folder choices, notes, the exact command with Copy, or why
//! it can't run (with Free Up Space when the disk is full), then Cancel and
//! the verb (Remove in red).
//!
//! Its callers are the Packages pane (phase 3), R and Python and the
//! guided work (phase 6) and the uninstall page: none is in Sandhill
//! yet, so this is the card and its rules, ready for them. The project
//! setup, environment and copy reviews and the job progress line come
//! with those callers.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    FailureFix, InstallPrefs, InstallTarget, InstallTool, InstallToolInfo, NewRuntime,
    PackageAction, PackageChange, PackagePlan, RuntimePlan,
};

use super::widgets::{self, Kind, Size, wp};
use crate::look;

/// A plan the daemon is working out, has made, or couldn't make.
#[derive(Clone, Debug, PartialEq)]
pub enum Review<T> {
    Planning,
    Ready(T),
    Error(String),
}

impl<T, E: std::fmt::Display> From<Result<T, E>> for Review<T> {
    fn from(result: Result<T, E>) -> Self {
        match result {
            Ok(plan) => Self::Ready(plan),
            Err(error) => Self::Error(format!("{error:#}")),
        }
    }
}

/// A choice made in the card: another tool, or another R library.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    Tool(InstallTool),
    Folder(String),
}

impl Choice {
    pub fn apply(self, change: &mut PackageChange) {
        match self {
            Self::Tool(tool) => change.tool = Some(tool),
            Self::Folder(folder) => {
                if let InstallTarget::R { library, .. } = &mut change.target {
                    *library = folder;
                }
            }
        }
    }
}

/// Use a prior library only if this is the same R and the folder is still
/// a choice.
pub fn r_target(r: String, libraries: &[String], prefs: &InstallPrefs) -> InstallTarget {
    let library = prefs
        .last_for("r")
        .and_then(|last| match &last.target {
            InstallTarget::R { r: old, library } if *old == r && libraries.contains(library) => {
                Some(library)
            }
            _ => None,
        })
        .or_else(|| libraries.first())
        .cloned()
        .unwrap_or_default();
    InstallTarget::R { r, library }
}

/// Never carry unattended approval over to a different target or tool.
pub fn automatic_tool(change: &PackageChange, prefs: &InstallPrefs) -> Option<InstallTool> {
    if !prefs.without_asking || change.action != PackageAction::Install {
        return None;
    }
    prefs
        .last_for(change.target.language())
        .filter(|last| last.target == change.target)
        .map(|last| last.tool)
}

pub fn tool_name(tool: &InstallToolInfo) -> &str {
    if tool.tool == InstallTool::Conda {
        std::path::Path::new(&tool.path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(tool.tool.label())
    } else {
        tool.tool.label()
    }
}

fn package_tool(plan: &PackagePlan) -> &str {
    plan.change.tool.map_or("", |selected| {
        plan.tools
            .iter()
            .find(|info| info.tool == selected)
            .map_or(selected.label(), tool_name)
    })
}

/// "DESeq2", "DESeq2 and edgeR", "DESeq2, edgeR and limma".
pub fn names(items: &[String]) -> String {
    match items.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, before)) => format!("{} and {last}", before.join(", ")),
        None => "packages".into(),
    }
}

pub fn auto_notice(plan: &PackagePlan) -> String {
    format!(
        "Installed {} in {} with {}.",
        names(&plan.change.packages),
        plan.folder,
        package_tool(plan),
    )
}

pub fn verb(action: PackageAction) -> &'static str {
    match action {
        PackageAction::Install => "Install",
        PackageAction::Update => "Update",
        PackageAction::Remove => "Remove",
    }
}

pub fn progress_title(change: &PackageChange) -> String {
    let action = match change.action {
        PackageAction::Install => "Installing",
        PackageAction::Update => "Updating",
        PackageAction::Remove => "Removing",
    };
    format!("{action} {}", names(&change.packages))
}

pub fn runtime_name(runtime: &NewRuntime) -> String {
    match runtime {
        NewRuntime::RFromCran => "R from CRAN".into(),
        NewRuntime::RFromHomebrew => "R from Homebrew".into(),
        NewRuntime::RConda { .. } => "R and IRkernel in a conda environment".into(),
        NewRuntime::PythonConda { python, .. } | NewRuntime::PythonUv { python, .. } => {
            format!("Python {python} and ipykernel")
        }
        NewRuntime::GuidedOmicverse | NewRuntime::GuidedOmicverseRepair => {
            "sandhill-omicverse".into()
        }
        NewRuntime::GuidedOmicverseScCoda => "the scCODA add-on".into(),
        NewRuntime::Miniforge => "Miniforge".into(),
    }
}

pub fn runnable(plan: &PackagePlan) -> bool {
    plan.refused.is_none() && !plan.command.is_empty()
}

pub(crate) fn needs_space(fix: &Option<FailureFix>) -> bool {
    matches!(fix, Some(FailureFix::FreeUpSpace))
}

/// What the card's buttons do, given by its caller.
#[derive(Clone)]
pub struct Actions {
    pub cancel: Rc<dyn Fn()>,
    pub run: Rc<dyn Fn()>,
    /// Free Up Space: Resources and Storage.
    pub space: Rc<dyn Fn()>,
    /// A tool or folder chosen for plan `n`.
    pub pick: Rc<dyn Fn(usize, Choice)>,
}

// ---- Drawing -----------------------------------------------------------

pub(crate) fn line(s: impl Into<String>, color: AdaptiveColor) -> Text {
    text(s.into()).text_color(color)
}

pub(crate) fn body() -> View {
    view()
        .min_w(px(0.0))
        .gap(px(look::GAP_6))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .text_size(move || px(look::small()))
}

pub(crate) fn small_button(label: &str, kind: Kind, act: Rc<dyn Fn()>) -> View {
    widgets::button(label, None, kind, Size::Card).on_press(move || act())
}

/// The exact command in the code font, with Copy.
pub fn command_block(command: &str) -> View {
    let p = wp();
    let copied = command.to_owned();
    view()
        .min_w(px(0.0))
        .gap(px(look::GAP_4))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(line("Command", p.muted))
                .child(
                    widgets::button("Copy", None, Kind::Plain, Size::Card)
                        .test_id("install-copy-command")
                        .on_press(move || {
                            drop(set_clipboard_text(copied.clone()));
                        }),
                ),
        )
        .child(
            view()
                .min_w(px(0.0))
                .p(px(look::GAP_8))
                .rounded(px(look::CONTROL_RADIUS))
                .bg(p.ink(look::ROW_HOVER))
                .child(
                    text(command.to_owned())
                        .font_family(look::mono_family)
                        .text_size(move || px(look::small())),
                ),
        )
}

/// What runs, or why it can't, with Free Up Space when the disk is full.
pub(crate) fn command_or_refusal(
    command: &str,
    refused: Option<&str>,
    space: Option<Rc<dyn Fn()>>,
) -> View {
    let p = wp();
    let mut v = view().min_w(px(0.0)).gap(px(look::GAP_6));
    if let Some(why) = refused {
        v = v.child(line(why.to_owned(), p.err));
        if let Some(space) = space {
            v = v.child(
                view()
                    .flex_row()
                    .child(small_button("Free Up Space", Kind::Plain, space)),
            );
        }
    } else if !command.is_empty() {
        v = v.child(command_block(command));
    }
    v
}

/// Cancel, then the verb when there is something to run; Remove is red.
fn buttons(action: PackageAction, can_run: bool, a: &Actions) -> View {
    let mut row = vec![small_button("Cancel", Kind::Plain, a.cancel.clone())];
    if can_run {
        let kind = if action == PackageAction::Remove {
            Kind::Danger
        } else {
            Kind::Primary
        };
        row.push(small_button(verb(action), kind, a.run.clone()).test_id("install-run"));
    }
    widgets::dialog_buttons(row)
}

fn status_row(message: Text, a: &Actions) -> View {
    body()
        .child(message)
        .child(widgets::dialog_buttons(vec![small_button(
            "Cancel",
            Kind::Plain,
            a.cancel.clone(),
        )]))
}

fn pinned_package(name: &str, version: Option<&str>, source: &str) -> Text {
    let mut s = name.to_owned();
    if let Some(version) = version.filter(|v| !v.is_empty()) {
        s.push(' ');
        s.push_str(version);
    }
    if !source.is_empty() {
        s.push_str(" (");
        s.push_str(source);
        s.push(')');
    }
    line(s, wp().muted)
}

/// One plan: the sentence, why, each package, the tool and folder choices,
/// notes and the command. `n` is its place among several.
pub fn package_plan(
    n: usize,
    plan: &PackagePlan,
    libraries: &[String],
    space: Option<Rc<dyn Fn()>>,
    a: &Actions,
) -> View {
    let p = wp();
    let change = &plan.change;
    let verb = verb(change.action);
    let what = names(&change.packages);
    let summary = if plan.folder.is_empty() {
        format!("{verb} {what}.")
    } else {
        let direction = match change.action {
            PackageAction::Install => "into",
            PackageAction::Update => "in",
            PackageAction::Remove => "from",
        };
        format!("{verb} {what} {direction} {}.", plan.folder)
    };
    let mut panel = view()
        .min_w(px(0.0))
        .gap(px(look::GAP_6))
        .child(line(summary, p.text).font_weight(FontWeight::MEDIUM));
    if !change.reason.is_empty() {
        panel = panel.child(line(format!("Why: {}.", change.reason), p.muted));
    }
    for item in &plan.packages {
        panel = panel.child(pinned_package(
            &item.name,
            item.version.as_deref(),
            &item.source,
        ));
    }
    if plan.tools.len() > 1 {
        let mut tools = view().flex_row().flex_wrap().gap(px(look::GAP_4));
        for info in &plan.tools {
            let tool = info.tool;
            let pick = a.pick.clone();
            let kind = if change.tool == Some(tool) {
                Kind::Primary
            } else {
                Kind::Plain
            };
            tools = tools.child(
                widgets::button(tool_name(info), None, kind, Size::Card)
                    .on_press(move || pick(n, Choice::Tool(tool))),
            );
        }
        panel = panel.child(line("Tool", p.muted)).child(tools);
    } else if change.tool.is_some() {
        panel = panel.child(line(format!("Tool: {}", package_tool(plan)), p.muted));
    }
    if let InstallTarget::R { library, .. } = &change.target
        && change.tool != Some(InstallTool::Conda)
        && libraries.len() > 1
    {
        panel = panel.child(line("Folder", p.muted));
        for folder in libraries {
            let kind = if folder == library {
                Kind::Primary
            } else {
                Kind::Plain
            };
            let (pick, folder_c) = (a.pick.clone(), folder.clone());
            panel = panel.child(
                view().flex_row().child(
                    widgets::button(folder, None, kind, Size::Card)
                        .on_press(move || pick(n, Choice::Folder(folder_c.clone()))),
                ),
            );
        }
    }
    for note in &plan.notes {
        panel = panel.child(line(note.clone(), p.muted));
    }
    panel = panel.child(command_or_refusal(
        &plan.command,
        plan.refused.as_deref(),
        space,
    ));
    if n > 0 {
        panel = panel
            .pt(px(look::GAP_8))
            .border_t(px(0.5))
            .border_t_color(p.glass_edge);
    }
    panel
}

/// One confirmation for one or more plans (an R update gets one per
/// library), with what was left out (`skipped`) in plain words. Folder
/// choices from `libraries` apply to installs only. The verb runs the plans
/// that can run.
pub fn packages(
    reviews: &[Review<PackagePlan>],
    skipped: &[String],
    libraries: &[String],
    a: &Actions,
) -> View {
    let p = wp();
    if reviews.iter().any(|r| matches!(r, Review::Planning)) {
        return status_row(line("Working out the command…", p.muted), a);
    }
    let failed = reviews.iter().find_map(|r| match r {
        Review::Error(err) => Some(err.clone()),
        _ => None,
    });
    let plans: Vec<&PackagePlan> = reviews
        .iter()
        .filter_map(|r| match r {
            Review::Ready(plan) => Some(plan),
            _ => None,
        })
        .collect();
    if let Some(err) = failed {
        let mut b = body().child(line(err, p.err));
        for s in skipped {
            b = b.child(line(s.clone(), p.muted));
        }
        return b.child(widgets::dialog_buttons(vec![small_button(
            "Cancel",
            Kind::Plain,
            a.cancel.clone(),
        )]));
    }
    let action = plans
        .first()
        .map_or(PackageAction::Install, |plan| plan.change.action);
    let choices: &[String] = if action == PackageAction::Install {
        libraries
    } else {
        &[]
    };
    let any = plans.iter().any(|plan| runnable(plan));
    let mut space = Some(a.space.clone());
    let mut panel = body();
    for (n, plan) in plans.into_iter().enumerate() {
        let space = space.take_if(|_| needs_space(&plan.refused_fix));
        panel = panel.child(package_plan(n, plan, choices, space, a));
    }
    for s in skipped {
        panel = panel.child(line(s.clone(), p.muted));
    }
    panel.child(buttons(action, any, a))
}

/// Installing R or Python itself (or Miniforge).
pub fn runtime(review: &Review<RuntimePlan>, a: &Actions) -> View {
    let p = wp();
    let plan = match review {
        Review::Planning => return status_row(line("Working out the command…", p.muted), a),
        Review::Error(err) => return status_row(line(err.clone(), p.err), a),
        Review::Ready(plan) => plan,
    };
    let what = runtime_name(&plan.runtime);
    let summary = if plan.folder.is_empty() {
        format!("Install {what}.")
    } else {
        format!("Install {what} into {}.", plan.folder)
    };
    let packages = match &plan.runtime {
        NewRuntime::PythonConda { sets, .. } | NewRuntime::PythonUv { sets, .. } => {
            sandhill_proto::PYTHON_SETS
                .iter()
                .filter(|(id, ..)| sets.iter().any(|set| set == id))
                .flat_map(|(_, _, packages)| packages.iter().copied())
                .collect::<Vec<_>>()
        }
        _ => Vec::new(),
    };
    let can_run = plan.refused.is_none() && !plan.command.is_empty();
    let mut b = body().child(line(summary, p.text).font_weight(FontWeight::MEDIUM));
    if !plan.tool.is_empty() {
        b = b.child(line(format!("Tool: {}", plan.tool), p.muted));
    }
    if !packages.is_empty() {
        b = b.child(line(
            format!("Also installs {}.", packages.join(", ")),
            p.muted,
        ));
    }
    if let Some(mb) = plan.download_mb {
        b = b.child(line(format!("About {mb} MB to download."), p.muted));
    }
    for note in &plan.notes {
        b = b.child(line(note.clone(), p.muted));
    }
    b.child(command_or_refusal(
        &plan.command,
        plan.refused.as_deref(),
        needs_space(&plan.refused_fix).then(|| a.space.clone()),
    ))
    .child(buttons(PackageAction::Install, can_run, a))
}

/// A made-up plan, for the check aid's picture of the card
/// (`welcome install-sample`): DESeq2 and edgeR into an R library, with two
/// tools to choose from.
pub fn sample_plan() -> PackagePlan {
    use sandhill_proto::PlannedPackage;
    let library = "/Library/Frameworks/R.framework/Versions/4.5/library".to_string();
    PackagePlan {
        change: PackageChange {
            action: PackageAction::Install,
            target: InstallTarget::R {
                r: "/usr/local/bin/R".into(),
                library: library.clone(),
            },
            packages: vec!["DESeq2".into(), "edgeR".into()],
            tool: Some(InstallTool::R),
            reason: "the notebook's first cell loads them".into(),
        },
        tools: vec![
            InstallToolInfo {
                tool: InstallTool::R,
                path: "/usr/local/bin/R".into(),
                version: "4.5.1".into(),
            },
            InstallToolInfo {
                tool: InstallTool::Conda,
                path: "/opt/miniforge3/bin/mamba".into(),
                version: "2.3.0".into(),
            },
        ],
        folder: library,
        packages: vec![
            PlannedPackage {
                name: "DESeq2".into(),
                spec: "DESeq2".into(),
                source: "Bioconductor".into(),
                version: Some("1.48.1".into()),
            },
            PlannedPackage {
                name: "edgeR".into(),
                spec: "edgeR".into(),
                source: "Bioconductor".into(),
                version: Some("4.6.2".into()),
            },
        ],
        command: "/usr/local/bin/R --no-echo -e 'BiocManager::install(c(\"DESeq2\", \"edgeR\"), update = FALSE, ask = FALSE)'".into(),
        notes: vec!["This R builds packages from their source code, which can take a few minutes.".into()],
        refused: None,
        refused_fix: None,
    }
}

#[cfg(test)]
mod tests {
    use super::{automatic_tool, names, progress_title, r_target};
    use sandhill_proto::{
        InstallChoice, InstallPrefs, InstallTarget, InstallTool, PackageAction, PackageChange,
    };

    fn prefs(without_asking: bool, library: &str) -> InstallPrefs {
        InstallPrefs {
            without_asking,
            last: vec![InstallChoice {
                language: "r".into(),
                target: InstallTarget::R {
                    r: "/opt/R".into(),
                    library: library.into(),
                },
                tool: InstallTool::R,
            }],
            ..InstallPrefs::default()
        }
    }

    fn change(action: PackageAction, library: &str) -> PackageChange {
        PackageChange {
            action,
            target: InstallTarget::R {
                r: "/opt/R".into(),
                library: library.into(),
            },
            packages: vec!["DESeq2".into(), "edgeR".into()],
            tool: None,
            reason: String::new(),
        }
    }

    #[test]
    fn the_last_library_is_used_only_while_it_is_offered() {
        let libraries = vec!["/a".to_string(), "/b".to_string()];
        let target = |r: &str, prefs: &InstallPrefs| match r_target(r.into(), &libraries, prefs) {
            InstallTarget::R { library, .. } => library,
            InstallTarget::Python { .. } => unreachable!(),
        };
        assert_eq!(target("/opt/R", &prefs(false, "/b")), "/b");
        assert_eq!(target("/opt/R", &prefs(false, "/gone")), "/a");
        assert_eq!(target("/other/R", &prefs(false, "/b")), "/a");
    }

    #[test]
    fn only_installs_into_the_last_target_skip_the_question() {
        let on = prefs(true, "/b");
        assert_eq!(
            automatic_tool(&change(PackageAction::Install, "/b"), &on),
            Some(InstallTool::R)
        );
        assert_eq!(
            automatic_tool(&change(PackageAction::Install, "/a"), &on),
            None
        );
        assert_eq!(
            automatic_tool(&change(PackageAction::Update, "/b"), &on),
            None
        );
        assert_eq!(
            automatic_tool(&change(PackageAction::Remove, "/b"), &on),
            None
        );
        let off = prefs(false, "/b");
        assert_eq!(
            automatic_tool(&change(PackageAction::Install, "/b"), &off),
            None
        );
    }

    #[test]
    fn titles_name_the_packages() {
        assert_eq!(
            progress_title(&change(PackageAction::Install, "/b")),
            "Installing DESeq2 and edgeR"
        );
        let mut three = change(PackageAction::Remove, "/b");
        three.packages.push("limma".into());
        assert_eq!(progress_title(&three), "Removing DESeq2, edgeR and limma");
        assert_eq!(names(&[]), "packages");
    }
}
