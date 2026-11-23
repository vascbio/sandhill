//! Missing originals and Locate for analyses whose inputs are links.

use gpui_kit::*;
use sandhill_proto::client::ClientError;
use sandhill_proto::{Call, GuidedInputRole, GuidedInputsStatus};

use super::TableLoad;
use crate::daemon::Daemon;
use crate::panes::files::parent_of;
use crate::welcome::folder_dialog::{FolderDialog, FolderDialogDone, choose_local_path};
use crate::workbench::Workbench;

#[derive(Default)]
pub(crate) struct Links {
    pub status: GuidedInputsStatus,
    pub status_error: Option<String>,
    pub locating: Option<String>,
    pub locate_error: Option<(String, String)>,
    pub chooser: Option<(Entity<FolderDialog>, Subscription)>,
    pub(super) reread_matrices: bool,
}

impl Links {
    pub(super) fn update(&mut self, status: anyhow::Result<GuidedInputsStatus>) {
        self.status_error = match status {
            Ok(status) => {
                if self
                    .locate_error
                    .as_ref()
                    .is_some_and(|(file, _)| !status.missing.iter().any(|i| i.file == *file))
                {
                    self.locate_error = None;
                }
                self.status = status;
                None
            }
            Err(err) => Some(format!(
                "Sandhill couldn't check where your files are: {err:#}"
            )),
        };
    }

    pub fn has_missing(&self) -> bool {
        !self.status.missing.is_empty()
    }
}

pub(super) async fn check(daemon: &Daemon, project: &str) -> anyhow::Result<GuidedInputsStatus> {
    daemon
        .call(Call::GuidedInputs {
            project: project.to_owned(),
        })
        .await
}

pub(super) fn blocked(status: &anyhow::Result<GuidedInputsStatus>) -> bool {
    status.as_ref().map_or(true, |s| !s.missing.is_empty())
}

impl Workbench {
    pub(crate) fn guided_locate(
        &mut self,
        file: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project.clone()) else {
            return;
        };
        let local = self.host() == sandhill_link::LOCAL;
        let generation = self.generation;
        let Some(q) = self.quick_mut() else { return };
        if q.busy.is_some() || q.sc.sheet_loading || q.links.locating.is_some() {
            return;
        }
        let Some(input) = q.links.status.missing.iter().find(|i| i.file == file) else {
            return;
        };
        let directory = input.directory;
        let start = (!local).then(|| parent_of(&input.source));
        q.links.locating = Some(file.clone());
        if local {
            let picked = choose_local_path("Locate", !directory, directory, cx);
            cx.spawn(async move |this, cx| {
                let picked = picked.await;
                this.update(cx, |this, cx| {
                    this.guided_replacement(generation, &project, &file, picked, cx);
                })
                .ok();
            })
            .detach();
        } else {
            let chooser = cx.new(|cx| {
                let chooser = FolderDialog::new(
                    daemon,
                    if directory {
                        "Locate the Folder"
                    } else {
                        "Locate the File"
                    }
                    .into(),
                    "Locate".into(),
                    start,
                    Vec::new(),
                    window,
                    cx,
                );
                if directory {
                    chooser
                } else {
                    chooser.files(|_| true, false)
                }
            });
            let subscription = cx.subscribe_in(
                &chooser,
                window,
                move |this, _, event: &FolderDialogDone, _, cx| {
                    this.guided_replacement(generation, &project, &file, event.0.clone(), cx);
                },
            );
            q.links.chooser = Some((chooser, subscription));
        }
        cx.notify();
    }

    fn guided_replacement(
        &mut self,
        generation: u64,
        project: &str,
        file: &str,
        replacement: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.generation != generation || self.project.as_deref() != Some(project) {
            return;
        }
        let daemon = self.daemon();
        let Some(q) = self.quick_mut() else { return };
        if q.links.locating.as_deref() != Some(file) {
            return;
        }
        q.links.chooser = None;
        let role = q
            .links
            .status
            .missing
            .iter()
            .find(|i| i.file == file)
            .map(|i| i.role);
        let (Some(daemon), Some(replacement), Some(role)) = (daemon, replacement, role) else {
            q.links.locating = None;
            cx.notify();
            return;
        };
        q.links.locate_error = None;
        let project = project.to_owned();
        let file = file.to_owned();
        let located = daemon.call::<GuidedInputsStatus>(Call::GuidedLocate {
            project: project.clone(),
            file: file.clone(),
            replacement,
        });
        cx.spawn(async move |this, cx| {
            let located = located.await;
            this.update(cx, |this, cx| {
                if this.generation != generation || this.project.as_deref() != Some(&project) {
                    return;
                }
                let Some(q) = this.quick_mut() else { return };
                if q.links.locating.as_deref() != Some(&file) {
                    return;
                }
                q.links.locating = None;
                match located {
                    Ok(status) => {
                        let repaired = !status.missing.iter().any(|i| i.file == file);
                        q.links.update(Ok(status));
                        if repaired {
                            if role == GuidedInputRole::CellRanger {
                                q.links.reread_matrices = true;
                                this.sc_maybe_read(cx);
                            } else if let Some(session) = q.loaded_in.clone() {
                                this.quick_load(session, TableLoad::Relinked(file, role), cx);
                            }
                            this.refresh_files(cx);
                        }
                    }
                    Err(err) => {
                        let message = match err.downcast::<ClientError>() {
                            Ok(ClientError::Remote(message)) => message,
                            Ok(err) => err.to_string(),
                            Err(err) => format!("{err:#}"),
                        };
                        q.links.locate_error = Some((file, message));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}
