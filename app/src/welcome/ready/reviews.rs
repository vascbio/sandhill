//! The reviews R and Python shows besides the package and runtime cards of
//! `install_confirm.rs` (`app/src/install_confirm.rs`): setting up
//! Sandhill's own R and Python and where its copies come from, the copy's
//! report, the first run's package plans, and an environment's action
//! (check, undo, duplicate, export, import, delete, reinstall).

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    CopyReport, CopyRow, EnvAction, EnvActionPlan, FailureFix, InstallTool, OwnSetupPlan,
    PackageChange, PackagePlan,
};

use super::super::install_confirm::{self as review, Actions, Review, command_block};
use super::super::widgets::{self, Kind, Size, wp};
use super::row_d;
use crate::look;

fn line(s: impl Into<String>, color: AdaptiveColor) -> Text {
    text(s.into()).text_color(color)
}

fn body() -> View {
    view()
        .min_w(px(0.0))
        .gap(px(look::GAP_6))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .text_size(move || px(look::small()))
}

fn small_button(label: &str, kind: Kind, act: Rc<dyn Fn()>) -> View {
    widgets::button(label, None, kind, Size::Card).on_press(move || act())
}

fn needs_space(fix: &Option<FailureFix>) -> bool {
    matches!(fix, Some(FailureFix::FreeUpSpace))
}

