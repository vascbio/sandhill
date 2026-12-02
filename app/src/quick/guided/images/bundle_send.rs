//! Download on This Mac and Send for the cell finders' add-on
//! (`docs/protocol.md`, Cells and markers), as references are sent in the
//! reads Guides: when the server can't reach the internet, This Mac
//! downloads the reviewed layer's pinned bundle, sends it to the server in
//! parts of at most 1 MiB, and the server checks it by its SHA-256 and
//! adds cell finding without the internet.

use std::rc::Rc;

use anyhow::{Context, Result, bail, ensure};
use sandhill_proto::{
    Call, CellFinder, FileBytes, ImageToolsBundleTarget, ImageToolsDownload, ImageToolsUpload,
    ImagingCellToolsReview, QuickInstalling,
};

use super::Work;
use super::cells::AfterTools;
use crate::daemon::Daemon;
use crate::welcome::install_job;
use crate::workbench::{Workbench, now_ms};

pub const DOWNLOAD_AND_SEND: &str = "Download on This Mac and Send";

/// The most sent in one part.
const CHUNK: u64 = 1024 * 1024;

/// Where Download on This Mac and Send is.
#[derive(Clone, Debug, PartialEq)]
pub enum BundleSend {
    /// This Mac downloads the bundle (the job once started).
    Downloading {
        job: Option<Box<install_job::Job>>,
        stopping: bool,
    },
    /// The server has `received` of `size` bytes.
    Sending {
        received: u64,
        size: u64,
        stopping: bool,
    },
    Stopped(&'static str),
    Failed(String),
}

/// A server error that asks for a new review.
fn needs_review(err: &anyhow::Error) -> bool {
    format!("{err:#}").contains("Review sandhill-imaging")
}

impl Workbench {
    fn bundle_update(&self, f: impl FnOnce(&mut Option<BundleSend>)) {
        self.guide.images.update(|g| f(&mut g.cells.send));
    }

    /// Whether this window still shows `project` and the send wasn't
    /// stopped.
    fn bundle_going(&self, project: &str) -> bool {
        self.project_path().as_deref() == Some(project)
            && self.guide.images.with_untracked(|g| {
                matches!(
                    g.cells.send,
                    Some(
                        BundleSend::Downloading {
                            stopping: false,
                            ..
                        } | BundleSend::Sending {
                            stopping: false,
                            ..
                        }
                    )
                )
            })
    }

