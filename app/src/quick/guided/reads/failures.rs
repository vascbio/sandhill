//! The quick count's failures in the drawn words
//! (`docs/design/fastq-bulk-plan.md`, section 8; the drawings' section 6,
//! `f-mem` to `f-r`, `c-done11` and `f-clean`): the background program's
//! sentence for what happened, the drawn top line, the line on what to do
//! and the one way forward, the footer's line, Clean Up and Leave Out a
//! Sample… asked in their rows. Bulk only; single-cell's are in `cells`.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedOutcome, ReadsAction, ReadsCleanupPlan, ReadsFailure, ReadsFailureKind, ReadsRunState,
    ReadsSampleStage,
};

use super::cells::Fix;
use super::check::curly;
use super::view::{Act, act, mark_line, muted};
use super::words::Device;
use crate::look;
use crate::quick::guided::listed;
use crate::quick::guided::view::{GUIDE_CARD_WIDTH, column, row, t};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;

/// A failure's way forward, as a button beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Remedy {
    SmallerIndex,
    Server,
    FreeSpace,
    Repair,
    TryAgain,
    Review,
    /// Download on This Mac and Send, on a server only: single-cell's
    /// transfer (`reference_send`).
    Send,
    ReferenceFolder,
    Organism,
    /// Leave Out a Sample… while counting or after a partial count.
    LeaveOut,
}

impl Remedy {
    pub fn label(&self) -> &'static str {
        match self {
            Remedy::SmallerIndex => "Use the Smaller Index",
            Remedy::Server => "Use a Server…",
            Remedy::FreeSpace => "Free Up Space",
            Remedy::Repair => "Check and Repair",
            Remedy::TryAgain => "Try Again",
            Remedy::Review => "Review Count",
            Remedy::Send => super::reference_send::DOWNLOAD_AND_SEND,
            Remedy::ReferenceFolder => "Change…",
            Remedy::Organism => "Change the Organism…",
            Remedy::LeaveOut => "Leave Out a Sample…",
        }
    }

    fn id(&self) -> &'static str {
        match self {
            Remedy::SmallerIndex => "reads-smaller-index",
            Remedy::Server => "reads-failure-server",
            Remedy::FreeSpace => "reads-failure-space",
            Remedy::Repair => "reads-repair",
            Remedy::TryAgain => "reads-try-again",
            Remedy::Review => "reads-review-again",
            Remedy::Send => "reads-send",
            Remedy::ReferenceFolder => "reads-failure-folder",
            Remedy::Organism => "reads-failure-organism",
            Remedy::LeaveOut => "reads-leave-out",
        }
    }

    fn fix(&self) -> Fix {
        match self {
            Remedy::SmallerIndex => Fix::SmallerIndex,
            Remedy::Server => Fix::Server,
            Remedy::FreeSpace => Fix::Space,
            Remedy::Repair => Fix::RepairTools,
            Remedy::TryAgain => Fix::TryAgain,
            Remedy::Review => Fix::Review,
            Remedy::Send => Fix::Transfer(super::reference_send::TransferAction::Open),
            Remedy::ReferenceFolder => Fix::ReferenceFolder,
            Remedy::Organism => Fix::Organism,
            Remedy::LeaveOut => Fix::PickLeaveOut,
        }
    }
}

/// What the footer offers after a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resume {
    /// Show Log alone: the way forward is on the page.
    None,
    /// Continue Counting.
    Continue,
    /// Count the Reads: R stopped while adding up, so the step runs again.
    Run,
}

/// What the page says of a failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    /// The top line it replaces, for a failure of the whole count.
    pub top: Option<String>,
    /// The red line: the background program's sentence.
    pub message: Option<String>,
    /// What to do, quietly.
    pub advice: Option<String>,
    pub buttons: Vec<Remedy>,
    pub footer: String,
    pub resume: Resume,
}

