//! The quick count's quick check (`docs/design/fastq-bulk-plan.md`,
//! section 5; drawn in `docs/design/ui/fastq-bulk/screens-page.html`,
//! `c-quick`, `c-paused`, `f-pair`, `f-org` and `r-checked`): the first
//! million reads of every sample, read before the long run. Count the
//! reads shows it while it checks and when it stops to ask; Your reads
//! keeps what it found. Bulk only: single-cell's check is in `cells`.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedOutcome, ReadsCheckDecision, ReadsCheckStage, ReadsFailure, ReadsFailureKind,
    ReadsOrganism, ReadsRunState, ReadsSample,
};

use super::cells::Fix;
use super::view::{mark_line, muted, ok_line, top};
use super::words;
use crate::look;
use crate::quick::guided::listed;
use crate::quick::guided::view::{column, row};
use crate::quick::view::small_button;
use crate::welcome::widgets::Kind;

/// The line under the top line while the check reads.
pub const CHECKING_SUB: &str = "About a minute a sample. Before the long run, it catches pairs that don’t match, files cut short and the wrong organism.";
/// The top line once the check stopped to ask.
pub const PAUSED: &str = "Stopped after the quick check, before the long run.";
/// While counting, once every sample looked right.
pub const LOOKS_RIGHT: &str =
    "Quick check: every sample looks right. The details are in Your reads.";
/// While counting, once the person decided about a sample, or one failed.
pub const DONE_LINE: &str = "Quick check: done. The details are in Your reads.";
/// Your reads' Quick check card before counting starts.
pub const BEFORE_CARD: &str = "Runs first when you count, once the reference is ready: the first million reads of each sample, about a minute each.";
/// Your reads' Checksums card with no list beside the reads.
pub const NO_CHECKSUMS: &str = "No checksum list from the facility beside the reads.";

/// Under this share counted the check flags a sample (the background
/// program's line, `crates/daemon/src/quick/reads/check.rs`).
const LOW: f64 = 30.0;

/// The daemon's words with Sandhill's apostrophes.
pub fn curly(text: &str) -> String {
    text.replace('\'', "’")
}

/// The check reads the first reads now.
pub fn checking(state: &ReadsRunState) -> bool {
    state.quick_check.stage == ReadsCheckStage::Checking && words::running(state.stage)
}

/// The check stopped to ask about one or more samples.
pub fn paused(state: &ReadsRunState) -> bool {
    state.quick_check.stage == ReadsCheckStage::Paused
        && !state.quick_check.problems.is_empty()
        && !words::running(state.stage)
}

/// The check has run (it asked, or the count went on after it).
pub fn ran(state: &ReadsRunState) -> bool {
    matches!(
        state.quick_check.stage,
        ReadsCheckStage::Paused | ReadsCheckStage::Checked
    )
}

/// "Checking the first million reads: sample 4 of 12".
pub fn checking_line(state: &ReadsRunState) -> String {
    let n = state.samples.len();
    match state
        .quick_check
        .sample
        .as_deref()
        .and_then(|name| state.samples.iter().position(|s| s.name == name))
    {
        Some(ix) => format!("Checking the first million reads: sample {} of {n}", ix + 1),
        None => "Checking the first million reads".into(),
    }
}

/// A row's state while the check reads: checked, or being checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowCheck {
    Checked,
    Checking,
}

pub fn row_check(state: &ReadsRunState, sample: &str) -> Option<RowCheck> {
    if !checking(state) {
        return None;
    }
    if state.quick_check.sample.as_deref() == Some(sample) {
        Some(RowCheck::Checking)
    } else if state.quick_check.samples.iter().any(|s| s.sample == sample) {
        Some(RowCheck::Checked)
    } else {
        None
    }
}

/// The samples the check asks about, in the order it asked.
pub fn flagged(state: &ReadsRunState) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for problem in &state.quick_check.problems {
        if let Some(name) = &problem.sample
            && !names.contains(name)
        {
            names.push(name.clone());
        }
    }
    names
}

