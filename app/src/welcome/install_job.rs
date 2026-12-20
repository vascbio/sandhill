//! What runs after the review (`app/src/install_confirm.rs`): an install,
//! update or removal running as a job, followed by reading its log every
//! two seconds, its progress line ("Installing DESeq2: <last line>"), Show
//! Details with the log, and once it fails, what went wrong in plain words
//! with the button that fixes it (Install Developer Tools, Choose Another
//! Source, Free Up Space). Also the project package file reviews: saving a
//! project's packages to a file, and setting a project up from one.

use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, FailureFix, FileText, InstallFailure, InstallFailureKind, InstallTool, PackageChange,
    ProjectFilePlan, ProjectSetupPlan, TerminalInfo,
};

use super::install_confirm::{Review, command_block};
use super::widgets::{self, Kind, Size, wp};
use crate::daemon::Daemon;
use crate::look;

/// What one look at a job found.
pub struct JobStatus {
    output: Option<String>,
    finished: Option<bool>,
    failure: Option<InstallFailure>,
}

/// Asking macOS to install Apple's developer tools, after a failure that
/// needs them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeveloperTools {
    Opening,
    Opened,
    Failed,
}

/// A job started from a review.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub id: String,
    pub log: Option<String>,
    pub title: String,
    pub output: String,
    /// `Some(true)` once it worked, `Some(false)` once it failed.
    pub finished: Option<bool>,
    pub details: bool,
    pub change: Option<PackageChange>,
    pub failure: Option<InstallFailure>,
    pub developer_tools: Option<DeveloperTools>,
}

impl Job {
    pub fn new(info: TerminalInfo, log: Option<String>, title: String) -> Self {
        Self {
            finished: (!info.running).then(|| info.exit.is_some_and(|e| e.code == Some(0))),
            id: info.id,
            log,
            title,
            output: String::new(),
            details: false,
            change: None,
            failure: None,
            developer_tools: None,
        }
    }

    pub fn update(&mut self, status: JobStatus) {
        if let Some(output) = status.output {
            self.output = output;
        }
        self.finished = status.finished;
        self.failure = status.failure;
    }

    /// The change to try with another tool, for Choose Another Source.
    pub fn alternative(
        &self,
        tool: InstallTool,
        proposed: Option<PackageChange>,
    ) -> Option<PackageChange> {
        let mut change = match proposed {
            Some(change) => change,
            None => self
                .change
                .as_ref()
                .filter(|change| change.tool != Some(tool))?
                .clone(),
        };
        change.tool = Some(tool);
        Some(change)
    }

    /// The fix the failure offers, with its button's label.
    pub fn fix(&self) -> Option<(FailureFix, &'static str)> {
        let fix = self.failure.as_ref()?.fix.clone()?;
        let label = match &fix {
            FailureFix::InstallDeveloperTools => "Install Developer Tools",
            FailureFix::OtherTool { tool, change } => {
                if change.is_none()
                    && !self
                        .change
                        .as_ref()
                        .is_some_and(|change| change.tool != Some(*tool))
                {
                    return None;
                }
                "Choose Another Source"
            }
            FailureFix::FreeUpSpace => "Free Up Space",
        };
        Some((fix, label))
    }

    /// A project file pins the sources, so a repair can't swap them out.
    pub fn pinned_fix(&self) -> Option<(FailureFix, &'static str)> {
        self.fix()
            .filter(|(fix, _)| !matches!(fix, FailureFix::OtherTool { .. }))
    }
}

/// The fix's button, given what it does.
pub fn fix_button(
    job: &Job,
    fix: Option<(FailureFix, &'static str)>,
    act: Rc<dyn Fn(FailureFix)>,
) -> Option<View> {
    let (fix, label) = fix?;
    let b = widgets::button(label, None, Kind::Plain, Size::Card)
        .test_id("install-job-fix")
        .on_press(move || act(fix.clone()));
    Some(widgets::enabled(
        b,
        job.developer_tools != Some(DeveloperTools::Opening),
    ))
}

/// Asks macOS for Apple's developer tools; `set` hears how it went.
pub fn request_developer_tools(
    daemon: Rc<Daemon>,
    set: impl Fn(DeveloperTools) + 'static,
) -> impl std::future::Future<Output = ()> + 'static {
    set(DeveloperTools::Opening);
    async move {
        let result = daemon
            .call::<serde_json::Value>(Call::InstallDeveloperTools)
            .await;
        set(if result.is_ok() {
            DeveloperTools::Opened
        } else {
            DeveloperTools::Failed
        });
    }
}