/// "Counting stopped: 7 of 12 samples are done."
pub fn counting_stopped(state: &ReadsRunState) -> String {
    format!(
        "Counting stopped: {} of {} samples are done.",
        state.completed_samples,
        state.samples.len()
    )
}

/// A sentence's first sentence, for the footer.
pub fn first_sentence(text: &str) -> String {
    let text = curly(text);
    match text.find(". ") {
        Some(at) => text[..=at].to_string(),
        None => text,
    }
}

/// "This device couldn't reach …" as the device's own name says it.
fn on_device(message: &str, device: &Device) -> String {
    let who = if device.mac {
        "This Mac"
    } else {
        "This server"
    };
    curly(message).replacen("This device", who, 1)
}

/// "This server couldn’t reach GENCODE (ftp.ebi.ac.uk)." without the host,
/// for the footer.
fn without_host(sentence: &str) -> String {
    match (sentence.rfind(" ("), sentence.ends_with(").")) {
        (Some(at), true) => format!("{}.", &sentence[..at]),
        _ => sentence.to_string(),
    }
}

/// The failure that stopped the whole count (not one sample), if any.
pub fn of_run(state: &ReadsRunState) -> Option<&ReadsFailure> {
    // A full disk names the sample it stopped before, but stops the run.
    state
        .failures
        .iter()
        .find(|f| f.sample.is_none() || f.kind == ReadsFailureKind::Disk)
}

/// Samples that failed while the others went on, with their failures.
pub fn of_samples(state: &ReadsRunState) -> Vec<&ReadsFailure> {
    let mut seen: Vec<&str> = Vec::new();
    state
        .failures
        .iter()
        .filter(|f| {
            let Some(name) = f.sample.as_deref() else {
                return false;
            };
            // A full disk stops the run; a sample left out isn't counted
            // any more, so its failure is history (Set aside says why).
            if f.kind == ReadsFailureKind::Disk || state.left_out.iter().any(|l| l.sample == name) {
                return false;
            }
            let done = state
                .samples
                .iter()
                .any(|s| s.name == name && s.stage == ReadsSampleStage::Done);
            if done || seen.contains(&name) {
                return false;
            }
            seen.push(name);
            true
        })
        .collect()
}

pub fn leave_out_names(state: &ReadsRunState) -> Vec<&str> {
    if state.can_leave_out {
        return state
            .samples
            .iter()
            .map(|sample| sample.name.as_str())
            .collect();
    }
    if !state.partial {
        return Vec::new();
    }
    of_samples(state)
        .into_iter()
        .filter(|f| f.actions.contains(&ReadsAction::LeaveOut))
        .filter_map(|f| f.sample.as_deref())
        .collect()
}