    /// Download on This Mac and Send: the server's reviewed add-on for
    /// `finder`, then cell finding added from it and the cells found.
    pub fn images_send_bundle(&self, finder: CellFinder) {
        let (Some(server), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        if self.host == sandhill_link::LOCAL {
            return;
        }
        let reviewed = self
            .guide
            .images
            .with_untracked(|g| match g.cells.review_for(finder) {
                Some(Ok(r)) => r.imaging.tools.review.clone().zip(r.bundle_target),
                _ => None,
            });
        self.images_update(|g| {
            g.error = None;
            g.cells.send = Some(BundleSend::Downloading {
                job: None,
                stopping: false,
            });
        });
        let wb = self.clone();
        self.task(async move {
            let server = Rc::new(server);
            let mut sent = match reviewed {
                Some(r) => wb.images_bundle_send(&server, &project, r).await,
                None => Err(anyhow::anyhow!("Review sandhill-imaging first.")),
            };
            // The server's review was replaced (another window, or none
            // yet): review once more and send with the new one.
            if let Err(err) = &sent
                && needs_review(err)
                && wb.bundle_going(&project)
            {
                sent = match wb.images_bundle_review(&server, finder).await {
                    Ok(r) => wb.images_bundle_send(&server, &project, r).await,
                    Err(err) => Err(err),
                };
            }
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            match sent {
                Ok(Some(job)) => {
                    wb.images_update(|g| {
                        g.cells.send = None;
                        g.cells.after_tools = Some(AfterTools::Find);
                        g.cells.tools = None;
                        g.failed = None;
                    });
                    wb.images_follow(Work::Tools, job.job, Some(job.log), now_ms());
                }
                Ok(None) => {}
                Err(err) => wb.bundle_update(|s| {
                    *s = Some(BundleSend::Failed(format!("{err:#}")));
                }),
            }
        });
    }

    /// The server's review for `finder` read again: its token and the
    /// bundle it takes.
    async fn images_bundle_review(
        &self,
        server: &Daemon,
        finder: CellFinder,
    ) -> Result<(String, ImageToolsBundleTarget)> {
        let review = server
            .call::<ImagingCellToolsReview>(Call::PlanImageCellTools { finder })
            .await?;
        let reviewed = review
            .imaging
            .tools
            .review
            .clone()
            .zip(review.bundle_target);
        self.guide
            .images
            .update(|g| g.cells.review = Some((finder, Ok(review))));
        reviewed.context(
            "The server has nothing to add now, or another job is making sandhill-imaging.",
        )
    }

    /// Downloads the bundle on This Mac, sends it, and starts adding it on
    /// the server: its job, or none once stopped.
    async fn images_bundle_send(
        &self,
        server: &Daemon,
        project: &str,
        (review, target): (String, ImageToolsBundleTarget),
    ) -> Result<Option<QuickInstalling>> {
        let (mac, _streams) = Daemon::connect(sandhill_link::Target::Local).await?;
        let mac = Rc::new(mac);
        // This Mac's download, followed as a job.
        let download = mac
            .call::<ImageToolsDownload>(Call::DownloadImageToolsBundle { target })
            .await?;
        let job = install_job::Job::new(
            download.installing.job,
            Some(download.installing.log),
            DOWNLOAD_AND_SEND.into(),
        );
        if !self.bundle_going(project) {
            mac.fire(Call::StopTerminal { terminal: job.id });
            return Ok(None);
        }
        self.bundle_update(|s| {
            *s = Some(BundleSend::Downloading {
                job: Some(Box::new(job.clone())),
                stopping: false,
            })
        });
        let wb = self.clone();
        let watching = project.to_owned();
        install_job::watch(mac.clone(), &job, move |status| {
            if wb.project_path().as_deref() != Some(&watching) {
                return false;
            }
            wb.bundle_update(|s| {
                if let Some(BundleSend::Downloading { job: Some(job), .. }) = s {
                    job.update(status);
                }
            });
            true
        })
        .await;
        let state = self.guide.images.with_untracked(|g| g.cells.send.clone());
        match state {
            Some(BundleSend::Downloading { stopping: true, .. }) => {
                self.bundle_update(|s| {
                    *s = Some(BundleSend::Stopped(
                        "Download stopped. Nothing was sent to the server.",
                    ))
                });
                return Ok(None);
            }
            Some(BundleSend::Downloading { job: Some(job), .. }) => ensure!(
                job.finished == Some(true),
                "The download on This Mac failed. {}",
                job.output.lines().last().unwrap_or_default()
            ),
            _ => return Ok(None),
        }
        // Its checksum, and its size.
        let sum: FileBytes = mac
            .call(Call::ReadBytes {
                path: download.checksum_file.clone(),
                offset: 0,
                limit: Some(256),
            })
            .await?;
        let sum = String::from_utf8(
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, sum.data.trim())
                .context("The bundle's checksum couldn't be read.")?,
        )?
        .trim()
        .to_ascii_lowercase();
        ensure!(
            sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()),
            "The bundle's checksum on This Mac isn't a SHA-256."
        );
        let head: FileBytes = mac
            .call(Call::ReadBytes {
                path: download.path.clone(),
                offset: 0,
                limit: Some(0),
            })
            .await?;
        let size = head.size;
        // Where the server is: a send stopped before picks up there.
        let mut upload: ImageToolsUpload = server
            .call(Call::ReceiveImageToolsBundle {
                review: review.clone(),
                size,
                offset: 0,
                data: String::new(),
            })
            .await?;
        while upload.received < size {
            if !self.bundle_going(project) {
                self.bundle_update(|s| {
                    *s = Some(BundleSend::Stopped(
                        "Sending stopped. Sending again picks up from the last part the server received.",
                    ))
                });
                return Ok(None);
            }
            self.bundle_update(|s| {
                *s = Some(BundleSend::Sending {
                    received: upload.received,
                    size,
                    stopping: false,
                })
            });
            let offset = upload.received;
            let part: FileBytes = mac
                .call(Call::ReadBytes {
                    path: download.path.clone(),
                    offset,
                    limit: Some((size - offset).min(CHUNK)),
                })
                .await?;
            ensure!(
                part.offset == offset && part.size == size && part.mtime_ms == head.mtime_ms,
                "The bundle on This Mac changed while it was sent."
            );
            let next: ImageToolsUpload = server
                .call(Call::ReceiveImageToolsBundle {
                    review: review.clone(),
                    size,
                    offset,
                    data: part.data,
                })
                .await?;
            if next.received <= offset {
                bail!("The server took none of the last part.");
            }
            upload = next;
        }
        ensure!(
            self.project_path().as_deref() == Some(project),
            "The analysis has changed."
        );
        // The server checks it against its own pins and adds it.
        let job = server
            .call::<QuickInstalling>(Call::RunImagingToolsFromFile {
                review,
                model_file: upload.path,
                bundle_sha256: Some(sum),
            })
            .await?;
        Ok(Some(job))
    }

    /// Stop Download or Stop Sending.
    pub fn images_stop_bundle(&self) {
        let mut terminal = None;
        self.bundle_update(|s| match s {
            Some(BundleSend::Sending { stopping, .. }) => *stopping = true,
            Some(BundleSend::Downloading { job, stopping }) => {
                *stopping = true;
                terminal = job.as_ref().map(|j| j.id.clone());
            }
            _ => {}
        });
        let Some(terminal) = terminal else {
            return;
        };
        let wb = self.clone();
        self.task(async move {
            let stopped: Result<()> = async {
                let (mac, _streams) = Daemon::connect(sandhill_link::Target::Local).await?;
                mac.call::<()>(Call::StopTerminal { terminal }).await?;
                Ok(())
            }
            .await;
            if let Err(err) = stopped {
                wb.bundle_update(|s| {
                    if let Some(BundleSend::Downloading { stopping, .. }) = s {
                        *stopping = false;
                    }
                });
                wb.images_update(|g| g.error = Some(format!("{err:#}")));
            }
        });
    }
}