/// What runs, or why it can't, with Free Up Space when the disk is full.
fn command_or_refusal(command: &str, refused: Option<&str>, space: Option<Rc<dyn Fn()>>) -> View {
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

fn status_row(message: Text, cancel: Rc<dyn Fn()>) -> View {
    body()
        .child(message)
        .child(widgets::dialog_buttons(vec![small_button(
            "Cancel",
            Kind::Plain,
            cancel,
        )]))
}

/// Setting up Sandhill's own R and Python: what, where, download and free
/// space, how long, notes, Install Developer Tools when GSVA needs them,
/// and on Details each step's command and the packages.
pub(super) fn own_setup(
    review: &Review<OwnSetupPlan>,
    expanded: bool,
    toggle_details: Rc<dyn Fn()>,
    developer_tools: View,
    space: Rc<dyn Fn()>,
) -> View {
    let p = wp();
    let plan = match review {
        Review::Planning => return body().child(line("Working out the setup…", p.muted)),
        Review::Error(error) => return body().child(line(error.clone(), p.err)),
        Review::Ready(plan) => plan,
    };
    let what = match (plan.setup.r, plan.setup.python) {
        (true, true) => "R and Python",
        (true, false) => "R",
        (false, true) => "Python",
        (false, false) => "No languages selected",
    };
    let summary = if plan.steps.is_empty() && plan.copy.is_empty() && plan.refused.is_none() {
        "Everything selected is already installed.".into()
    } else {
        format!("Set up {what} and the selected packages in one folder.")
    };
    let mut b = body()
        .child(line(summary, p.text).font_weight(FontWeight::MEDIUM))
        .child(line(format!("Folder: {}", plan.setup.folder), p.muted));
    if plan.refused.is_none() {
        b = b.child(line(
            format!(
                "About {} MB to download · {} MB free · about {} {}",
                plan.download_mb,
                plan.free_mb,
                plan.minutes,
                if plan.minutes == 1 {
                    "minute"
                } else {
                    "minutes"
                },
            ),
            p.muted,
        ));
    }
    if let Some(reason) = &plan.refused {
        b = b.child(line(reason.clone(), p.err));
        if needs_space(&plan.refused_fix) {
            b = b.child(
                view()
                    .flex_row()
                    .child(small_button("Free Up Space", Kind::Plain, space)),
            );
        }
    }
    for note in &plan.notes {
        b = b.child(line(note.clone(), p.muted));
    }
    if plan.needs_developer_tools {
        b = b.child(developer_tools);
    }
    if !plan.steps.is_empty() {
        b = b.child(
            view().flex_row().child(
                small_button(
                    if expanded { "Hide Details" } else { "Details" },
                    Kind::Plain,
                    toggle_details,
                )
                .test_id("setup-details"),
            ),
        );
        for step in &plan.steps {
            let mut item = view()
                .min_w(px(0.0))
                .gap(px(look::GAP_4))
                .child(line(step.what.clone(), p.text));
            if expanded && !step.command.is_empty() {
                item = item.child(command_block(&step.command));
            }
            b = b.child(item);
        }
    }
    if expanded {
        for (title, packages) in [
            ("R packages", &plan.r_packages),
            ("Python packages", &plan.python_packages),
        ] {
            if packages.is_empty() {
                continue;
            }
            b = b.child(
                view().child(line(title, p.text)).child(line(
                    packages
                        .iter()
                        .map(|item| format!("{} ({})", item.name, item.source))
                        .collect::<Vec<_>>()
                        .join(", "),
                    p.muted,
                )),
            );
        }
    }
    b
}

fn copy_summary(rows: &[CopyRow]) -> String {
    let mut counts = [0; 7];
    for row in rows {
        let ix = match (row.cant.as_ref(), row.source.as_deref(), row.tool) {
            (Some(_), _, _) | (_, None, _) => 6,
            (_, _, Some(InstallTool::Conda)) | (_, Some("conda-forge" | "bioconda"), _) => {
                usize::from(row.new_version.as_ref().is_some_and(|v| v != &row.version))
            }
            (_, Some("CRAN" | "Bioconductor"), _) => 2,
            (_, Some("PyPI"), _) => 3,
            (_, Some("GitHub"), _) => 4,
            _ => 5,
        };
        counts[ix] += 1;
    }
    counts
        .into_iter()
        .zip([
            "from conda, same version",
            "from conda, another version",
            "from CRAN or Bioconductor, built here",
            "from PyPI",
            "from GitHub",
            "from another source",
            "can't be copied",
        ])
        .filter(|(count, _)| *count > 0)
        .map(|(count, label)| format!("{count} {label}"))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Where the copies of the user's packages will come from, with the table
/// on request.
pub(super) fn own_copy(
    review: &Review<OwnSetupPlan>,
    expanded: bool,
    toggle: Rc<dyn Fn()>,
) -> Option<View> {
    let p = wp();
    let Review::Ready(plan) = review else {
        return None;
    };
    if plan.setup.copy_from.is_empty() || plan.refused.is_some() {
        return None;
    }
    let panel = body()
        .border_t(px(look::HAIRLINE))
        .border_t_color(p.line)
        .child(line("Where the copies will come from", p.text).font_weight(FontWeight::MEDIUM));
    if plan.copy.is_empty() {
        return Some(panel.child(line("No additional packages to copy.", p.muted)));
    }
    let summary = format!("{}.", copy_summary(&plan.copy));
    let table_row = |cells: [Text; 4]| {
        let [name, current, source, version] = cells;
        view()
            .flex_row()
            .w_full()
            .items_start()
            .gap(px(look::GAP_8))
            .py(px(look::GAP_4))
            .child(name.w(percentage(0.24)))
            .child(current.w(percentage(0.18)))
            .child(source.w(percentage(0.22)))
            .child(version.flex_1())
    };
    let mut panel = panel.child(line(summary, p.muted)).child(
        view().flex_row().child(
            small_button(
                if expanded {
                    "Hide Copy Table"
                } else {
                    "Show Copy Table"
                },
                Kind::Plain,
                toggle,
            )
            .test_id("setup-copy-details"),
        ),
    );
    if expanded {
        panel = panel.child(table_row(
            [
                "Package",
                "Your version",
                "Copy from",
                "New version or reason",
            ]
            .map(|heading| line(heading, p.text).font_weight(FontWeight::MEDIUM)),
        ));
        let mut table = view().w_full();
        for item in &plan.copy {
            let language = if item.language == "r" { "R" } else { "Python" };
            let name = format!("{} ({language})", item.name);
            let current = format!("{}\n{}", item.version, item.from);
            let source = item.source.as_deref().unwrap_or("Can't be copied");
            let version = item
                .cant
                .as_deref()
                .or(item.new_version.as_deref())
                .unwrap_or("Not known yet");
            table = table.child(
                table_row([
                    line(name, p.text),
                    line(current, p.muted),
                    line(source.to_owned(), p.muted),
                    line(
                        version.to_owned(),
                        if item.cant.is_some() { p.warn } else { p.muted },
                    ),
                ])
                .border_t(px(look::HAIRLINE))
                .border_t_color(p.line),
            );
        }
        panel = panel.child(scroll().max_h(px(look::row() * 9.0)).child(table));
    }
    Some(panel)
}

/// What the copy into Sandhill's own folder copied, and each package that
/// didn't with its reason and Repair….
pub(super) fn copy_report(report: &CopyReport, busy: bool, fix: Rc<dyn Fn(PackageChange)>) -> View {
    let p = wp();
    let count = report.failed.len();
    let copied = report.copied;
    let packages = if copied == 1 { "package" } else { "packages" };
    let summary = if count == 0 {
        format!("Copied {copied} {packages}.")
    } else {
        format!("Copied {copied} {packages}. {count} didn't copy:")
    };
    let b = body().child(line(summary, p.text));
    if count == 0 {
        return b;
    }
    let mut list = view().w_full();
    for (ix, problem) in report.failed.iter().enumerate() {
        let mut item = row_d(problem.package.clone(), problem.reason.clone())
            .pl(px(0.0))
            .border_t(px(look::HAIRLINE))
            .border_t_color(p.line);
        if let Some(change) = problem.fix.clone() {
            let fix = fix.clone();
            item = item.child(
                widgets::enabled(
                    widgets::button("Repair…", None, Kind::Plain, Size::Card),
                    !busy,
                )
                .test_id(&format!("setup-copy-fix-{ix}"))
                .on_press(move || fix(change.clone())),
            );
        }
        list = list.child(item);
    }
    b.child(scroll().max_h(px(look::row() * 9.0)).child(list))
}

/// The first run's package plans, each as every other install shows it.
pub(super) fn setup_packages(
    reviews: &[Review<PackagePlan>],
    libraries: &[String],
    a: &Actions,
) -> View {
    let p = wp();
    let mut space = Some(a.space.clone());
    let mut b = body();
    for (ix, item) in reviews.iter().enumerate() {
        b = b.child(match item {
            Review::Planning => line("Working out the command…", p.muted).into_element(),
            Review::Ready(plan) => {
                let space = space.take_if(|_| needs_space(&plan.refused_fix));
                review::package_plan(ix, plan, libraries, space, a).into_element()
            }
            Review::Error(error) => line(error.clone(), p.err).into_element(),
        });
    }
    b
}

pub(super) fn env_job_title(action: &EnvAction) -> &'static str {
    match action {
        EnvAction::Check { .. } => "Checking the environment",
        EnvAction::Undo { .. } => "Undoing the last change",
        EnvAction::Duplicate { .. } => "Duplicating the environment",
        EnvAction::Export { .. } => "Exporting the package list",
        EnvAction::Import { .. } => "Importing the package list",
        EnvAction::Delete { .. } => "Deleting the environment",
        EnvAction::ReinstallFromOldR { .. } => "Reinstalling the packages from the earlier R",
    }
}

/// An environment's action: what, where, notes and the command, then
/// Cancel and the verb (Delete in red, asked as "Delete name?").
pub(super) fn environment(review: &Review<EnvActionPlan>, name: &str, a: &Actions) -> View {
    let p = wp();
    let plan = match review {
        Review::Planning => {
            return status_row(line("Working out the command…", p.muted), a.cancel.clone());
        }
        Review::Error(err) => return status_row(line(err.clone(), p.err), a.cancel.clone()),
        Review::Ready(plan) => plan,
    };
    let (verb, delete) = match plan.action {
        EnvAction::Check { .. } => ("Check", false),
        EnvAction::Undo { .. } => ("Undo", false),
        EnvAction::Duplicate { .. } => ("Duplicate", false),
        EnvAction::Export { .. } => ("Export", false),
        EnvAction::Import { .. } => ("Import", false),
        EnvAction::Delete { .. } => ("Delete", true),
        EnvAction::ReinstallFromOldR { .. } => ("Reinstall", false),
    };
    let mut b = body();
    if delete {
        b = b.child(line(format!("Delete {name}?"), p.text).font_weight(FontWeight::SEMIBOLD));
    }
    b = b.child(line(plan.what.clone(), p.text).font_weight(FontWeight::MEDIUM));
    if !plan.folder.is_empty() {
        b = b.child(line(format!("Folder: {}", plan.folder), p.muted));
    }
    for note in &plan.notes {
        b = b.child(line(note.clone(), p.muted));
    }
    b = b.child(command_or_refusal(
        &plan.command,
        plan.refused.as_deref(),
        needs_space(&plan.refused_fix).then(|| a.space.clone()),
    ));
    let mut buttons = vec![small_button("Cancel", Kind::Plain, a.cancel.clone())];
    if plan.refused.is_none() && !plan.command.is_empty() {
        buttons.push(
            small_button(
                verb,
                if delete { Kind::Danger } else { Kind::Primary },
                a.run.clone(),
            )
            .test_id("install-run"),
        );
    }
    b.child(widgets::dialog_buttons(buttons))
}