/// A failure of the whole count in the drawn words around the background
/// program's sentence.
pub fn run_failure(f: &ReadsFailure, state: &ReadsRunState, device: &Device) -> Failed {
    use ReadsFailureKind as K;
    let wants = |a| f.actions.contains(&a);
    let setting_up = "Setting up stopped.".to_string();
    match f.kind {
        K::Memory => {
            let building = f.message.contains("while building the index");
            let buttons = if wants(ReadsAction::SmallerIndex) {
                vec![Remedy::SmallerIndex]
            } else {
                vec![Remedy::Server]
            };
            Failed {
                top: Some(if building {
                    "Building the index stopped.".into()
                } else {
                    counting_stopped(state)
                }),
                message: Some(curly(&f.message)),
                advice: None,
                buttons,
                footer: first_sentence(&f.message),
                resume: Resume::None,
            }
        }
        K::Disk => Failed {
            top: Some(counting_stopped(state)),
            message: Some(curly(&f.message)),
            advice: None,
            buttons: vec![Remedy::FreeSpace],
            footer: "The disk holding the analysis is full.".into(),
            resume: Resume::Continue,
        },
        K::MissingTool => Failed {
            top: Some(counting_stopped(state)),
            message: Some(curly(&f.message)),
            advice: None,
            buttons: vec![Remedy::Repair],
            footer: first_sentence(&f.message),
            resume: Resume::Continue,
        },
        K::Network => {
            let message = on_device(&f.message, device);
            let mut buttons = vec![Remedy::TryAgain];
            if wants(ReadsAction::DownloadAndSend) && !device.mac {
                buttons.push(Remedy::Send);
            }
            Failed {
                top: Some(setting_up),
                footer: without_host(&first_sentence(&message)),
                message: Some(message),
                advice: None,
                buttons,
                resume: Resume::None,
            }
        }
        K::Checksum => Failed {
            top: Some(setting_up),
            message: Some(curly(&f.message)),
            advice: None,
            buttons: vec![Remedy::TryAgain],
            footer: "The reference download was damaged and thrown away.".into(),
            resume: Resume::None,
        },
        K::ReferenceFolder => {
            let text = f.message.to_ascii_lowercase();
            let small = ["space", "room", "free"].iter().any(|w| text.contains(w));
            Failed {
                top: Some(setting_up),
                message: Some(
                    curly(&f.message)
                        .replace(" on this server:", &format!(" on {}:", device.inside())),
                ),
                advice: None,
                buttons: vec![Remedy::ReferenceFolder],
                footer: if small {
                    "The reference folder is too small.".into()
                } else {
                    first_sentence(&f.message)
                },
                resume: Resume::None,
            }
        }
        K::ReferenceInput => Failed {
            top: Some(setting_up),
            message: Some(curly(&f.message)),
            advice: Some(curly(&f.advice)),
            buttons: vec![Remedy::Organism],
            footer: first_sentence(&f.message),
            resume: Resume::None,
        },
        K::Restarted => Failed {
            top: Some(curly(&f.message)),
            message: None,
            advice: None,
            buttons: Vec::new(),
            footer: first_sentence(&f.message),
            resume: Resume::Continue,
        },
        K::RStopped => {
            let n = state.samples.len();
            Failed {
                top: None,
                message: Some(format!("{} {}", curly(&f.message), curly(&f.advice))),
                advice: (n > 0 && state.completed_samples == n).then(|| {
                    format!(
                        "All {n} samples are counted; running again only adds the transcripts up to genes."
                    )
                }),
                buttons: Vec::new(),
                footer: "R stopped, so this step didn’t finish.".into(),
                resume: Resume::Run,
            }
        }
        _ => Failed {
            top: Some(counting_stopped(state)),
            message: Some(curly(&f.message)),
            advice: (!f.advice.is_empty()).then(|| curly(&f.advice)),
            buttons: if wants(ReadsAction::Run) {
                vec![Remedy::Review]
            } else {
                Vec::new()
            },
            footer: first_sentence(&f.message),
            resume: if wants(ReadsAction::Continue) {
                Resume::Continue
            } else {
                Resume::None
            },
        },
    }
}

/// What to do about one failed sample, while the others count and after
/// ("Check it against the facility’s checksum and copy it again; then
/// Continue Counting counts KO_2 alone."). `alone`: the only sample that
/// failed; `ended`: counting has ended, so leaving it out is offered too.
pub fn sample_advice(f: &ReadsFailure, state: &ReadsRunState, ended: bool, alone: bool) -> String {
    let sample = f.sample.as_deref().unwrap_or("this sample");
    let others = state.completed_samples;
    let leave = format!(" Or leave {sample} out: the other {others} go on.");
    let tail = if ended { leave.as_str() } else { "" };
    match f.kind {
        ReadsFailureKind::DamagedFastq if alone => format!(
            "Check it against the facility’s checksum and copy it again; then Continue Counting counts {sample} alone.{tail}"
        ),
        ReadsFailureKind::Checksum if alone => format!(
            "Copy it again from the facility; then Continue Counting counts {sample} alone.{tail}"
        ),
        _ => curly(&f.advice),
    }
}

