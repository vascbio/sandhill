//! Download on This Mac and Send (`docs/design/fastq-bulk-plan.md`,
//! section 4 and phase 3; not drawn, so built in the look of the count's
//! review): for a server that can't reach the reference's download site,
//! this Mac downloads the same pinned files into its own reference folder
//! and sends them over the open Sandhill connection; the server checks
//! them, then Continue Counting builds its own index. A later attempt picks
//! up from the bytes the server already has.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, QuickInstalling, ReadsReferenceFetchPlan, ReadsReferenceSend, ReadsReferenceSendFile,
    ReadsRunState, ReadsSpace,
};

use super::cells::Fix;
use super::view::{mark_line, muted, review_box};
use super::words::{self, Device};
use crate::look;
use crate::quick::guided::view::{GUIDE_PROSE, row, t};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{gp, line, small_button};
use crate::welcome::install_job::{self, Job};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

/// Where Download on This Mac and Send is.
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    /// Reading what the server needs and what this Mac would download.
    Reviewing,
    /// The review, waiting for Download and Send.
    Review,
    /// This Mac downloads and checks the files, as a job.
    Downloading,
    /// The checked files go to the server, piece by piece.
    Sending,
    /// Every file is on the server: counting picks up again.
    Sent,
}

/// What each device says before anything downloads or is sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Review {
    /// The server's approved reference, its files and the space it has.
    pub server: ReadsReferenceSend,
    /// This Mac's download: its own folder, what is new, the space.
    pub mac: ReadsReferenceFetchPlan,
}

/// Stops the sending: dropping its future (the server keeps what it has).
#[derive(Clone, Default)]
pub struct Stopper(Option<Rc<tokio::task::AbortHandle>>);

impl Stopper {
    fn stop(&self) {
        if let Some(handle) = &self.0 {
            handle.abort();
        }
    }
}

impl PartialEq for Stopper {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for Stopper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Stopper")
    }
}

/// Download on This Mac and Send, once asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Sending {
    pub stage: Stage,
    pub review: Option<Review>,
    pub error: Option<String>,
    /// This Mac's download, while it runs and after.
    pub job: Option<Job>,
    /// The bytes on the server so far, of all the files.
    pub sent: u64,
    pub total: u64,
    pub stopper: Stopper,
}

impl Sending {
    fn new() -> Self {
        Sending {
            stage: Stage::Reviewing,
            review: None,
            error: None,
            job: None,
            sent: 0,
            total: 0,
            stopper: Stopper::default(),
        }
    }
}

// ---- Words ----------------------------------------------------------------------

/// "Download the human reference (GENCODE 50) on this Mac, then send it to
/// lab-server."
pub fn head(review: &Review, device: &Device) -> String {
    format!(
        "Download {} on this Mac, then send it to {}.",
        words::reference_phrase(&review.server.reference),
        device.label
    )
}

/// This Mac's line: what it downloads, from where, into which folder.
pub fn mac_line(review: &Review) -> String {
    let mac = &review.mac;
    let folder = words::parent_folder(&mac.reference.folder);
    if mac.download_bytes == 0 {
        return format!("Already on this Mac, checked, in {folder}.");
    }
    let (from, checks) = words::source_words(&mac.reference);
    format!(
        "{} from {from} into {folder}, checked against {checks}.",
        decimal_size(mac.download_bytes)
    )
}

/// The server's line: what is sent, where it goes, what the server does.
pub fn server_line(review: &Review, device: &Device) -> String {
    let total: u64 = review.server.files.iter().map(|f| f.bytes).sum();
    let have: u64 = review.server.files.iter().map(|f| f.received).sum();
    let folder = words::parent_folder(&review.server.reference.folder);
    let mut line = format!(
        "{} sent over the open connection into {folder}. {} checks the files, then builds its own index when counting goes on.",
        decimal_size(total),
        device.label
    );
    if have > 0 && have < total {
        line.push_str(&format!(
            " {} are there already; sending picks up from there.",
            decimal_size(have)
        ));
    }
    line
}

/// A disk's line in the review: "412 GB free on /: this needs about 1.2
/// GB.", or why it is too small.
pub fn space_line(space: &ReadsSpace, who: &str) -> (bool, String) {
    if space.enough {
        (
            true,
            format!(
                "{} free on {}: this needs about {}.",
                decimal_size(space.free_bytes),
                space.path,
                decimal_size(space.needed_bytes)
            ),
        )
    } else {
        (
            false,
            format!(
                "{who} has {} free on {}; this needs about {}, and Sandhill keeps {} free.",
                decimal_size(space.free_bytes),
                space.path,
                decimal_size(space.needed_bytes),
                decimal_size(space.reserve_bytes)
            ),
        )
    }
}

