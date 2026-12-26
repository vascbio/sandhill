//! Review and transfer the pinned files between a Mac and the counting
//! device: Download on This Mac and Send, for single-cell, the quick count
//! and the full pipelines alike (`docs/design/reference-from-mac-plan.md`).

use std::collections::BTreeMap;
use std::rc::Rc;

use anyhow::{Result, ensure};
use nsh_core::prelude::*;
use sandhill_proto::GuidedOutcome;
use sandhill_proto::{
    Call, QuickInstalling, ReadsKit, ReadsReferenceFetchPlan, ReadsReferenceSend,
};

use super::ReadsGuide;
use super::pipeline::view::busy_line;
use super::view::{mark_line, muted, ok_line};
use crate::daemon::Daemon;
use crate::quick::guided::view::{bold, column, row};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{small_button, stop_button};
use crate::welcome::{install_job, widgets::Kind};
use crate::workbench::Workbench;

pub(super) const DOWNLOAD_AND_SEND: &str = "Download on This Mac and Send";
pub(crate) const CONTINUE_COUNTING: &str = "Continue Counting";

/// Who the card works for: the quick count (single-cell's too), or a full
/// pipeline (RNA-seq's, or ATAC-seq's Find the peaks), whose genome and GTF
/// the server takes from the pipeline's own review.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Sender {
    #[default]
    Count,
    Pipeline,
}

/// The analysis's own words on the card.
pub(crate) struct Card<'a> {
    /// The verb that goes on once the files are there: Continue Counting,
    /// or Continue Finding Peaks.
    pub resume: &'a str,
    /// The server's name, as the device capsule shows it.
    pub server: &'a str,
}

/// The words when the server's Sandhill is too old to send for the full
/// pipeline: its reply doesn't say the switch back, or, with no quick
/// count to send for, it refused as for the quick count.
pub(super) fn outdated(
    sender: Sender,
    reply: &Result<ReadsReferenceSend, String>,
    server: &str,
) -> Option<String> {
    let old = match reply {
        Ok(review) => !review.pipeline,
        Err(error) => error.contains("Review and start the count before sending its reference."),
    };
    (sender == Sender::Pipeline && old).then(|| {
        format!("Update Sandhill on {server} to send the reference for the full pipeline.")
    })
}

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
    /// This Mac couldn't download the files either.
    MacFailed(Box<MacFailed>),
}

/// What the card says when this Mac's download failed too.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MacFailed {
    /// The download's own sentence: the job's last line.
    pub(crate) sentence: String,
    /// The site, from the files' addresses, never from the error's words.
    pub(crate) host: String,
    /// This Mac's reference folder for these files, and as shown (`~/…`).
    pub(crate) folder: String,
    pub(crate) shown: String,
}

impl MacFailed {
    /// From the download job's output and the Mac's reviewed files.
    pub(crate) fn new(output: &str, mac: &ReadsReferenceFetchPlan, home: &str) -> Self {
        let last = output
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default()
            .trim();
        let host = mac
            .files
            .iter()
            .filter(|file| !file.ready)
            .chain(&mac.files)
            .find_map(|file| site(&file.url))
            .unwrap_or("the site")
            .to_owned();
        let folder = std::path::Path::new(&mac.reference.folder)
            .parent()
            .map(|release| release.join("sources").to_string_lossy().into_owned())
            .unwrap_or_default();
        let shown = match folder.strip_prefix(home) {
            Some(rest) if !home.is_empty() && rest.starts_with('/') => format!("~{rest}"),
            _ => folder.clone(),
        };
        Self {
            sentence: last.strip_prefix("Error: ").unwrap_or(last).to_owned(),
            host,
            folder,
            shown,
        }
    }
}

/// The site a file's address names: `ftp.ebi.ac.uk`.
fn site(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', ':', '?']).next()?;
    (!host.is_empty()).then_some(host)
}

/// Keeps this Mac from idle sleep while it sends, as jobs do; closing the
/// lid still puts it to sleep. It ends with the guard, and with Sandhill.
pub(crate) struct Awake(Option<std::process::Child>);

impl Awake {
    pub(crate) fn new() -> Self {
        Self::with(
            "/usr/bin/caffeinate",
            &["-i", "-s", "-w", &std::process::id().to_string()],
        )
    }

