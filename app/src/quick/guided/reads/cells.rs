//! The single-cell details on the shared FASTQ pages.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedOutcome, ReadsAction, ReadsCheckDecision, ReadsCheckStage, ReadsKit, ReadsRunState,
};

use super::view::{Act, mark_line, muted};
use super::{ReadsGuide, words};
use crate::look;
use crate::quick::guided::view::{column, row};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::small_button;
use crate::welcome::widgets::Kind;

pub(super) const READS: &str = "Check that each library has read 1 and read 2. Sandhill joins lanes and runs with the same library name. Give libraries from the same sample the same sample name. Sandhill counts each library separately, then joins their cells.";
pub(super) const COUNT: &str = "Simpleaf counts molecules from exons and introns. Sandhill finds the kit from the reads and calls cells using the same two steps as Cell Ranger.";
pub(super) const QUALITY: &str = "Read quality checks each library and how its cells were found. The Quality check looks at the individual cells.";
pub(in crate::quick::guided) const SAMPLE_WAIT: &str =
    "You can name conditions now. Cell and gene numbers appear after counting.";
pub(super) const QUALITY_LOOK: &str = "a steep drop in the barcode rank plot, over 75% valid barcodes and at least 70% of placed reads in cells. Around 20,000 read pairs per cell is a common starting depth. Median genes per cell depends on the tissue. High saturation means more sequencing may find few new molecules.";

/// A way forward on the FASTQ pages, for single-cell and the quick count.
#[derive(Clone)]
pub(crate) enum Fix {
    Kit(String, ReadsKit),
    Swap(String),
    ChooseFiles(String),
    Organism,
    ReferenceFolder,
    Transfer(super::reference_send::TransferAction),
    Space,
    Server,
    RepairTools,
    Decide(String, ReadsCheckDecision),
    LeaveFailed(String),
    PlanCleanup,
    Clean,
    CancelCleanup,
    /// The quick count: Your reads, where the files and organism change.
    OpenReads,
    /// Go On for every sample the check asked about.
    GoOnAll(Vec<String>),
    /// Use the Smaller Index: the review again, with the smaller index.
    SmallerIndex,
    /// Try Again: the same count, picked up again.
    TryAgain,
    /// Download on This Mac and Send, for a server that can't download.
    Send,
    /// Leave Out a Sample…: ask in its row (a menu first for several).
    PickLeaveOut,
    /// Cancel a question asked in its row.
    CancelAsk,
    /// Clean Up: ask in its row.
    AskCleanup,
    /// Download on This Mac and Send: its verb, Cancel, Stop, the log.
    SendStart,
    SendCancel,
    SendStop,
    SendDetails,
}

fn action(label: &str, fix: Fix, send: &Rc<dyn Fn(Fix)>, on: bool, kind: Kind) -> View {
    let send = send.clone();
    small_button(label, kind, on, move || send(fix.clone()))
}

pub(super) fn check(guide: &ReadsGuide, send: &Rc<dyn Fn(Fix)>) -> Option<View> {
    let state = guide.state.as_ref()?;
    let checking = state.quick_check.stage == ReadsCheckStage::Checking;
    let paused = state.quick_check.stage == ReadsCheckStage::Paused;
    if !checking && !paused {
        return None;
    }
    let mut body = column().child(super::view::title(if checking {
        "Checking the reads"
    } else {
        "Check these libraries"
    }));
    if checking && let Some(name) = &state.quick_check.sample {
        body = body.child(muted(format!(
            "Checking up to 100,000 read pairs from {name}."
        )));
    }
    for row in &state.quick_check.samples {
        if let Some(evidence) = &row.kit {
            let kit = evidence.kit.map_or("Kit unclear", ReadsKit::label);
            body = body.child(muted(format!(
                "{} · {kit} · Read 1 is {} letters · {:.0}% valid barcodes",
                row.sample, evidence.read1_letters, evidence.percent_valid_barcodes
            )));
        }
    }
    for issue in &state.quick_check.problems {
        let Some(sample) = &issue.sample else {
            continue;
        };
        body = body
            .child(mark_line(
                GuidedOutcome::Warning,
                issue.message.clone(),
                true,
            ))
            .child(muted(issue.advice.clone()));
        let mut buttons = row().flex_wrap();
        let on = !guide.sending && !guide.saving;
        for &choice in &issue.actions {
            match choice {
                ReadsAction::ChooseKit => {
                    for kit in ReadsKit::ALL {
                        buttons = buttons.child(action(
                            kit.label(),
                            Fix::Kit(sample.clone(), kit),
                            send,
                            on,
                            Kind::Plain,
                        ));
                    }
                }
                ReadsAction::SwapReads => {
                    buttons = buttons.child(action(
                        "Swap the Files",
                        Fix::Swap(sample.clone()),
                        send,
                        on,
                        Kind::Primary,
                    ));
                }
                ReadsAction::ChooseFiles | ReadsAction::ReplaceFastq => {
                    buttons = buttons.child(action(
                        "Change Files…",
                        Fix::ChooseFiles(sample.clone()),
                        send,
                        on,
                        Kind::Plain,
                    ));
                }
                ReadsAction::ChangeOrganism => {
                    buttons = buttons.child(action(
                        "Change Organism…",
                        Fix::Organism,
                        send,
                        on,
                        Kind::Plain,
                    ));
                }
                ReadsAction::GoOn => {
                    buttons = buttons.child(action(
                        "Go On",
                        Fix::Decide(sample.clone(), ReadsCheckDecision::GoOn),
                        send,
                        on,
                        Kind::Primary,
                    ));
                }
                ReadsAction::LeaveOut => {
                    buttons = buttons.child(action(
                        "Leave Out",
                        Fix::Decide(sample.clone(), ReadsCheckDecision::LeaveOut),
                        send,
                        on,
                        Kind::Plain,
                    ));
                }
                _ => {}
            }
        }
        body = body.child(buttons);
    }
    Some(body)
}