/// Follows job `id` until it ends, reading its log as it grows; `update`
/// hears each look and says whether to go on (a job without a log is
/// dropped once nobody follows it).
pub async fn watch(daemon: Rc<Daemon>, job: &Job, update: impl Fn(JobStatus) -> bool + 'static) {
    let id = job.id.clone();
    let log = job.log.clone();
    let initially_finished = job.finished;
    let mut seen = None;
    loop {
        if let Ok(terminals) = daemon.call::<Vec<TerminalInfo>>(Call::ListTerminals).await {
            let terminal = terminals.iter().find(|terminal| terminal.id == id);
            let finished = match terminal {
                Some(t) if t.running => None,
                Some(t) => Some(t.exit.as_ref().is_some_and(|e| e.code == Some(0))),
                // Gone from the list once it ended and was cleaned up.
                None => initially_finished.or(Some(true)),
            };
            let end = terminal.map(|t| t.end);
            let output = if let Some(log) = &log
                && (end != seen || finished.is_some())
            {
                daemon
                    .call::<FileText>(Call::ReadFile { path: log.clone() })
                    .await
                    .ok()
                    .map(|f| f.text)
            } else {
                None
            };
            if output.is_some() {
                seen = end;
            }
            let failure = match (&log, finished) {
                (Some(log), Some(false)) => daemon
                    .call::<Option<InstallFailure>>(Call::ExplainInstallFailure {
                        log: log.clone(),
                    })
                    .await
                    .ok()
                    .flatten()
                    .filter(|failure| failure.kind != InstallFailureKind::Other),
                _ => None,
            };
            let keep = update(JobStatus {
                output,
                finished,
                failure,
            });
            if finished.is_some() || (!keep && log.is_none()) {
                break;
            }
        }
        timer(Duration::from_secs(2)).await;
    }
}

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

/// A job's progress line, Show Details, the failure explained with its fix,
/// and the log while details show.
pub fn job_view(job: &Job, toggle_details: Rc<dyn Fn()>, fix: Option<View>) -> View {
    let p = wp();
    let explanation = job.failure.as_ref();
    let status = match job.finished {
        Some(true) => format!("{} finished.", job.title),
        Some(false) => explanation
            .map(|failure| failure.message.clone())
            .unwrap_or_else(|| format!("{} didn't finish.", job.title)),
        None => match job
            .output
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty())
        {
            Some(last) => format!("{}: {last}", job.title),
            None => format!("{}…", job.title),
        },
    };
    let details = job.log.as_ref().map(|_| {
        widgets::button(
            if job.details {
                "Hide Details"
            } else {
                "Show Details"
            },
            None,
            Kind::Plain,
            Size::Row,
        )
        .test_id("install-job-details")
        .on_press(move || toggle_details())
    });
    let status = line(
        status,
        if job.finished == Some(false) {
            p.err
        } else {
            p.muted
        },
    );
    let mut panel = if let Some(failure) = explanation {
        let mut b = body().child(status);
        for detail in &failure.detail {
            b = b.child(line(detail.clone(), p.muted));
        }
        if let Some(fix) = fix {
            b = b.child(view().flex_row().child(fix));
        }
        b = b.child(match job.developer_tools {
            Some(DeveloperTools::Opening) => Some(line("Opening Apple's installer…", p.muted)),
            Some(DeveloperTools::Opened) => Some(line(
                "Finish in Apple's installer, then try installing again.",
                p.muted,
            )),
            Some(DeveloperTools::Failed) => Some(line("Couldn't open Apple's installer.", p.err)),
            None => None,
        });
        if let Some(details) = details {
            b = b.child(view().flex_row().child(details));
        }
        b
    } else {
        body().child(
            view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_8))
                .child(status.flex_1().min_w(px(0.0)))
                .child(details),
        )
    };
    if job.details {
        panel = panel.child(
            scroll().max_h(px(220.0)).child(
                view()
                    .min_w(px(0.0))
                    .p(px(look::GAP_8))
                    .rounded(px(look::CONTROL_RADIUS))
                    .bg(p.ink(look::ROW_HOVER))
                    .child(
                        text(job.output.clone())
                            .font_family(look::mono_family)
                            .text_size(move || px(look::small())),
                    ),
            ),
        );
    }
    panel
}