/// The review can't go on: the background programs' problems, or a disk.
pub fn refused(review: &Review) -> bool {
    !review.mac.problems.is_empty()
        || !review.mac.space.enough
        || (!review.server.space.enough && review.server.files.iter().any(|f| !f.ready))
}

/// "Sending the human reference to lab-server: 640 MB of 1.2 GB".
pub fn sending_line(sending: &Sending, review: Option<&Review>, device: &Device) -> String {
    let what = review.map_or_else(
        || "the reference".to_string(),
        |r| match &r.server.reference.origin {
            sandhill_proto::ReadsReferenceOrigin::Files { .. } => "your reference".to_string(),
            _ => format!("the {} reference", words::organism_of(&r.server.reference)),
        },
    );
    format!(
        "Sending {what} to {}: {} of {}",
        device.label,
        decimal_size(sending.sent),
        decimal_size(sending.total)
    )
}

/// The verb: a download first, or only the sending.
pub fn verb(review: &Review) -> &'static str {
    if review.mac.download_bytes == 0 {
        "Send"
    } else {
        "Download and Send"
    }
}

// ---- Drawing --------------------------------------------------------------------

fn fix_button(label: &str, fix: Fix, send: &Rc<dyn Fn(Fix)>, on: bool, kind: Kind) -> View {
    let send = send.clone();
    small_button(label, kind, on, move || send(fix.clone()))
}

fn section(s: &str) -> View {
    let p = gp();
    view().child(
        text(s.to_string())
            .text_size(move || px(look::small()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.muted)
            .pt(px(look::GAP_4)),
    )
}

fn wide(s: String) -> View {
    view().child(t(s).max_w(px(GUIDE_PROSE + 56.0)))
}

/// Download on This Mac and Send on Count the reads: its review, then the
/// download on this Mac, the sending, and what went wrong.
pub(crate) fn sending_view(sending: &Sending, device: &Device, send: &Rc<dyn Fn(Fix)>) -> View {
    let p = gp();
    let mut b = review_box("reads-send-review");
    match (&sending.stage, &sending.review) {
        (Stage::Reviewing, _) => {
            b = b.child(muted("Reading what this Mac and the server need…"));
        }
        (Stage::Review, Some(review)) => {
            b = b
                .child(
                    view().child(
                        t(head(review, device))
                            .font_weight(FontWeight::MEDIUM)
                            .max_w(px(GUIDE_PROSE + 56.0)),
                    ),
                )
                .child(section("This Mac"))
                .child(wide(mac_line(review)));
            let (ok, said) = space_line(&review.mac.space, "This Mac");
            b = b.child(mark_line(
                if ok {
                    sandhill_proto::GuidedOutcome::Pass
                } else {
                    sandhill_proto::GuidedOutcome::Fail
                },
                said,
                false,
            ));
            b = b
                .child(section(device.label))
                .child(wide(server_line(review, device)));
            let (ok, said) = space_line(&review.server.space, device.label);
            b = b.child(mark_line(
                if ok {
                    sandhill_proto::GuidedOutcome::Pass
                } else {
                    sandhill_proto::GuidedOutcome::Fail
                },
                said,
                false,
            ));
            for problem in &review.mac.problems {
                b = b.child(
                    view().child(line(problem.clone(), p.err).max_w(px(GUIDE_PROSE + 56.0))),
                );
            }
            let on = !refused(review);
            b = b.child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(look::GAP_8))
                    .child(
                        fix_button("Cancel", Fix::SendCancel, send, true, Kind::Plain)
                            .test_id("reads-send-cancel"),
                    )
                    .child(
                        fix_button(verb(review), Fix::SendStart, send, on, Kind::Primary)
                            .test_id("reads-send-run"),
                    ),
            );
        }
        (Stage::Downloading, _) => {
            if let Some(job) = &sending.job {
                let toggle: Rc<dyn Fn()> = {
                    let send = send.clone();
                    Rc::new(move || send(Fix::SendDetails))
                };
                b = b.child(install_job::job_view(job, toggle, None));
            }
            b = b.child(
                row().child(
                    fix_button("Stop", Fix::SendStop, send, true, Kind::Plain)
                        .test_id("reads-send-stop"),
                ),
            );
        }
        (Stage::Sending, review) => {
            b = b.child(super::pipeline::view::busy_line(sending_line(
                sending,
                review.as_ref(),
                device,
            )));
            b = b.child(
                row().child(
                    fix_button("Stop", Fix::SendStop, send, true, Kind::Plain)
                        .test_id("reads-send-stop"),
                ),
            );
        }
        (Stage::Sent, _) => {
            b = b.child(super::view::ok_line(format!(
                "Sent. {} checks the files and builds its index as counting goes on.",
                device.label
            )));
        }
        (Stage::Review, None) => {}
    }
    if let Some(err) = &sending.error {
        b = b.child(view().child(line(err.clone(), p.err).max_w(px(GUIDE_PROSE + 56.0))));
        if sending.stage != Stage::Review {
            b = b.child(
                row()
                    .child(
                        fix_button("Cancel", Fix::SendCancel, send, true, Kind::Plain)
                            .test_id("reads-send-cancel"),
                    )
                    .child(
                        fix_button("Try Again", Fix::Send, send, true, Kind::Plain)
                            .test_id("reads-send-again"),
                    ),
            );
        }
    }
    b
}