/// The short reason in the done sentence: "KO_2 failed: one of its files
/// ends in the middle of a read."
pub fn short_reason(state: &ReadsRunState) -> Option<&'static str> {
    match of_samples(state).as_slice() {
        [one] if one.kind == ReadsFailureKind::DamagedFastq => {
            Some("one of its files ends in the middle of a read")
        }
        _ => None,
    }
}

/// The rail's line for Count the reads with failed samples: "1 warning:
/// KO_2_R2.fastq.gz ends in the middle of a read …".
pub fn rail_warning(state: &ReadsRunState) -> Option<String> {
    match of_samples(state).as_slice() {
        [] => None,
        [one] => Some(format!(
            "1 warning: {}",
            curly(&one.message).trim_end_matches('.')
        )),
        many => Some(format!("{} warnings", many.len())),
    }
}

/// Leave Out a Sample…'s question, asked in its row.
pub fn leave_out_question(sample: &str, others: usize) -> (String, String) {
    (
        format!("Leave out {sample}?"),
        format!(
            "The other {others} {} counts are kept; {sample}’s files stay where they are.",
            if others == 1 {
                "sample’s"
            } else {
                "samples’"
            }
        ),
    )
}

/// "KO_1 left 4.1 GB of trimmed reads behind."
pub fn leftovers_line(plan: &ReadsCleanupPlan) -> Option<String> {
    let names: Vec<String> = plan.items.iter().map(|i| i.sample.clone()).collect();
    (!names.is_empty() && plan.bytes > 0).then(|| {
        format!(
            "{} left {} of trimmed reads behind.",
            listed(&names),
            decimal_size(plan.bytes)
        )
    })
}

/// Clean Up's question, asked in its row: "Clean up KO_1’s leftovers?
/// 4.1 GB of trimmed reads in results/reads/work/KO_1 are deleted; your
/// FASTQ files aren’t touched."
pub fn cleanup_question(plan: &ReadsCleanupPlan) -> (String, String) {
    let size = decimal_size(plan.bytes);
    match plan.items.as_slice() {
        [one] => (
            format!("Clean up {}’s leftovers?", one.sample),
            format!(
                "{size} of trimmed reads in {} are deleted; your FASTQ files aren’t touched.",
                one.path
            ),
        ),
        many => {
            let names: Vec<String> = many.iter().map(|i| i.sample.clone()).collect();
            (
                format!("Clean up the leftovers of {}?", listed(&names)),
                format!(
                    "{size} of trimmed reads in results/reads/work are deleted; your FASTQ files aren’t touched."
                ),
            )
        }
    }
}

// ---- Drawing ------------------------------------------------------------------

fn red(s: String) -> View {
    view().child(line(s, gp().err).max_w(|| px(look::reading_measure())))
}

fn remedy_button(r: &Remedy, send: &Rc<dyn Fn(Fix)>, on: bool) -> View {
    let send = send.clone();
    let fix = r.fix();
    small_button(r.label(), Kind::Plain, on, move || send(fix.clone())).test_id(r.id())
}

/// A failure of the whole count: its red line, what to do, its way forward.
pub(crate) fn run_block(failed: &Failed, send: &Rc<dyn Fn(Fix)>, on: bool) -> View {
    let mut body = column().test_id("reads-failure");
    if let Some(m) = &failed.message {
        body = body.child(red(m.clone()));
    }
    if let Some(a) = &failed.advice {
        body = body.child(muted(a.clone()));
    }
    if !failed.buttons.is_empty() {
        let mut r = row();
        for b in &failed.buttons {
            r = r.child(remedy_button(b, send, on));
        }
        body = body.child(r);
    }
    body
}

/// One failed sample while the others count, or after: the background
/// program's sentence, tinted, and what to do. The buttons (Continue
/// Counting, Leave Out a Sample…) come once, after every failed sample.
pub fn sample_block(f: &ReadsFailure, state: &ReadsRunState, ended: bool, alone: bool) -> View {
    column()
        .test_id("reads-sample-failure")
        .child(mark_line(GuidedOutcome::Fail, curly(&f.message), true))
        .child(muted(sample_advice(f, state, ended, alone)))
}