// ---- The project's package files ----------------------------------------

/// What a review card's buttons do.
#[derive(Clone)]
pub struct ProjectActions {
    pub cancel: Rc<dyn Fn()>,
    pub run: Rc<dyn Fn()>,
    pub space: Rc<dyn Fn()>,
    /// Show or hide the file's contents (saving a package file).
    pub contents: Rc<dyn Fn()>,
}

fn small_button(label: &str, kind: Kind, act: Rc<dyn Fn()>) -> View {
    widgets::button(label, None, kind, Size::Card).on_press(move || act())
}

fn status_row(message: Text, a: &ProjectActions) -> View {
    body()
        .child(message)
        .child(widgets::dialog_buttons(vec![small_button(
            "Cancel",
            Kind::Plain,
            a.cancel.clone(),
        )]))
}

fn review_buttons(a: &ProjectActions, run: Option<&str>) -> View {
    let mut row = vec![small_button("Cancel", Kind::Plain, a.cancel.clone())];
    if let Some(label) = run {
        row.push(small_button(label, Kind::Primary, a.run.clone()).test_id("project-packages-run"));
    }
    widgets::dialog_buttons(row)
}

/// Cancel, then Set Up: shown from "Working out the setup…" on, greyed and
/// taking no presses until there is a plan it can run, so the row keeps
/// its buttons and Cancel its place when the plan comes (Juanjose,
/// 2026-12-20).
fn setup_buttons(a: &ProjectActions, can_run: bool) -> View {
    widgets::dialog_buttons(vec![
        small_button("Cancel", Kind::Plain, a.cancel.clone()),
        widgets::enabled(
            small_button("Set Up", Kind::Primary, a.run.clone()),
            can_run,
        )
        .test_id("project-packages-run"),
    ])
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

/// Saving the project's packages to a file: the file, whether it replaces
/// one, the packages, notes, and its contents when asked.
pub fn project_file(review: &Review<ProjectFilePlan>, expanded: bool, a: &ProjectActions) -> View {
    let p = wp();
    let plan = match review {
        Review::Planning => return status_row(line("Working out what to save…", p.muted), a),
        Review::Error(error) => return status_row(line(error.clone(), p.err), a),
        Review::Ready(plan) => plan,
    };
    let mut b = body();
    if !plan.path.is_empty() {
        b = b.child(line(format!("File: {}", plan.path), p.text).font_weight(FontWeight::MEDIUM));
    }
    if plan.replaces {
        b = b.child(line(
            "Saving replaces the file that's already there.",
            p.warn,
        ));
    }
    if let Some(reason) = &plan.refused {
        b = b.child(line(reason.clone(), p.err));
    }
    for note in &plan.notes {
        b = b.child(line(note.clone(), p.muted));
    }
    if !plan.packages.is_empty() {
        let mut list = view().min_w(px(0.0));
        for item in &plan.packages {
            list = list.child(pinned_package(
                &item.name,
                Some(&item.version),
                &item.source,
            ));
        }
        b = b
            .child(line("Packages to save", p.text))
            .child(scroll().max_h(px(look::row() * 6.0)).child(list));
    }
    if !plan.contents.is_empty() {
        let contents = a.contents.clone();
        b = b.child(
            view().flex_row().child(
                widgets::button(
                    if expanded {
                        "Hide File Contents"
                    } else {
                        "Show File Contents"
                    },
                    None,
                    Kind::Plain,
                    Size::Card,
                )
                .on_press(move || contents()),
            ),
        );
        if expanded {
            b = b.child(
                scroll().max_h(px(look::row() * 8.0)).child(
                    view()
                        .p(px(look::GAP_8))
                        .rounded(px(look::CONTROL_RADIUS))
                        .bg(p.ink(look::ROW_HOVER))
                        .child(
                            line(plan.contents.clone(), p.text)
                                .font_family(look::mono_family)
                                .text_size(move || px(look::small())),
                        ),
                ),
            );
        }
    }
    b.child(review_buttons(a, plan.refused.is_none().then_some("Save")))
}

/// Setting the project up from a package file: what it does and where,
/// the download, notes, the packages, then each step's command. Set Up
/// shows greyed while the plan is worked out, when it couldn't be, and
/// when it can't run.
pub fn project_setup(review: &Review<ProjectSetupPlan>, a: &ProjectActions) -> View {
    let p = wp();
    let plan = match review {
        Review::Planning => {
            return body()
                .child(line("Working out the setup…", p.muted))
                .child(setup_buttons(a, false));
        }
        Review::Error(error) => {
            return body()
                .child(line(error.clone(), p.err))
                .child(setup_buttons(a, false));
        }
        Review::Ready(plan) => plan,
    };
    let mut b = body().child(line(plan.what.clone(), p.text).font_weight(FontWeight::MEDIUM));
    if !plan.folder.is_empty() {
        b = b.child(line(format!("Folder: {}", plan.folder), p.muted));
    }
    if let Some(mb) = plan.download_mb {
        b = b.child(line(format!("About {mb} MB to download"), p.muted));
    }
    if let Some(reason) = &plan.refused {
        b = b.child(line(reason.clone(), p.err));
        if matches!(plan.refused_fix, Some(FailureFix::FreeUpSpace)) {
            b = b.child(view().flex_row().child(small_button(
                "Free Up Space",
                Kind::Plain,
                a.space.clone(),
            )));
        }
    }
    for note in &plan.notes {
        b = b.child(line(note.clone(), p.muted));
    }
    if !plan.packages.is_empty() {
        let mut list = view().min_w(px(0.0));
        for item in &plan.packages {
            list = list.child(pinned_package(
                &item.name,
                item.version.as_deref(),
                &item.source,
            ));
        }
        b = b
            .child(line("Packages in the file", p.text))
            .child(scroll().max_h(px(look::row() * 6.0)).child(list));
    }
    for step in &plan.steps {
        let mut s = view()
            .min_w(px(0.0))
            .gap(px(look::GAP_4))
            .child(line(step.what.clone(), p.text));
        if !step.command.is_empty() {
            s = s.child(command_block(&step.command));
        }
        b = b.child(s);
    }
    b.child(setup_buttons(
        a,
        plan.refused.is_none() && !plan.steps.is_empty(),
    ))
}

#[cfg(test)]
mod tests {
    use super::Job;
    use sandhill_proto::{FailureFix, InstallFailure, InstallFailureKind, InstallTool};

    fn job() -> Job {
        let info: sandhill_proto::TerminalInfo = serde_json::from_value(serde_json::json!({
            "id": "t1", "kind": "job", "title": "", "cwd": "/", "running": true, "created_ms": 0,
            "started_ms": 0, "end": 0
        }))
        .unwrap_or_else(|_| panic!("a terminal"));
        Job::new(info, Some("/log".into()), "Installing scanpy".into())
    }

    #[test]
    fn a_pinned_file_offers_no_other_source() {
        let mut j = job();
        j.failure = Some(InstallFailure {
            kind: InstallFailureKind::NotAvailable,
            message: "Not found.".into(),
            detail: Vec::new(),
            fix: Some(FailureFix::OtherTool {
                tool: InstallTool::Pip,
                change: None,
            }),
        });
        // No change to try another tool on: nothing to offer.
        assert!(j.fix().is_none());
        j.failure.as_mut().unwrap().fix = Some(FailureFix::FreeUpSpace);
        assert_eq!(j.fix().map(|f| f.1), Some("Free Up Space"));
        assert_eq!(j.pinned_fix().map(|f| f.1), Some("Free Up Space"));
    }
}