/// The samples that failed during the check or the count (a file cut
/// short, a checksum that doesn't match), in their order.
pub fn failed(state: &ReadsRunState) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for f in &state.failures {
        if let Some(name) = &f.sample
            && !names.contains(name)
        {
            names.push(name.clone());
        }
    }
    names
}

/// When every sample the check read barely matches the reference: the
/// share of all its reads that did ("Only 3% of the reads match the human
/// reference."), so the page asks about the organism once, not per sample.
pub fn every_sample_low(state: &ReadsRunState) -> Option<f64> {
    let check = &state.quick_check;
    if !paused(state)
        || state.completed_samples > 0
        || check.samples.is_empty()
        || !check
            .problems
            .iter()
            .all(|p| p.kind == ReadsFailureKind::LowMapping)
        || check.samples.iter().any(|s| s.percent_counted >= LOW)
        || flagged(state).len() != check.samples.len()
    {
        return None;
    }
    let examined: u64 = check.samples.iter().map(|s| s.examined).sum();
    Some(if examined == 0 {
        0.0
    } else {
        check
            .samples
            .iter()
            .map(|s| s.percent_counted * s.examined as f64)
            .sum::<f64>()
            / examined as f64
    })
}

/// The organism's name as the reference line says it: "human", "mouse",
/// or the reference's own name as `words::organism_of` gives it.
pub fn organism(state_organism: ReadsOrganism, reference_name: Option<&str>) -> String {
    match (state_organism, reference_name) {
        (ReadsOrganism::Human | ReadsOrganism::Mouse, _) => state_organism.name().into(),
        (_, Some(name)) => name.into(),
        (_, None) => "chosen".into(),
    }
}

/// "Only 3% of the reads match the human reference."
pub fn every_low_line(percent: f64, organism: &str) -> String {
    format!("Only {percent:.0}% of the reads match the {organism} reference.")
}

/// The line under a low share on a human or mouse study: "If every
/// sample is mouse, choose Mouse in Your reads; Sandhill then gets the
/// mouse reference."
pub fn other_organism_line(organism: ReadsOrganism) -> Option<String> {
    let other = match organism {
        ReadsOrganism::Human => ReadsOrganism::Mouse,
        ReadsOrganism::Mouse => ReadsOrganism::Human,
        ReadsOrganism::Other => return None,
    };
    let word = other.name();
    Some(format!(
        "If every sample is {word}, choose {} in Your reads; Sandhill then gets the {word} reference.",
        capital(word)
    ))
}