/// A question asked in its row: the bold question over its line, then
/// Cancel before the verb; Escape is Cancel.
pub fn ask_inline(
    question: String,
    detail: String,
    verb: &str,
    danger: bool,
    cancel: &Act,
    confirm: &Act,
    id: &str,
) -> View {
    let p = gp();
    let escape = cancel.clone();
    look::on_escape(move || escape());
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .px(px(look::GAP_8))
        .py(px(look::GAP_4))
        .min_h(move || px(look::row()))
        .max_w(px(GUIDE_CARD_WIDTH))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(p.ink(look::ROW_HOVER))
        .test_id(id)
        .child(
            // The question over its line, which wraps beside the buttons
            // (a line set beside the bold words ran under them).
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(t(question).font_weight(FontWeight::SEMIBOLD))
                .child(t(detail)),
        )
        .child(
            small_button("Cancel", Kind::Plain, true, act(cancel)).test_id(&format!("{id}-cancel")),
        )
        .child(
            small_button(
                verb,
                if danger { Kind::Danger } else { Kind::Primary },
                true,
                act(confirm),
            )
            .test_id(&format!("{id}-confirm")),
        )
}

/// What a stop or failure left behind, and Clean Up, asked in its row.
pub(crate) fn leftovers(
    plan: Option<&ReadsCleanupPlan>,
    asked: bool,
    send: &Rc<dyn Fn(Fix)>,
    on: bool,
) -> Option<View> {
    let plan = plan?;
    let said = leftovers_line(plan)?;
    if asked {
        let (q, detail) = cleanup_question(plan);
        let (cancel, clean) = (send.clone(), send.clone());
        let cancel: Act = Rc::new(move || cancel(Fix::CancelCleanup));
        let clean: Act = Rc::new(move || clean(Fix::Clean));
        return Some(ask_inline(
            q,
            detail,
            "Clean Up",
            true,
            &cancel,
            &clean,
            "reads-clean",
        ));
    }
    let send = send.clone();
    Some(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .max_w(px(GUIDE_CARD_WIDTH))
            .test_id("reads-leftovers")
            .child(view().flex_1().min_w(px(0.0)).child(line(said, gp().muted)))
            .child(
                small_button("Clean Up", Kind::Plain, on, move || send(Fix::AskCleanup))
                    .test_id("reads-clean-up"),
            ),
    )
}

/// The failed sample's footer while the others count: "Counting the reads
/// · 1h 12m so far · KO_2 failed" (which sample counts is said over the
/// page's bar; Juanjose, 2026-12-14, Q1335).
pub fn running_footer(state: &ReadsRunState, base: String) -> String {
    let names = failed_names(state);
    if names.is_empty() {
        return base;
    }
    format!("{base} · {} failed", listed(&names))
}

/// Every sample that failed: those with the background program's reason,
/// and those only marked failed so far (a file cut short during the long
/// count is explained once the count ends).
pub fn failed_names(state: &ReadsRunState) -> Vec<String> {
    let mut names: Vec<String> = of_samples(state)
        .iter()
        .filter_map(|f| f.sample.clone())
        .collect();
    for row in unexplained(state) {
        names.push(row.name.clone());
    }
    names
}

/// Rows marked failed with no failure of their own yet.
pub fn unexplained(state: &ReadsRunState) -> Vec<&sandhill_proto::ReadsSampleProgress> {
    let known = of_samples(state);
    state
        .samples
        .iter()
        .filter(|row| row.stage == ReadsSampleStage::Failed)
        .filter(|row| !state.left_out.iter().any(|left| left.sample == row.name))
        .filter(|row| !known.iter().any(|f| f.sample.as_deref() == Some(&row.name)))
        .collect()
}
