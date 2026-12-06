//! Review and transfer the pinned files between a Mac and the counting
//! device: Download on This Mac and Send, for single-cell and the quick
//! count alike.

use std::collections::BTreeMap;
use std::rc::Rc;

use anyhow::{Result, ensure};
use nsh_core::prelude::*;
use sandhill_proto::{
    Call, QuickInstalling, ReadsKit, ReadsReferenceFetchPlan, ReadsReferenceSend,
};

use super::cells::Fix;
use super::view::{muted, ok_line};
use crate::daemon::Daemon;
use crate::quick::guided::view::{bold, column, row};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::small_button;
use crate::welcome::{install_job, widgets::Kind};
use crate::workbench::Workbench;

pub(super) const DOWNLOAD_AND_SEND: &str = "Download on This Mac and Send";

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Transfer {
    Checking,
    Review(Box<SendReview>),
    Downloading {
        job: Option<Box<install_job::Job>>,
        stopping: bool,
    },
    Sending {
        received: u64,
        bytes: u64,
        stopping: bool,
    },
    Ready,
    Stopped(&'static str),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SendReview {
    pub(crate) server: ReadsReferenceSend,
    pub(crate) mac: ReadsReferenceFetchPlan,
    pub(crate) sources: Vec<String>,
}

impl SendReview {
    fn remaining(server: &ReadsReferenceSend) -> (Vec<String>, Vec<ReadsKit>) {
        let mut kits: BTreeMap<_, _> = server
            .barcode_kits
            .iter()
            .map(|kit| (format!("{}.txt", kit.barcode_name()), *kit))
            .collect();
        let mut missing_kits = Vec::new();
        let mut sources = Vec::new();
        for file in server.files.iter().filter(|file| !file.ready) {
            match kits.remove(&file.name) {
                Some(kit) => missing_kits.push(kit),
                None => sources.push(file.name.clone()),
            }
        }
        (sources, missing_kits)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum TransferAction {
    Open,
    Start,
    Close,
    Stop,
    Continue,
    Folder,
}

pub(super) fn transfer_view(transfer: &Transfer, act: &Rc<dyn Fn(Fix)>) -> View {
    let button = |label: &str, action: TransferAction, kind: Kind, enabled| {
        let act = act.clone();
        small_button(label, kind, enabled, move || act(Fix::Transfer(action)))
    };
    let body = column()
        .test_id("reads-reference-transfer")
        .child(bold(DOWNLOAD_AND_SEND));
    match transfer {
        Transfer::Checking => {
            body.child(muted("Checking the files and free space on both devices…"))
        }
        Transfer::Review(review) => {
            let mac = &review.mac;
            let server = &review.server;
            let mut body = body
                .child(muted(format!(
                    "This Mac · {} to download · {} free",
                    decimal_size(mac.download_bytes),
                    decimal_size(mac.space.free_bytes)
                )))
                .child(muted(format!(
                    "Server · {} left to send · {} free",
                    decimal_size(server.space.needed_bytes),
                    decimal_size(server.space.free_bytes)
                )));
            for file in server.files.iter().filter(|file| !file.ready) {
                body = body.child(muted(format!(
                    "{} · {}",
                    file.name,
                    decimal_size(file.bytes)
                )));
            }
            for problem in &mac.problems {
                body = body.child(muted(problem.clone()));
            }
            if !server.space.enough {
                body = body
                    .child(muted(
                        "The server needs more free space to receive the files.",
                    ))
                    .child(button(
                        "Choose Another Folder…",
                        TransferAction::Folder,
                        Kind::Plain,
                        true,
                    ));
            }
            body.child(
                row()
                    .child(button("Cancel", TransferAction::Close, Kind::Plain, true))
                    .child(button(
                        if mac.download_bytes == 0 {
                            "Send Files"
                        } else {
                            "Download and Send"
                        },
                        TransferAction::Start,
                        Kind::Primary,
                        mac.problems.is_empty() && server.space.enough,
                    )),
            )
        }
        Transfer::Downloading { job, stopping } => {
            let mut body = body.child(muted("Downloading the checked files on this Mac…"));
            if let Some(job) = job {
                if let Some(progress) = job
                    .output
                    .lines()
                    .rev()
                    .find(|line| !line.trim().is_empty())
                {
                    body = body.child(muted(progress.to_owned()));
                }
                body = body.child(button(
                    "Stop Download",
                    TransferAction::Stop,
                    Kind::Plain,
                    !*stopping,
                ));
            }
            body
        }
        Transfer::Sending {
            received,
            bytes,
            stopping,
        } => body
            .child(muted(format!(
                "Sending to the server · {} of {}",
                decimal_size(*received),
                decimal_size(*bytes)
            )))
            .child(button(
                "Stop Sending",
                TransferAction::Stop,
                Kind::Plain,
                !*stopping,
            )),
        Transfer::Ready => body
            .child(ok_line(
                "The server checked the files. It will use them when counting continues.",
            ))
            .child(button(
                "Continue Counting",
                TransferAction::Continue,
                Kind::Primary,
                true,
            )),
        Transfer::Stopped(message) => body.child(muted(*message)).child(
            row()
                .child(button("Close", TransferAction::Close, Kind::Plain, true))
                .child(button(
                    "Try Again",
                    TransferAction::Open,
                    Kind::Primary,
                    true,
                )),
        ),
        Transfer::Failed(error) => body.child(muted(error.clone())).child(
            row()
                .child(button("Close", TransferAction::Close, Kind::Plain, true))
                .child(button(
                    "Try Again",
                    TransferAction::Open,
                    Kind::Primary,
                    true,
                )),
        ),
    }
}

impl Workbench {
    pub(super) fn reads_transfer_action(&self, action: TransferAction) {
        match action {
            TransferAction::Open => self.reads_review_reference_send(),
            TransferAction::Start => self.reads_start_reference_send(),
            TransferAction::Stop => self.reads_stop_reference_send(),
            TransferAction::Close => self.reads_update(|r| r.reference_transfer = None),
            TransferAction::Continue => {
                self.reads_update(|r| r.reference_transfer = None);
                self.reads_continue();
            }
            TransferAction::Folder => {
                self.reads_update(|r| r.reference_transfer = None);
                self.reads_reference_folder();
            }
        }
    }

    fn reads_review_reference_send(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        if self.host == sandhill_link::LOCAL {
            return;
        }
        self.reads_update(|r| {
            r.reference_transfer = Some(Transfer::Checking);
            r.action_error = None;
        });
        let wb = self.clone();
        self.task(async move {
            let result: Result<Transfer> = async {
                let server = daemon
                    .call::<ReadsReferenceSend>(Call::ReadsReferenceSend {
                        project: project.clone(),
                        pipeline: false,
                    })
                    .await?;
                if server.files.iter().all(|file| file.ready) {
                    return Ok(Transfer::Ready);
                }
                let (sources, kits) = SendReview::remaining(&server);
                let (mac, _streams) = Daemon::connect(sandhill_link::Target::Local).await?;
                let mac = mac
                    .call::<ReadsReferenceFetchPlan>(Call::PlanReadsReferenceFetch {
                        reference: server.reference.clone(),
                        barcode_kits: kits,
                        source_files: Some(sources.clone()),
                    })
                    .await?;
                Ok(Transfer::Review(Box::new(SendReview {
                    server,
                    mac,
                    sources,
                })))
            }
            .await;
            wb.reads_set_transfer(&project, result);
        });
    }

    fn reads_set_transfer(&self, project: &str, result: Result<Transfer>) {
        if self.project_path().as_deref() == Some(project) {
            self.reads_update(|r| {
                r.reference_transfer =
                    Some(result.unwrap_or_else(|err| Transfer::Failed(format!("{err:#}"))))
            });
        }
    }

    fn reads_start_reference_send(&self) {
        let (Some(server), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(Transfer::Review(review)) = self
            .guide
            .reads
            .with_untracked(|r| r.reference_transfer.clone())
        else {
            return;
        };
        if !review.server.space.enough || !review.mac.problems.is_empty() {
            return;
        }
        self.reads_update(|r| {
            r.reference_transfer = Some(Transfer::Downloading {
                job: None,
                stopping: false,
            });
        });
        let wb = self.clone();
        self.task(async move {
            let result = wb.reads_send_reference(&server, &project, *review).await;
            wb.reads_set_transfer(&project, result);
        });
    }

    async fn reads_send_reference(
        &self,
        server: &Daemon,
        project: &str,
        review: SendReview,
    ) -> Result<Transfer> {
        let (mac, _streams) = Daemon::connect(sandhill_link::Target::Local).await?;
        let mac = Rc::new(mac);
        ensure!(
            self.project_path().as_deref() == Some(project),
            "The analysis has changed."
        );
        if review.mac.download_bytes != 0 {
            let started = mac
                .call::<QuickInstalling>(Call::FetchReadsReference {
                    reference: review.mac.reference,
                    barcode_kits: review.mac.barcode_kits,
                    source_files: Some(review.sources),
                })
                .await?;
            let job =
                install_job::Job::new(started.job, Some(started.log), DOWNLOAD_AND_SEND.into());
            if self.project_path().as_deref() != Some(project) {
                mac.fire(Call::StopTerminal { terminal: job.id });
                anyhow::bail!("The analysis has changed.");
            }
            self.reads_update(|r| {
                r.reference_transfer = Some(Transfer::Downloading {
                    job: Some(Box::new(job.clone())),
                    stopping: false,
                })
            });
            let wb = self.clone();
            let watching = project.to_owned();
            install_job::watch(mac.clone(), &job, move |status| {
                if wb.project_path().as_deref() == Some(&watching) {
                    wb.reads_update(|r| {
                        if let Some(Transfer::Downloading { job: Some(job), .. }) =
                            &mut r.reference_transfer
                        {
                            job.update(status);
                        }
                    });
                    true
                } else {
                    false
                }
            })
            .await;
            let state = self
                .guide
                .reads
                .with_untracked(|r| r.reference_transfer.clone());
            let Some(Transfer::Downloading {
                job: Some(job),
                stopping,
            }) = state
            else {
                anyhow::bail!("The analysis has changed.");
            };
            if stopping {
                return Ok(Transfer::Stopped(
                    "Download stopped. Try again when you’re ready to send the files.",
                ));
            }
            ensure!(
                job.finished == Some(true),
                "The Mac download failed. {}",
                job.output.lines().last().unwrap_or_default()
            );
        }
        // Use the reviewed server plan throughout this send. A new approval
        // cannot silently redirect the in-flight files to a different folder.
        ensure!(
            self.project_path().as_deref() == Some(project),
            "The analysis has changed."
        );
        let mut received: BTreeMap<_, _> = review
            .server
            .files
            .iter()
            .map(|f| (f.name.clone(), f.received))
            .collect();
        let bytes = review.server.files.iter().map(|f| f.bytes).sum();
        self.reads_update(|r| {
            r.reference_transfer = Some(Transfer::Sending {
                received: received.values().sum(),
                bytes,
                stopping: false,
            })
        });
        let sent = sandhill_link::reads::send_reviewed_reference(
            &mac.client(),
            &server.client(),
            project,
            review.server,
            |file| {
                if self.project_path().as_deref() != Some(project) {
                    return false;
                }
                let keep_going = self.guide.reads.with_untracked(|r| {
                    matches!(
                        r.reference_transfer,
                        Some(Transfer::Sending {
                            stopping: false,
                            ..
                        })
                    )
                });
                if keep_going {
                    received.insert(file.name.clone(), file.received);
                    self.reads_update(|r| {
                        r.reference_transfer = Some(Transfer::Sending {
                            received: received.values().sum(),
                            bytes,
                            stopping: false,
                        })
                    });
                }
                keep_going
            },
        )
        .await;
        match sent {
            Ok(_) => Ok(Transfer::Ready),
            Err(sandhill_link::reads::SendError::Stopped) => Ok(Transfer::Stopped(
                "Sending stopped. You can pick up from the last part the server received.",
            )),
            Err(err) => Err(err.into()),
        }
    }

    fn reads_stop_reference_send(&self) {
        let mut terminal = None;
        self.reads_update(|r| match &mut r.reference_transfer {
            Some(Transfer::Sending { stopping, .. }) => *stopping = true,
            Some(Transfer::Downloading {
                job: Some(job),
                stopping,
            }) => {
                *stopping = true;
                terminal = Some(job.id.clone());
            }
            _ => {}
        });
        let Some(terminal) = terminal else {
            return;
        };
        let wb = self.clone();
        self.task(async move {
            let result: Result<()> = async {
                let (mac, _streams) = Daemon::connect(sandhill_link::Target::Local).await?;
                mac.call::<()>(Call::StopTerminal { terminal }).await?;
                Ok(())
            }
            .await;
            if let Err(err) = result {
                wb.reads_update(|r| {
                    if let Some(Transfer::Downloading { stopping, .. }) = &mut r.reference_transfer
                    {
                        *stopping = false;
                        r.action_error = Some(format!("{err:#}"));
                    }
                });
            }
        });
    }
}