fn capital(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

/// The footer while the check waits for the person: "Stopped after the
/// quick check: KO_2 needs you."
pub fn paused_footer(state: &ReadsRunState, organism: &str) -> String {
    if every_sample_low(state).is_some() {
        return format!("Stopped after the quick check: the reads may not be {organism}.");
    }
    let names = flagged(state);
    match names.as_slice() {
        [one] => format!("Stopped after the quick check: {one} needs you."),
        many => format!("Stopped after the quick check: {} need you.", listed(many)),
    }
}

/// The rail's line for Your reads while the check waits: "1 warning: Only
/// 3% of sample KO_2’s reads match the human reference. Is this mouse?"
pub fn rail_warning(state: &ReadsRunState) -> Option<String> {
    if !paused(state) {
        return None;
    }
    let problems = &state.quick_check.problems;
    match problems.as_slice() {
        [] => None,
        [one] => Some(format!(
            "1 warning: {}",
            curly(&one.message).trim_end_matches('.')
        )),
        many => Some(format!("{} warnings", many.len())),
    }
}

/// While counting after the check: every sample looked right, or the
/// details are in Your reads.
pub fn quick_line(state: &ReadsRunState) -> Option<(bool, &'static str)> {
    if state.quick_check.stage != ReadsCheckStage::Checked {
        return None;
    }
    let types: Vec<&str> = state
        .quick_check
        .samples
        .iter()
        .filter_map(|s| s.library_type.as_deref())
        .collect();
    let clean = state.left_out.is_empty()
        && failed(state).is_empty()
        && state
            .quick_check
            .samples
            .iter()
            .all(|s| s.percent_counted >= LOW)
        && types.windows(2).all(|w| w[0] == w[1]);
    Some(if clean {
        (true, LOOKS_RIGHT)
    } else {
        (false, DONE_LINE)
    })
}

/// Your reads' library line from the check: "Library type: paired-end,
/// stranded (reverse), the same in every sample."
pub fn library_check(state: &ReadsRunState) -> Option<(bool, String)> {
    if !ran(state) {
        return None;
    }
    let mut types: Vec<String> = Vec::new();
    for s in state
        .quick_check
        .samples
        .iter()
        .filter(|s| s.percent_counted >= LOW)
    {
        if let Some(code) = &s.library_type {
            let words = words::library_words(code);
            if !types.contains(&words) {
                types.push(words);
            }
        }
    }
    match types.as_slice() {
        [] => None,
        [one] => Some((
            true,
            format!("Library type: {one}, the same in every sample."),
        )),
        many => Some((
            false,
            format!("Library types differ between samples: {}.", many.join("; ")),
        )),
    }
}

/// The facility's checksum lists by name: "MD5.txt", "MD5.txt and
/// md5sum.txt".
fn list_names(state: &ReadsRunState) -> Option<String> {
    let names: Vec<String> = state
        .quick_check
        .checksums
        .iter()
        .map(|l| words::file_name(&l.file).to_string())
        .collect();
    (!names.is_empty()).then(|| listed(&names))
}

/// The files the selection counts.
pub fn files(samples: &[ReadsSample]) -> usize {
    samples
        .iter()
        .filter(|s| s.included)
        .flat_map(|s| &s.lanes)
        .map(|lane| lane.files().count())
        .sum()
}

fn matched(state: &ReadsRunState, files: usize) -> usize {
    state
        .quick_check
        .checksums
        .iter()
        .map(|l| l.matched_files)
        .sum::<usize>()
        .min(files)
}

/// Your reads' line once the check compared the files: "All 24 files
/// match the facility’s checksums (MD5.txt)."
pub fn checksum_line(state: &ReadsRunState, files: usize) -> Option<String> {
    if !ran(state) {
        return None;
    }
    let names = list_names(state)?;
    let k = matched(state, files);
    Some(if k == files {
        format!("All {files} files match the facility’s checksums ({names}).")
    } else {
        format!("{k} of {files} files match the facility’s checksums ({names}).")
    })
}

/// The Checksums card's line, or None while the check hasn't reported
/// (the lists come back with its result).
pub fn checksum_card(state: &ReadsRunState, started: bool, files: usize) -> Option<String> {
    if !started {
        let lists = &state.quick_check.checksums;
        return Some(if lists.is_empty() {
            NO_CHECKSUMS.into()
        } else {
            lists
                .iter()
                .map(|list| {
                    let name = words::file_name(&list.file);
                    match list.named_files {
                        None => format!("{name} is beside the reads: the quick check compares the files it lists."),
                        Some(0) => format!("{name} lists no files with checksums."),
                        Some(1) if list.selected_files == 1 => format!("{name} is beside the reads: the quick check compares the one file it lists."),
                        Some(total) if total == list.selected_files => format!("{name} is beside the reads: the quick check compares all {total} files with it."),
                        Some(total) => format!("{name} lists {total} {}. The quick check compares {} of them.", if total == 1 { "file" } else { "files" }, list.selected_files),
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        });
    }
    if !ran(state) {
        return None;
    }
    Some(match list_names(state) {
        Some(names) => {
            let k = matched(state, files);
            if k == files {
                format!("All {files} files match {names}.")
            } else {
                format!("{k} of {files} files match {names}.")
            }
        }
        None => NO_CHECKSUMS.into(),
    })
}

/// The Quick check card's line: before, while it reads, and its result
/// ("Done: 11 of 12 samples look right. KO_2 needs you.").
pub fn quick_card(state: Option<&ReadsRunState>) -> String {
    let Some(state) = state else {
        return BEFORE_CARD.into();
    };
    if checking(state) {
        return format!("{}.", checking_line(state));
    }
    if !ran(state) {
        return BEFORE_CARD.into();
    }
    let n = state.samples.len();
    let mut needs = flagged(state);
    let failed = failed(state);
    if paused(state) {
        for name in failed {
            if !needs.contains(&name) {
                needs.push(name);
            }
        }
        let ok = n.saturating_sub(needs.len());
        return format!(
            "Done: {ok} of {n} samples look right. {} {} you.",
            listed(&needs),
            if needs.len() == 1 { "needs" } else { "need" }
        );
    }
    needs = failed;
    let ok = n.saturating_sub(needs.len());
    if needs.is_empty() {
        format!("Done: {ok} of {n} samples look right.")
    } else {
        format!(
            "Done: {ok} of {n} samples look right. {} failed.",
            listed(&needs)
        )
    }
}

// ---- The pages ------------------------------------------------------------------

fn fix_button(label: &str, fix: Fix, send: &Rc<dyn Fn(Fix)>, on: bool, kind: Kind) -> View {
    let send = send.clone();
    small_button(label, kind, on, move || send(fix.clone()))
}

/// Where a problem's buttons are drawn: Count the reads sends the person
/// to Your reads for files; Your reads changes them in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Count,
    Reads,
}

/// A flagged sample's line and its ways forward.
pub(crate) fn problem(
    problem: &ReadsFailure,
    place: Place,
    send: &Rc<dyn Fn(Fix)>,
    on: bool,
) -> View {
    let Some(sample) = problem.sample.clone() else {
        return mark_line(GuidedOutcome::Warning, curly(&problem.message), true);
    };
    let pair = problem.kind == ReadsFailureKind::PairMismatch;
    let message = curly(&problem.message);
    let line = if pair && place == Place::Count {
        view().child(
            crate::quick::view::line(message, crate::quick::view::gp().err)
                .max_w(px(crate::quick::guided::view::GUIDE_PROSE + 80.0)),
        )
    } else if pair {
        mark_line(GuidedOutcome::Fail, message, true)
    } else {
        mark_line(GuidedOutcome::Warning, message, true)
    };
    let id = |what: &str| format!("reads-check-{what}-{sample}");
    // Under the line's words, past its mark, as drawn.
    let mut buttons = row().gap(px(look::GAP_8)).pl(px(18.0));
    let wants = |a| problem.actions.contains(&a);
    use sandhill_proto::ReadsAction as A;
    if pair {
        if place == Place::Count {
            buttons = buttons.child(
                fix_button(
                    "Choose the Files in Your Reads",
                    Fix::OpenReads,
                    send,
                    true,
                    Kind::Plain,
                )
                .test_id(&id("files")),
            );
        } else {
            buttons = buttons.child(
                fix_button(
                    "Change Files…",
                    Fix::ChooseFiles(sample.clone()),
                    send,
                    on,
                    Kind::Plain,
                )
                .test_id(&id("files")),
            );
            if wants(A::LeaveOut) {
                buttons = buttons.child(
                    fix_button(
                        &format!("Don’t Count {sample}"),
                        Fix::Decide(sample.clone(), ReadsCheckDecision::LeaveOut),
                        send,
                        on,
                        Kind::Plain,
                    )
                    .test_id(&id("leave")),
                );
            }
        }
    } else {
        if wants(A::LeaveOut) {
            buttons = buttons.child(
                fix_button(
                    &format!("Don’t Count {sample}"),
                    Fix::Decide(sample.clone(), ReadsCheckDecision::LeaveOut),
                    send,
                    on,
                    Kind::Plain,
                )
                .test_id(&id("leave")),
            );
        }
        if wants(A::GoOn) {
            buttons = buttons.child(
                fix_button(
                    "Go On",
                    Fix::Decide(sample.clone(), ReadsCheckDecision::GoOn),
                    send,
                    on,
                    Kind::Plain,
                )
                .test_id(&id("go-on")),
            );
        }
        if !wants(A::LeaveOut) && !wants(A::GoOn) && wants(A::ChooseFiles) {
            buttons = buttons.child(
                fix_button(
                    "Change Files…",
                    Fix::ChooseFiles(sample.clone()),
                    send,
                    on,
                    Kind::Plain,
                )
                .test_id(&id("files")),
            );
        }
    }
    view().gap(px(look::GAP_4)).child(line).child(buttons)
}

/// Count the reads while the check reads: the top line and its line under.
pub fn checking_top(state: &ReadsRunState) -> View {
    top(checking_line(state), Some(CHECKING_SUB.into()))
}

/// Count the reads once the check stopped to ask: the top line, each
/// flagged sample with its ways forward (or the organism, once, when no
/// sample matched), and the line about the other organism.
pub(crate) fn paused_body(
    state: &ReadsRunState,
    organism: ReadsOrganism,
    organism_name: &str,
    reference: Option<View>,
    send: &Rc<dyn Fn(Fix)>,
    on: bool,
) -> View {
    let mut body = column()
        .test_id("reads-paused")
        .child(top(PAUSED.into(), None))
        .children(reference);
    if let Some(percent) = every_sample_low(state) {
        let names = flagged(state);
        body = body
            .child(
                view().child(
                    crate::quick::view::line(
                        every_low_line(percent, organism_name),
                        crate::quick::view::gp().warn,
                    )
                    .max_w(px(crate::quick::guided::view::GUIDE_PROSE + 80.0)),
                ),
            )
            .child(
                row()
                    .child(
                        fix_button(
                            "Change the Organism…",
                            Fix::Organism,
                            send,
                            true,
                            Kind::Plain,
                        )
                        .test_id("reads-check-organism"),
                    )
                    .child(
                        fix_button("Go On", Fix::GoOnAll(names), send, on, Kind::Plain)
                            .test_id("reads-check-go-on-all"),
                    ),
            );
        return body;
    }
    let mut low = false;
    for p in &state.quick_check.problems {
        low |= p.kind == ReadsFailureKind::LowMapping;
        body = body.child(problem(p, Place::Count, send, on));
    }
    if low && let Some(line) = other_organism_line(organism) {
        body = body.child(muted(line));
    }
    body
}

/// Your reads' lines once the check has run: the checksums, the library
/// type, and each flagged sample with its ways forward.
pub(crate) fn reads_lines(
    state: &ReadsRunState,
    files: usize,
    send: &Rc<dyn Fn(Fix)>,
    on: bool,
) -> View {
    let mut list = view().gap(px(look::GAP_4));
    if let Some(line) = checksum_line(state, files) {
        list = list.child(ok_line(line));
    }
    // A sample flagged for its library type says so itself.
    let flagged_type = paused(state)
        && state
            .quick_check
            .problems
            .iter()
            .any(|p| p.kind == ReadsFailureKind::LibraryType);
    if let Some((same, line)) = library_check(state).filter(|(same, _)| *same || !flagged_type) {
        list = list.child(if same {
            ok_line(line)
        } else {
            mark_line(GuidedOutcome::Warning, line, false)
        });
    }
    if paused(state) {
        for p in &state.quick_check.problems {
            list = list.child(problem(p, Place::Reads, send, on));
        }
    }
    list
}