// ---- On the workbench -------------------------------------------------------------

fn this_mac() -> Option<Rc<crate::daemon::Daemon>> {
    crate::welcome::Welcome::current()?.daemon(sandhill_link::LOCAL)
}

impl Workbench {
    fn send_update(&self, f: impl FnOnce(&mut Sending)) {
        self.guide.reads.update(|r| {
            if let Some(s) = r.send.as_mut() {
                f(s);
            }
        });
    }

    /// Download on This Mac and Send: its review, in place. Both devices
    /// are asked; nothing downloads or is sent yet.
    pub fn reads_send_open(&self) {
        let (Some(server), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.guide.reads.update(|r| r.send = Some(Sending::new()));
        let Some(mac) = this_mac() else {
            self.send_update(|s| {
                s.stage = Stage::Review;
                s.error = Some(
                    "This Mac’s background program isn’t running. Open Welcome, then try again."
                        .into(),
                );
            });
            return;
        };
        let asked = server.call::<ReadsReferenceSend>(Call::ReadsReferenceSend {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let server_review = match asked.await {
                Ok(review) => review,
                Err(err) => {
                    wb.send_update(|s| {
                        s.stage = Stage::Review;
                        s.error = Some(format!("{err:#}"));
                    });
                    return;
                }
            };
            let planned = mac
                .call::<ReadsReferenceFetchPlan>(Call::PlanReadsReferenceFetch {
                    reference: server_review.reference.clone(),
                    barcode_kits: Vec::new(),
                    source_files: None,
                })
                .await;
            wb.send_update(|s| {
                s.stage = Stage::Review;
                match planned {
                    Ok(mac_plan) => {
                        s.review = Some(Review {
                            server: server_review,
                            mac: mac_plan,
                        });
                        s.error = None;
                    }
                    Err(err) => s.error = Some(format!("{err:#}")),
                }
            });
        });
    }

    /// Download and Send: this Mac's download as a job, then the sending.
    pub fn reads_send_start(&self) {
        let Some(review) = self
            .guide
            .reads
            .with_untracked(|r| r.send.as_ref().and_then(|s| s.review.clone()))
        else {
            return;
        };
        if review.mac.download_bytes == 0 {
            return self.reads_send_files();
        }
        let Some(mac) = this_mac() else {
            return;
        };
        self.send_update(|s| {
            s.stage = Stage::Downloading;
            s.error = None;
            s.job = None;
        });
        let started = mac.call::<QuickInstalling>(Call::FetchReadsReference {
            reference: review.mac.reference.clone(),
            barcode_kits: Vec::new(),
            source_files: None,
        });
        let wb = self.clone();
        self.task(async move {
            let started = match started.await {
                Ok(started) => started,
                Err(err) => {
                    wb.send_update(|s| {
                        s.stage = Stage::Review;
                        s.error = Some(format!("{err:#}"));
                    });
                    return;
                }
            };
            let job = Job::new(
                started.job,
                Some(started.log),
                "Downloading the reference on this Mac".into(),
            );
            let id = job.id.clone();
            wb.send_update(|s| s.job = Some(job.clone()));
            let follow = wb.clone();
            install_job::watch(mac, &job, move |status| {
                let (mut found, mut worked, mut failed) = (false, false, false);
                follow.send_update(|s| {
                    if let Some(job) = s.job.as_mut().filter(|job| job.id == id) {
                        found = true;
                        job.update(status);
                        worked = job.finished == Some(true);
                        failed = job.finished == Some(false);
                    }
                });
                if worked {
                    follow.reads_send_files();
                } else if failed {
                    follow.send_update(|s| {
                        s.error = Some(
                            "This Mac couldn’t download the reference. Show Details has its log."
                                .into(),
                        );
                    });
                }
                found
            })
            .await;
        });
    }

    /// The checked files go to the server; then counting picks up again.
    fn reads_send_files(&self) {
        let (Some(server), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(mac) = this_mac() else {
            return;
        };
        let total = self.guide.reads.with_untracked(|r| {
            r.send
                .as_ref()
                .and_then(|s| s.review.as_ref())
                .map_or(0, |review| {
                    review.server.files.iter().map(|f| f.bytes).sum()
                })
        });
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<ReadsReferenceSendFile>();
        let (local, remote) = (mac.client(), server.client());
        let sending_project = project.clone();
        let handle = crate::daemon::runtime().spawn(async move {
            let mut sent: std::collections::BTreeMap<String, u64> = Default::default();
            sandhill_link::reads::send_reference(&local, &remote, &sending_project, |file| {
                sent.insert(file.name.clone(), file.received);
                let _ = tx.send(ReadsReferenceSendFile {
                    name: file.name.clone(),
                    bytes: file.bytes,
                    received: sent.values().sum(),
                    ready: file.ready,
                });
            })
            .await
            .map(|_| ())
            .map_err(|err| err.to_string())
        });
        self.send_update(|s| {
            s.stage = Stage::Sending;
            s.error = None;
            s.total = total;
            s.sent = 0;
            s.stopper = Stopper(Some(Rc::new(handle.abort_handle())));
        });
        let wb = self.clone();
        self.task(async move {
            while let Some(progress) = rx.recv().await {
                wb.send_update(|s| s.sent = progress.received);
            }
            let result = match handle.await {
                Ok(result) => result,
                // Stopped: the server keeps what it has for the next try.
                Err(err) if err.is_cancelled() => return,
                Err(err) => Err(err.to_string()),
            };
            if wb.project_path().as_deref() != Some(project.as_str()) {
                return;
            }
            match result {
                Ok(()) => {
                    wb.send_update(|s| {
                        s.stage = Stage::Sent;
                        s.sent = s.total;
                        s.stopper = Stopper::default();
                    });
                    wb.reads_send_continue();
                }
                Err(err) => wb.send_update(|s| {
                    s.stage = Stage::Review;
                    s.error = Some(err);
                    s.stopper = Stopper::default();
                }),
            }
        });
    }

    /// Every file is on the server: Continue Counting there, which checks
    /// them and builds the index.
    fn reads_send_continue(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let continued = daemon.call::<ReadsRunState>(Call::ContinueReads {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let continued = continued.await;
            if wb.project_path().as_deref() != Some(project.as_str()) {
                return;
            }
            match continued {
                Ok(state) => {
                    let running = words::running(state.stage);
                    wb.guide.reads.update(|r| {
                        r.state = Some(state);
                        r.send = None;
                    });
                    if running {
                        wb.reads_follow();
                    }
                }
                Err(err) => wb.send_update(|s| s.error = Some(format!("{err:#}"))),
            }
        });
    }

    /// Stop: the download on this Mac, or the sending.
    pub fn reads_send_stop(&self) {
        let (stage, job, stopper) = self.guide.reads.with_untracked(|r| {
            r.send
                .as_ref()
                .map_or((None, None, Stopper::default()), |s| {
                    (
                        Some(s.stage.clone()),
                        s.job.as_ref().map(|j| j.id.clone()),
                        s.stopper.clone(),
                    )
                })
        });
        match stage {
            Some(Stage::Sending) => stopper.stop(),
            Some(Stage::Downloading) => {
                if let (Some(mac), Some(id)) = (this_mac(), job) {
                    let stopped =
                        mac.call::<serde_json::Value>(Call::StopTerminal { terminal: id });
                    self.task(async move {
                        let _ = stopped.await;
                    });
                }
            }
            _ => {}
        }
        self.guide.reads.update(|r| r.send = None);
    }
}