pub(super) fn stopped(state: &ReadsRunState) -> String {
    format!(
        "Stopped. {} of {} libraries are done.",
        state.completed_samples,
        state.samples.len()
    )
}

pub(super) fn failures(guide: &ReadsGuide, mac: bool, send: &Rc<dyn Fn(Fix)>) -> Option<View> {
    let state = guide.state.as_ref()?;
    let mut body = column();
    let mut found = false;
    for failure in &state.failures {
        found = true;
        body = body
            .child(mark_line(
                GuidedOutcome::Warning,
                failure.message.clone(),
                true,
            ))
            .child(muted(failure.advice.clone()));
        for choice in &failure.actions {
            let (label, fix) = match choice {
                ReadsAction::ChangeReferenceFolder => {
                    ("Choose Another Folder…", Fix::ReferenceFolder)
                }
                ReadsAction::OtherDevice => ("Use a Server…", Fix::Server),
                ReadsAction::FreeSpace => ("Free Up Space", Fix::Space),
                ReadsAction::RepairTools => ("R and Python", Fix::RepairTools),
                ReadsAction::ChangeOrganism => ("Change Organism…", Fix::Organism),
                ReadsAction::DownloadAndSend if !mac => (
                    super::reference_send::DOWNLOAD_AND_SEND,
                    Fix::Transfer(super::reference_send::TransferAction::Open),
                ),
                _ => continue,
            };
            body = body.child(action(label, fix, send, !guide.sending, Kind::Plain));
        }
        if state.partial
            && failure.actions.contains(&ReadsAction::LeaveOut)
            && let Some(sample) = &failure.sample
        {
            body = body.child(action(
                "Leave Out",
                Fix::LeaveFailed(sample.clone()),
                send,
                !guide.sending,
                Kind::Plain,
            ));
        }
    }
    if state.temporary_bytes > 0 {
        found = true;
        body = if let Some(cleanup) = &guide.cleanup {
            let send_escape = send.clone();
            look::on_escape(move || send_escape(Fix::CancelCleanup));
            body.child(
                row()
                    .child(muted(format!(
                        "Clean up {} of unfinished mapping files?",
                        decimal_size(cleanup.bytes)
                    )))
                    .child(action(
                        "Cancel",
                        Fix::CancelCleanup,
                        send,
                        true,
                        Kind::Plain,
                    ))
                    .child(action(
                        "Clean Up",
                        Fix::Clean,
                        send,
                        cleanup.review.is_some() && !guide.sending,
                        Kind::Danger,
                    )),
            )
        } else {
            body.child(action(
                "Clean Up…",
                Fix::PlanCleanup,
                send,
                !guide.sending,
                Kind::Plain,
            ))
        };
    }
    found.then_some(body)
}

pub(super) fn retry(guide: &ReadsGuide, resume: &Act) -> Option<View> {
    let state = guide.state.as_ref()?;
    let run = state.can_continue
        && state
            .failures
            .iter()
            .any(|f| f.sample.is_none() && f.actions.contains(&ReadsAction::TryAgain));
    run.then(|| {
        small_button(
            "Try Again",
            Kind::Primary,
            !guide.sending,
            super::view::act(resume),
        )
    })
}

pub(in crate::quick::guided) fn ready(state: &ReadsRunState) -> String {
    let cells: usize = state
        .samples
        .iter()
        .filter_map(|s| s.cells.as_ref())
        .map(|s| s.called)
        .sum();
    format!(
        "{} of {} libraries counted · {} cells",
        state.completed_samples,
        state.samples.len(),
        words::reads_cell(cells as u64)
    )
}
