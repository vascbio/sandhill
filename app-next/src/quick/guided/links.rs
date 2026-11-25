//! Missing originals and Locate for analyses whose inputs are links
//! (`docs/design/analysis-links-plan.md`; `app/src/quick/links.rs`).

use sandhill_proto::client::ClientError;
use sandhill_proto::{Call, GuidedInputRole, GuidedInputsStatus};

use crate::daemon::Daemon;
use crate::workbench::Workbench;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Links {
    pub status: GuidedInputsStatus,
    pub status_error: Option<String>,
    /// The file being located.
    pub locating: Option<String>,
    /// The file Locate failed for, and why.
    pub locate_error: Option<(String, String)>,
    /// A located Cell Ranger input: single-cell's samples are read again.
    pub reread_matrices: bool,
}

impl Links {
    pub fn update(&mut self, status: anyhow::Result<GuidedInputsStatus>) {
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

pub async fn check(daemon: &Daemon, project: &str) -> anyhow::Result<GuidedInputsStatus> {
    daemon
        .call(Call::GuidedInputs {
            project: project.to_owned(),
        })
        .await
}

pub fn blocked(status: &anyhow::Result<GuidedInputsStatus>) -> bool {
    status.as_ref().map_or(true, |s| !s.missing.is_empty())
}

impl Workbench {
    /// Checks where the analysis's files are, as a step does before it
    /// reads them.
    pub fn guided_check_links(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let links = self.guide.links;
        self.task(async move {
            let status = check(&daemon, &project).await;
            links.update(|l| l.update(status));
        });
    }

    /// Locate…: the file or folder in its new place. This Mac's own file
    /// window; on a server Sandhill's own chooser (a file in its file mode).
    pub fn guided_locate(&self, file: String) {
        let Some(daemon) = self.daemon() else {
            return;
        };
        let links = self.guide.links;
        let busy = self
            .with_quick_untracked(|q| q.busy.is_some())
            .unwrap_or(true);
        if busy
            || self.guide.sc.with_untracked(|sc| sc.sheet_loading)
            || links.with_untracked(|l| l.locating.is_some())
        {
            return;
        }
        let Some(input) =
            links.with_untracked(|l| l.status.missing.iter().find(|i| i.file == file).cloned())
        else {
            return;
        };
        links.update(|l| l.locating = Some(file.clone()));
        let wb = self.clone();
        let Some(project) = self.project_path() else {
            return;
        };
        if self.host == sandhill_link::LOCAL {
            let dialog = if input.directory {
                nsh_core::file_dialog::OpenDialog::folders()
            } else {
                nsh_core::file_dialog::OpenDialog::files()
            };
            let picked = crate::checks::pick_paths(dialog.button_label("Locate"));
            self.task(async move {
                let picked = picked
                    .await
                    .ok()
                    .flatten()
                    .and_then(|p| p.into_iter().next())
                    .map(|p| p.to_string_lossy().into_owned());
                wb.guided_replacement(&project, &file, picked);
            });
        } else {
            // A server: Sandhill's own chooser, for the folder or, in its
            // file mode, the file (today's Locate the Folder / the File).
            let start = Some(crate::welcome::parent_of(&input.source));
            let done_wb = wb.clone();
            let done_file = file.clone();
            let directory = input.directory;
            let dialog = crate::welcome::folder_dialog::FolderDialog::new(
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
                std::rc::Rc::new(move |picked: Option<String>| {
                    done_wb.guide.chooser.set(None);
                    done_wb.guided_replacement(&project, &done_file, picked);
                }),
            );
            let dialog = if directory {
                dialog
            } else {
                dialog.files(|_| true, false)
            };
            self.guide.chooser.set(Some(dialog));
        }
    }

    fn guided_replacement(&self, project: &str, file: &str, replacement: Option<String>) {
        if self.project_path().as_deref() != Some(project) {
            return;
        }
        let links = self.guide.links;
        if links.with_untracked(|l| l.locating.as_deref() != Some(file)) {
            return;
        }
        let role = links.with_untracked(|l| {
            l.status
                .missing
                .iter()
                .find(|i| i.file == file)
                .map(|i| i.role)
        });
        let (Some(daemon), Some(replacement), Some(role)) = (self.daemon(), replacement, role)
        else {
            links.update(|l| l.locating = None);
            return;
        };
        links.update(|l| l.locate_error = None);
        let project = project.to_owned();
        let file = file.to_owned();
        let located = daemon.call::<GuidedInputsStatus>(Call::GuidedLocate {
            project: project.clone(),
            file: file.clone(),
            replacement,
        });
        let wb = self.clone();
        self.task(async move {
            let located = located.await;
            if wb.project_path().as_deref() != Some(&project)
                || links.with_untracked(|l| l.locating.as_deref() != Some(&file))
            {
                return;
            }
            links.update(|l| l.locating = None);
            match located {
                Ok(status) => {
                    let repaired = !status.missing.iter().any(|i| i.file == file);
                    links.update(|l| l.update(Ok(status)));
                    if repaired {
                        if role == GuidedInputRole::CellRanger {
                            links.update(|l| l.reread_matrices = true);
                            wb.sc_maybe_read();
                        } else {
                            wb.guided_relinked(file, role);
                        }
                        wb.read_folder(String::new());
                    }
                }
                Err(err) => {
                    let message = match err.downcast::<ClientError>() {
                        Ok(ClientError::Remote(message)) => message,
                        Ok(err) => err.to_string(),
                        Err(err) => format!("{err:#}"),
                    };
                    links.update(|l| l.locate_error = Some((file, message)));
                }
            }
        });
    }

    /// A count table or sample sheet found again: its tables load again.
    fn guided_relinked(&self, file: String, role: GuidedInputRole) {
        if let Some(Some(session)) = self.with_quick_untracked(|q| q.loaded_in.clone()) {
            self.quick_load(session, crate::quick::TableLoad::Relinked(file, role));
        }
    }
}