    fn with(program: &str, args: &[&str]) -> Self {
        Self(
            std::process::Command::new(program)
                .args(args)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok(),
        )
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Runs `send` with this Mac kept awake, from before its first part until
/// it returns: sent, stopped or failed.
pub(crate) async fn kept_awake<T>(awake: Awake, send: impl std::future::Future<Output = T>) -> T {
    let _awake = awake;
    send.await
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
    /// Show in Finder: this Mac's reference folder.
    Reveal,
}

pub(super) fn transfer_view(
    transfer: &Transfer,
    card: &Card,
    act: &Rc<dyn Fn(TransferAction)>,
) -> View {
    let button = |label: &str, action: TransferAction, kind: Kind, enabled| {
        let act = act.clone();
        let press = move || act(action);
        match action {
            TransferAction::Stop => stop_button(label, kind, enabled, press),
            _ => small_button(label, kind, enabled, press),
        }
    };
    // Each line and button at its own width from the left, as the Guide's
    // steps place theirs: a button alone under a line (Stop Download, Stop
    // Sending, the Continue button) was stretched across the column
    // (Juanjose, 2026-12-14).
    let body = column()
        .items_start()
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
                .child(muted(if mac.download_bytes == 0 {
                    format!(
                        "This Mac has the checked files · {} free",
                        decimal_size(mac.space.free_bytes)
                    )
                } else {
                    format!(
                        "This Mac · {} to download · {} free",
                        decimal_size(mac.download_bytes),
                        decimal_size(mac.space.free_bytes)
                    )
                }))
                .child(muted(format!(
                    "{} · {} left to send · {} free",
                    card.server,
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
                    .child(muted(format!(
                        "{} needs more free space to receive the files.",
                        card.server
                    )))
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
            let mut body = body.child(busy_line("Downloading the checked files on this Mac…"));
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
            .child(busy_line(format!(
                "Sending to {} · {} of {}",
                card.server,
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
            .child(ok_line(format!(
                "{} checked the files against their pinned checksums. {} uses them.",
                card.server, card.resume
            )))
            .child(
                button(card.resume, TransferAction::Continue, Kind::Primary, true)
                    .test_id("reads-send-continue"),
            ),
        Transfer::Stopped(message) => body.child(muted(*message)).child(
            row()
                .child(button("Close", TransferAction::Close, Kind::Plain, true))
                .child(
                    button("Send Again", TransferAction::Open, Kind::Primary, true)
                        .test_id("reads-send-again"),
                ),
        ),
        Transfer::Failed(error) => body
            .child(mark_line(GuidedOutcome::Fail, error.clone(), true))
            .child(
                row()
                    .child(button("Close", TransferAction::Close, Kind::Plain, true))
                    .child(button(
                        "Try Again",
                        TransferAction::Open,
                        Kind::Primary,
                        true,
                    )),
            ),
        Transfer::MacFailed(failed) => body
            .child(mark_line(
                GuidedOutcome::Fail,
                "This Mac couldn’t download the files.",
                false,
            ))
            .children((!failed.sentence.is_empty()).then(|| muted(failed.sentence.clone())))
            .child(muted(format!(
                "When neither device can reach {}, the site may be turning connections away for now. Try again later or from another network, or download the files another way and put them in this Mac’s reference folder ({}): Sandhill reuses files whose sizes and checksums match.",
                failed.host, failed.shown
            )))
            .child(
                row()
                    .child(button("Close", TransferAction::Close, Kind::Plain, true))
                    .child(
                        button("Show in Finder", TransferAction::Reveal, Kind::Plain, true)
                            .test_id("reads-send-reveal"),
                    )
                    .child(button(
                        "Try Again",
                        TransferAction::Open,
                        Kind::Primary,
                        true,
                    )),
            ),
    }
}

/// The card's state for `sender`.
fn card(r: &mut ReadsGuide, sender: Sender) -> &mut Option<Transfer> {
    match sender {
        Sender::Count => &mut r.reference_transfer,
        Sender::Pipeline => &mut r.pipeline.reference_transfer,
    }
}

impl Workbench {
    pub(crate) fn reads_transfer_action(&self, sender: Sender, action: TransferAction) {
        match action {
            TransferAction::Open => self.reads_review_reference_send(sender),
            TransferAction::Start => self.reads_start_reference_send(sender),
            TransferAction::Stop => self.reads_stop_reference_send(sender),
            TransferAction::Close => self.reads_update(|r| *card(r, sender) = None),
            TransferAction::Continue => {
                self.reads_update(|r| *card(r, sender) = None);
                match sender {
                    Sender::Count => self.reads_continue(),
                    Sender::Pipeline => self.pipeline_continue(),
                }
            }
            TransferAction::Folder => {
                self.reads_update(|r| *card(r, sender) = None);
                self.reads_reference_folder();
            }
            TransferAction::Reveal => {
                if let Some(Transfer::MacFailed(failed)) = self.reads_card(sender) {
                    crate::panes::files::reveal(self, failed.folder);
                }
            }
        }
    }

    /// The card's state for `sender`, as last drawn.
    fn reads_card(&self, sender: Sender) -> Option<Transfer> {
        self.guide.reads.with_untracked(|r| match sender {
            Sender::Count => r.reference_transfer.clone(),
            Sender::Pipeline => r.pipeline.reference_transfer.clone(),
        })
    }

    fn reads_review_reference_send(&self, sender: Sender) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        if self.host == sandhill_link::LOCAL {
            return;
        }
        self.reads_update(|r| {
            *card(r, sender) = Some(Transfer::Checking);
            r.action_error = None;
            r.pipeline.action_error = None;
        });
        let server_name = crate::welcome::host_label(&self.host);
        let wb = self.clone();
        self.task(async move {
            let result: Result<Transfer> = async {
                let reply = daemon
                    .call::<ReadsReferenceSend>(Call::ReadsReferenceSend {
                        project: project.clone(),
                        pipeline: sender == Sender::Pipeline,
                    })
                    .await
                    .map_err(|err| format!("{err:#}"));
                if let Some(words) = outdated(sender, &reply, &server_name) {
                    return Ok(Transfer::Failed(words));
                }
                let server = reply.map_err(anyhow::Error::msg)?;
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
            wb.reads_set_transfer(sender, &project, result);
        });
    }

    fn reads_set_transfer(&self, sender: Sender, project: &str, result: Result<Transfer>) {
        if self.project_path().as_deref() == Some(project) {
            self.reads_update(|r| {
                *card(r, sender) =
                    Some(result.unwrap_or_else(|err| Transfer::Failed(format!("{err:#}"))))
            });
        }
    }

    fn reads_start_reference_send(&self, sender: Sender) {
        let (Some(server), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let Some(Transfer::Review(review)) = self.reads_card(sender) else {
            return;
        };
        if !review.server.space.enough || !review.mac.problems.is_empty() {
            return;
        }
        self.reads_update(|r| {
            *card(r, sender) = Some(Transfer::Downloading {
                job: None,
                stopping: false,
            });
        });
        let wb = self.clone();
        self.task(async move {
            let result = wb
                .reads_send_reference(sender, &server, &project, *review)
                .await;
            wb.reads_set_transfer(sender, &project, result);
        });
    }

    async fn reads_send_reference(
        &self,
        sender: Sender,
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
        let home = std::env::var("HOME").unwrap_or_default();
        let mac_failed = |output: &str| MacFailed::new(output, &review.mac, &home);
        if review.mac.download_bytes != 0 {
            let started = mac
                .call::<QuickInstalling>(Call::FetchReadsReference {
                    reference: review.mac.reference.clone(),
                    barcode_kits: review.mac.barcode_kits.clone(),
                    source_files: Some(review.sources.clone()),
                })
                .await?;
            let job =
                install_job::Job::new(started.job, Some(started.log), DOWNLOAD_AND_SEND.into());
            if self.project_path().as_deref() != Some(project) {
                mac.fire(Call::StopTerminal { terminal: job.id });
                anyhow::bail!("The analysis has changed.");
            }
            self.reads_update(|r| {
                *card(r, sender) = Some(Transfer::Downloading {
                    job: Some(Box::new(job.clone())),
                    stopping: false,
                })
            });
            let wb = self.clone();
            let watching = project.to_owned();
            install_job::watch(mac.clone(), &job, move |status| {
                if wb.project_path().as_deref() == Some(&watching) {
                    wb.reads_update(|r| {
                        if let Some(Transfer::Downloading { job: Some(job), .. }) = card(r, sender)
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
            let state = self.reads_card(sender);
            let Some(Transfer::Downloading {
                job: Some(job),
                stopping,
            }) = state
            else {
                anyhow::bail!("The analysis has changed.");
            };
            if stopping {
                return Ok(Transfer::Stopped(
                    "Download stopped. This Mac keeps the files it finished; Send Again downloads the rest.",
                ));
            }
            if job.finished != Some(true) {
                return Ok(Transfer::MacFailed(Box::new(mac_failed(&job.output))));
            }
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
            *card(r, sender) = Some(Transfer::Sending {
                received: received.values().sum(),
                bytes,
                stopping: false,
            })
        });
        let (local, remote) = (mac.client(), server.client());
        let sending = sandhill_link::reads::send_reviewed_reference(
            &local,
            &remote,
            project,
            review.server,
            |file| {
                if self.project_path().as_deref() != Some(project) {
                    return false;
                }
                let keep_going = matches!(
                    self.reads_card(sender),
                    Some(Transfer::Sending {
                        stopping: false,
                        ..
                    })
                );
                if keep_going {
                    received.insert(file.name.clone(), file.received);
                    self.reads_update(|r| {
                        *card(r, sender) = Some(Transfer::Sending {
                            received: received.values().sum(),
                            bytes,
                            stopping: false,
                        })
                    });
                }
                keep_going
            },
        );
        let sent = kept_awake(Awake::new(), sending).await;
        match sent {
            Ok(_) => Ok(Transfer::Ready),
            Err(sandhill_link::reads::SendError::Stopped) => Ok(Transfer::Stopped(
                "Sending stopped. You can pick up from the last part the server received.",
            )),
            Err(err) => Err(err.into()),
        }
    }

    fn reads_stop_reference_send(&self, sender: Sender) {
        let mut terminal = None;
        self.reads_update(|r| match card(r, sender) {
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
                    if let Some(Transfer::Downloading { stopping, .. }) = card(r, sender) {
                        *stopping = false;
                        let error = Some(format!("{err:#}"));
                        match sender {
                            Sender::Count => r.action_error = error,
                            Sender::Pipeline => r.pipeline.action_error = error,
                        }
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel drawn without a window, in a column as wide as Juanjose's.
    mod drawn {
        use std::rc::Rc;
        use std::sync::Mutex;
        use std::time::Duration;

        use nsh_core::prelude::*;
        use nsh_testing::Headless;

        use super::super::{Card, Transfer, TransferAction, transfer_view};
        use crate::look;
        use crate::welcome::install_job::Job;

        static CASE: Mutex<Option<fn() -> Transfer>> = Mutex::new(None);
        static SERIAL: Mutex<()> = Mutex::new(());

        #[component]
        fn Panel() -> impl IntoElement {
            let make = CASE.lock().unwrap().take().expect("a case");
            let act: Rc<dyn Fn(TransferAction)> = Rc::new(|_| {});
            let card = Card {
                resume: "Continue Counting",
                server: "lab-server",
            };
            view()
                .size_full()
                .test_id("panel")
                .child(transfer_view(&make(), &card, &act))
        }

        fn downloading() -> Transfer {
            Transfer::Downloading {
                job: Some(Box::new(Job {
                    id: "job".into(),
                    log: None,
                    title: "Download on This Mac and Send".into(),
                    output: "GRCh38.primary_assembly.genome.fa.gz: 297 MB of 849 MB downloaded\n"
                        .into(),
                    finished: None,
                    details: false,
                    change: None,
                    failure: None,
                    developer_tools: None,
                })),
                stopping: false,
            }
        }

        fn sending() -> Transfer {
            Transfer::Sending {
                received: 297_000_000,
                bytes: 849_000_000,
                stopping: false,
            }
        }

        /// Juanjose, 2026-12-14: Stop Download stretched across the whole
        /// column. Each button alone under a line is as wide as its label
        /// and its padding, at the panel's left edge.
        #[test]
        fn a_button_alone_in_the_panel_is_as_wide_as_its_label() {
            for (make, label) in [
                (downloading as fn() -> Transfer, "Stop Download"),
                (sending, "Stop Sending"),
                (|| Transfer::Ready, "Continue Counting"),
            ] {
                let _turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
                *CASE.lock().unwrap() = Some(make);
                let mut config =
                    nsh_engine::EngineConfig::new(nsh_testing::windowed_root::<Panel>());
                config.environment.os = nsh_core::platform::Os::MacOs;
                config.viewport = nsh_core::geometry::size(px(1400.0), px(400.0));
                let mut app = Headless::start(config).unwrap();
                app.wait_for_within(&format!("text:{label}"), Duration::from_secs(10))
                    .unwrap();
                let at = |q: &str| app.screen().layout(q).unwrap().unwrap().bounds;
                let button = at(&format!("role:button[{label}]"));
                let words = at(&format!("text:{label}"));
                let panel = at("id:reads-reference-transfer");
                let most = words.size.width.0 + 2.0 * look::GAP_8 + 2.0;
                assert!(
                    button.size.width.0 <= most + 0.5,
                    "{label} is {} wide for words {} wide",
                    button.size.width.0,
                    words.size.width.0
                );
                assert!(
                    (button.origin.x.0 - panel.origin.x.0).abs() < 0.5,
                    "{label} starts at {} in a panel at {}",
                    button.origin.x.0,
                    panel.origin.x.0
                );
            }
        }
    }

    fn alive(pid: u32) -> bool {
        std::process::Command::new("/bin/kill")
            .args(["-0", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    #[test]
    fn the_mac_stays_awake_from_the_first_part_to_the_end_stop_or_error() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        for outcome in [
            Ok(()),
            Err(sandhill_link::reads::SendError::Stopped),
            Err(sandhill_link::reads::SendError::Progress),
        ] {
            // A stand-in for caffeinate, which is still running while the
            // parts go and gone once the send returns, however it ends.
            let awake = Awake::with("/bin/sleep", &["30"]);
            let pid = awake.0.as_ref().unwrap().id();
            let ended = runtime.block_on(kept_awake(awake, async {
                assert!(alive(pid), "awake while sending");
                outcome
            }));
            assert!(!alive(pid), "asleep again after {ended:?}");
        }
        // The real one keeps the Mac from idle sleep as jobs do.
        let awake = Awake::new();
        assert!(awake.0.is_some());
    }
}
