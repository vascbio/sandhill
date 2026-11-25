//! A project's package files, in its settings card
//! (`app/src/welcome/project_settings/packages.rs`): "Save This Project's
//! Packages…" writes what R or Python has into a file (renv.lock,
//! requirements.txt...), and each package file found gets "Set Up This
//! Project's Packages…", which shows what it will do, then runs as a job.
//! The missing-packages bar offers the same setup for the document it is
//! over, shown in the bar (`crate::missing_packages`).

use std::cell::Cell;
use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, FailureFix, KernelspecInfo, ProjectFilePlan, ProjectPackageFile, ProjectSetup,
    ProjectSetupPlan, QuickInstalling,
};

use crate::welcome::install_confirm::Review;
use crate::welcome::install_job::{self, Job, ProjectActions};
use crate::welcome::widgets::{self, Kind, Size, wp};
use crate::workbench::Workbench;

pub const SET_UP_PACKAGES: &str = "Set Up This Project's Packages…";

#[derive(Clone, Debug, PartialEq)]
enum Stage {
    Save {
        plan: Review<ProjectFilePlan>,
        expanded: bool,
    },
    Setup {
        plan: Review<ProjectSetupPlan>,
    },
    Writing,
    Starting,
    Job(Job),
    Message {
        text: String,
        failed: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
struct Action {
    /// A late answer can't attach to a newer action.
    id: u64,
    /// The document whose missing-packages bar asked for it, if one did.
    document: Option<String>,
    stage: Stage,
}

/// The project's package files and what is being done with them.
#[derive(Clone)]
pub struct ProjectPackages {
    files: Signal<Option<Result<Vec<ProjectPackageFile>, String>>>,
    reading: Signal<bool>,
    action: Signal<Option<Action>>,
    next: Rc<Cell<u64>>,
}

impl ProjectPackages {
    pub fn new() -> Self {
        Self {
            files: signal(None),
            reading: signal(false),
            action: signal(None),
            next: Rc::default(),
        }
    }

    /// Whether a save or setup is shown or running (tracked): the card's
    /// Save waits for it.
    pub fn active(&self) -> bool {
        self.action.with(Option::is_some)
    }

    /// Whether `file` was found and isn't set up yet (tracked).
    pub fn needs_setup(&self, file: &str) -> bool {
        self.files.with(|f| {
            f.as_ref()
                .and_then(|f| f.as_ref().ok())
                .is_some_and(|files| files.iter().any(|e| e.file == file && !e.set_up))
        })
    }

    /// The card closed: a review it asked for, not yet run, goes with it.
    pub fn card_closed(&self) {
        if self.action.with_untracked(|a| {
            a.as_ref().is_some_and(|a| {
                a.document.is_none() && matches!(a.stage, Stage::Save { .. } | Stage::Setup { .. })
            })
        }) {
            self.action.set(None);
        }
    }

    fn stage(&self, id: u64, f: impl FnOnce(&mut Stage)) {
        self.action.update(|a| {
            if let Some(a) = a.as_mut().filter(|a| a.id == id) {
                f(&mut a.stage);
            }
        });
    }

    fn begin(&self, stage: Stage, document: Option<String>) -> Option<u64> {
        if self.action.with_untracked(Option::is_some) {
            return None;
        }
        self.next.set(self.next.get() + 1);
        let id = self.next.get();
        self.action.set(Some(Action {
            id,
            document,
            stage,
        }));
        Some(id)
    }
}

/// Whether `path` is in the open project.
fn carries_document(wb: &Workbench, path: &str) -> bool {
    wb.project_path()
        .is_some_and(|project| std::path::Path::new(path).starts_with(project))
}

/// Whether the project's package files are still being looked for, for a
/// document in it (tracked).
pub fn files_loading(wb: &Workbench, path: &str) -> bool {
    let pp = &wb.packages.project;
    carries_document(wb, path) && pp.files.with(Option::is_none) && pp.reading.get()
}

/// The package file for `language` the project carries and hasn't set up,
/// for a document in it (tracked).
pub fn file_for(wb: &Workbench, path: &str, language: &str) -> Option<String> {
    if !carries_document(wb, path) {
        return None;
    }
    wb.packages.project.files.with(|files| {
        files
            .as_ref()?
            .as_ref()
            .ok()?
            .iter()
            .find(|file| file.language == language && !file.set_up)
            .map(|file| file.file.clone())
    })
}

impl Default for ProjectPackages {
    fn default() -> Self {
        Self::new()
    }
}

fn file_summary(file: &ProjectPackageFile) -> String {
    let count = file.packages;
    let packages = if count == 1 { "package" } else { "packages" };
    let title = format!("{}: {count} {packages}", file.file);
    if file.set_up {
        return format!("{title}, set up");
    }
    let count = file.differences.len();
    if count == 0 {
        return format!("{title}, not set up yet");
    }
    let examples = file.differences[..count.min(3)].join(", ");
    let more = if count > 3 {
        format!(" and {} more", count - 3)
    } else {
        String::new()
    };
    let differ = if count == 1 { "differs" } else { "differ" };
    format!("{title}. {count} {differ}: {examples}{more}")
}

/// Reads which package files the project has (again, with `again`).
pub fn read_files(wb: &Workbench, again: bool) {
    let pp = wb.packages.project.clone();
    if !again && (pp.files.with_untracked(Option::is_some) || pp.reading.get_untracked()) {
        return;
    }
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    pp.reading.set(true);
    let request = daemon.call::<Vec<ProjectPackageFile>>(Call::ProjectPackageFiles {
        project: project.clone(),
    });
    let wb2 = wb.clone();
    wb.task(async move {
        let result = request.await.map_err(|error| format!("{error:#}"));
        if wb2.project_path().as_deref() == Some(&project) {
            batch(|| {
                pp.files.set(Some(result));
                pp.reading.set(false);
            });
        }
    });
}

fn ask_save(wb: &Workbench, language: &'static str) {
    let pp = wb.packages.project.clone();
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let Some(id) = pp.begin(
        Stage::Save {
            plan: Review::Planning,
            expanded: false,
        },
        None,
    ) else {
        return;
    };
    let request = daemon.call::<ProjectFilePlan>(Call::PlanProjectFile {
        project,
        language: language.into(),
    });
    wb.task(async move {
        let result = request.await;
        pp.stage(id, |s| {
            if let Stage::Save { plan, .. } = s {
                *plan = result.into();
            }
        });
    });
}

/// Works out setting the project up from `file`, shown before it runs: in
/// the settings card, or in `document`'s missing-packages bar.
pub fn ask_setup(wb: &Workbench, file: String, document: Option<String>) {
    let pp = wb.packages.project.clone();
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let Some(id) = pp.begin(
        Stage::Setup {
            plan: Review::Planning,
        },
        document,
    ) else {
        return;
    };
    let request = daemon.call::<ProjectSetupPlan>(Call::PlanProjectSetup { project, file });
    wb.task(async move {
        let result = request.await;
        pp.stage(id, |s| {
            if let Stage::Setup { plan } = s {
                *plan = result.into();
            }
        });
    });
}

fn write_file(wb: &Workbench, id: u64) {
    let pp = wb.packages.project.clone();
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let mut language = None;
    pp.stage(id, |s| {
        if let Stage::Save {
            plan: Review::Ready(plan),
            ..
        } = s
            && plan.refused.is_none()
        {
            language = Some(plan.language.clone());
            *s = Stage::Writing;
        }
    });
    let Some(language) = language else {
        return;
    };
    let request = daemon.call::<ProjectFilePlan>(Call::WriteProjectFile { project, language });
    let wb2 = wb.clone();
    wb.task(async move {
        let result = request.await;
        let mut saved = false;
        pp.stage(id, |s| {
            *s = match result {
                Ok(plan) if plan.refused.is_none() => {
                    saved = true;
                    Stage::Message {
                        text: format!("Saved {}.", plan.path),
                        failed: false,
                    }
                }
                Ok(plan) => Stage::Save {
                    plan: Review::Ready(plan),
                    expanded: false,
                },
                Err(error) => Stage::Message {
                    text: format!("Couldn't save the package file: {error:#}"),
                    failed: true,
                },
            }
        });
        if saved {
            read_files(&wb2, true);
            refresh_context(&wb2, false);
            wb2.read_folder(String::new());
        }
    });
}

fn run_setup(wb: &Workbench, id: u64) {
    if !wb.trusted() {
        wb.notice.notice(crate::window::restricted_text(
            "set up this project's packages",
        ));
        wb.asking_trust.set(true);
        return;
    }
    let pp = wb.packages.project.clone();
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let mut file = None;
    pp.stage(id, |s| {
        if let Stage::Setup {
            plan: Review::Ready(plan),
        } = s
            && plan.refused.is_none()
            && !plan.steps.is_empty()
        {
            file = Some(plan.file.clone());
            *s = Stage::Starting;
        }
    });
    let Some(file) = file else {
        return;
    };
    let request = daemon.call::<QuickInstalling>(Call::RunProjectSetup { project, file });
    let wb2 = wb.clone();
    wb.task(async move {
        match request.await {
            Ok(started) => {
                let job = Job::new(
                    started.job,
                    Some(started.log),
                    "Setting up this project's packages".into(),
                );
                pp.stage(id, |s| *s = Stage::Job(job.clone()));
                let (follow, job_id, wb3) = (pp.clone(), job.id.clone(), wb2.clone());
                install_job::watch(daemon, &job, move |status| {
                    let mut found = false;
                    let mut worked = false;
                    follow.stage(id, |s| {
                        if let Stage::Job(job) = s
                            && job.id == job_id
                        {
                            job.update(status);
                            found = true;
                            worked = job.finished == Some(true);
                        }
                    });
                    if worked {
                        refresh_context(&wb3, true);
                        wb3.read_folder(String::new());
                        crate::missing_packages::installed(&wb3);
                    }
                    found
                })
                .await;
            }
            Err(error) => pp.stage(id, |s| {
                *s = Stage::Message {
                    text: format!("Couldn't start the setup: {error:#}"),
                    failed: true,
                }
            }),
        }
    });
}

/// Reads the project's settings (and kernels) again into the open card.
fn refresh_context(wb: &Workbench, reload_kernels: bool) {
    let (Some(daemon), Some(path)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let settings = daemon.call::<ProjectSetup>(Call::GetProjectSettings { path: path.clone() });
    let kernels = reload_kernels.then(|| {
        daemon.call::<Vec<KernelspecInfo>>(Call::ListProjectKernelspecs { path: path.clone() })
    });
    let wb2 = wb.clone();
    wb.task(async move {
        let settings = settings.await.ok();
        let kernels = match kernels {
            Some(request) => request.await.ok(),
            None => None,
        };
        if wb2.project_path().as_deref() != Some(&path) {
            return;
        }
        if let Some(kernels) = &kernels {
            wb2.kernels.set(kernels.clone());
        }
        crate::welcome::project_settings::refreshed(&wb2, settings, kernels);
    });
}

/// The settings card's "This project's packages" group.
pub fn settings_group(wb: &Workbench) -> AnyElement {
    let w = wb.clone();
    dynamic(move || group(&w)).into_element()
}

fn group(wb: &Workbench) -> View {
    let pp = wb.packages.project.clone();
    let busy = pp.active();
    let mut rows: Vec<AnyElement> = Vec::new();
    if wb.restricted_signal().get() {
        rows.push(
            widgets::settings_row(
                "Restricted Mode",
                Some("Trust this project before setting up its packages."),
            )
            .into_element(),
        );
    }
    let files = pp.files.get();
    for (language, title) in [("r", "R"), ("python", "Python")] {
        let w = wb.clone();
        rows.push(
            widgets::settings_row(title, None)
                .child(widgets::enabled(
                    widgets::button(
                        "Save This Project's Packages…",
                        None,
                        Kind::Plain,
                        Size::Card,
                    )
                    .test_id(&format!("project-packages-save-{language}"))
                    .on_press(move || ask_save(&w, language)),
                    !busy,
                ))
                .into_element(),
        );
        if let Some(Ok(files)) = &files {
            for file in files.iter().filter(|f| f.language == language) {
                let (w, name) = (wb.clone(), file.file.clone());
                rows.push(
                    widgets::settings_row(&file_summary(file), None)
                        .child(widgets::enabled(
                            widgets::button(SET_UP_PACKAGES, None, Kind::Plain, Size::Card)
                                .test_id(&format!("project-packages-setup-{}", file.file))
                                .on_press(move || ask_setup(&w, name.clone(), None)),
                            !busy,
                        ))
                        .into_element(),
                );
            }
        }
    }
    match &files {
        None => {
            rows.push(widgets::settings_row("Checking for package files…", None).into_element())
        }
        Some(Err(error)) => rows.push(
            widgets::settings_row("Couldn't read the package files", Some(error)).into_element(),
        ),
        Some(Ok(_)) => {}
    }
    if let Some(action) = pp.action.get() {
        rows.push(action_view(wb, &action).into_element());
    }
    widgets::settings_group("This project's packages", rows)
}

/// Whether `path`'s missing-packages bar shows a setup (tracked).
pub fn document_shown(wb: &Workbench, path: &str) -> bool {
    wb.packages.project.action.with(|action| {
        action
            .as_ref()
            .is_some_and(|action| action.document.as_deref() == Some(path))
    })
}

/// The setup `path`'s missing-packages bar asked for, while it shows or
/// runs (tracked).
pub fn document_view(wb: &Workbench, path: &str) -> Option<View> {
    let action = wb
        .packages
        .project
        .action
        .get()
        .filter(|action| action.document.as_deref() == Some(path))?;
    Some(action_view(wb, &action))
}

fn action_view(wb: &Workbench, action: &Action) -> View {
    let p = wp();
    let pp = wb.packages.project.clone();
    let id = action.id;
    let close_action = pp.clone();
    let close: Rc<dyn Fn()> = Rc::new(move || {
        close_action.action.update(|a| {
            if a.as_ref().is_some_and(|a| a.id == id) {
                *a = None;
            }
        })
    });
    let done = |close: Rc<dyn Fn()>| {
        widgets::dialog_buttons(vec![
            widgets::button("Done", None, Kind::Plain, Size::Card)
                .test_id("project-packages-done")
                .on_press(move || close()),
        ])
    };
    let status = |message: String, failed: bool| {
        view()
            .px(px(crate::look::PANE_PAD_X))
            .py(px(crate::look::PANE_PAD_Y))
            .gap(px(crate::look::GAP_6))
            .child(widgets::small(
                message,
                if failed { p.err } else { p.muted },
            ))
    };
    let (run_w, space_w, contents_pp) = (wb.clone(), wb.clone(), pp.clone());
    match &action.stage {
        Stage::Save { plan, expanded } => {
            let actions = ProjectActions {
                cancel: close,
                run: Rc::new(move || write_file(&run_w, id)),
                space: Rc::new(move || crate::welcome::show_device_resources(&space_w.host)),
                contents: Rc::new(move || {
                    contents_pp.stage(id, |s| {
                        if let Stage::Save { expanded, .. } = s {
                            *expanded = !*expanded;
                        }
                    })
                }),
            };
            install_job::project_file(plan, *expanded, &actions)
        }
        Stage::Setup { plan } => {
            let actions = ProjectActions {
                cancel: close,
                run: Rc::new(move || run_setup(&run_w, id)),
                space: Rc::new(move || crate::welcome::show_device_resources(&space_w.host)),
                contents: Rc::new(|| {}),
            };
            install_job::project_setup(plan, &actions)
        }
        Stage::Writing => status("Saving this project's packages…".into(), false),
        Stage::Starting => status("Starting the setup…".into(), false),
        Stage::Message { text, failed } => status(text.clone(), *failed).child(done(close)),
        Stage::Job(job) => {
            let details_pp = pp.clone();
            let toggle: Rc<dyn Fn()> = Rc::new(move || {
                details_pp.stage(id, |s| {
                    if let Stage::Job(job) = s {
                        job.details = !job.details;
                    }
                })
            });
            let fix_w = wb.clone();
            let fix = install_job::fix_button(
                job,
                job.pinned_fix(),
                Rc::new(move |fix| match fix {
                    FailureFix::FreeUpSpace => crate::welcome::show_device_resources(&fix_w.host),
                    _ => {
                        let Some(daemon) = fix_w.daemon() else {
                            return;
                        };
                        let follow = fix_w.packages.project.clone();
                        fix_w.task(install_job::request_developer_tools(daemon, move |state| {
                            follow.stage(id, |s| {
                                if let Stage::Job(job) = s {
                                    job.developer_tools = Some(state);
                                }
                            })
                        }));
                    }
                }),
            );
            let mut v = view().child(install_job::job_view(job, toggle, fix));
            if job.finished.is_some() {
                v = v.child(
                    done(close)
                        .px(px(crate::look::PANE_PAD_X))
                        .pb(px(crate::look::PANE_PAD_Y)),
                );
            }
            v
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ProjectPackageFile, file_summary};

    #[test]
    fn package_file_summary_distinguishes_setup_from_differences() {
        let mut file = ProjectPackageFile {
            file: "renv.lock".into(),
            language: "r".into(),
            packages: 42,
            set_up: true,
            differences: Vec::new(),
        };
        assert_eq!(file_summary(&file), "renv.lock: 42 packages, set up");
        file.set_up = false;
        assert_eq!(
            file_summary(&file),
            "renv.lock: 42 packages, not set up yet"
        );
        file.differences.push("Seurat 4.4.0 (have 5.1.0)".into());
        assert_eq!(
            file_summary(&file),
            "renv.lock: 42 packages. 1 differs: Seurat 4.4.0 (have 5.1.0)"
        );
    }
}
