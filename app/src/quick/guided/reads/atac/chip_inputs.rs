//! ChIP-seq's Your reads (`docs/design/chip-cut-plan.md`, section 7; drawn
//! as `reads-ctcf`, `reads-k27`, `reads-nothing` and `reads-short` in
//! `docs/design/ui/chip-cut/phase1-drawings.html`, approved on 2026-12-08):
//! the groups, each sample's antibody and control, the controls under the
//! samples, what the antibody is against and the antibody the analysis is
//! about, all confirmed before the peaks are found.

use std::collections::BTreeMap;
use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use sandhill_proto::{
    AtacAssignment, ChipControlKind, ChipSpikeIn, ChipTarget, CutCaller, GuidedOutcome,
    ReadsOrganism,
};

use super::Draft;
use super::inputs::Page;
use crate::look;
use crate::quick::guided::copying::{typed, yes_no};
use crate::quick::guided::reads::{
    pipeline::words::listed,
    view::{
        Act, ReadsActions, act, card, cell, cell_text, footer_bar, mark_line, muted, ok_line,
        table_box, table_row, tick, title,
    },
    words,
};
use crate::quick::guided::view::{bold, column, prose, row, t};
use crate::quick::single_cell::python::download::decimal_size;
use crate::quick::view::{field, gp, line, pill, small_button};
use crate::welcome::widgets::{self, Kind};

const EXPLANATION: &str = "Check that Sandhill found each sample’s files, its group, its antibody and its control. They are set here, before the peaks are found: nf-core/chipseq finds each sample’s peaks against its control, and merges the peaks of one antibody.";
pub(crate) const CONFIRM_FIRST: &str = "Confirm the groups and controls to continue.";
const GIVE_CONTROLS: &str = "Give each sample its antibody and control to continue.";
const GUESSED: &str = "The groups, the antibody and each sample’s control are guesses from the names. Check them, then Confirm.";
const NOTHING: &str = "The file names say nothing about groups, antibodies or controls. Type them in each row, or choose a sample sheet that names them.";
const NEEDS_CONTROL: &str = "Every sample needs a control: nf-core/chipseq finds no peaks without one. Pick Input DNA in a file’s Antibody menu to make it a control.";
const CONTROL_NOTE: &str =
    "Every sample needs a control: nf-core/chipseq finds no peaks without one.";
const INPUT_WORD: &str =
    "Input DNA: what the antibody’s signal is measured against. Not compared between groups.";
const IGG_WORD: &str =
    "IgG: an antibody that binds nothing in particular. Not compared between groups.";
/// CUT&RUN and CUT&Tag (`docs/design/ui/chip-cut/phase3-drawings.html`,
/// `reads-cuttag`, `reads-noigg` and `reads-single`, approved 2026-12-09).
const CUT_EXPLANATION: &str = "Check that Sandhill found each sample’s files, its group, its antibody and its control. They are set here, before the peaks are found: nf-core/cutandrun finds each sample’s peaks against its control, and merges the peaks of one antibody.";
const IGG_NOTE: &str = "SEACR keeps a sample’s peak only where its signal stands above its IgG’s.";
/// Input DNA for controls (Q1229, Q1233, as drawn in
/// `docs/design/ui/chip-cut/input-controls-page.html`).
const INPUT_NOTE: &str = "MACS2 finds each sample’s peaks against its Input DNA, as for ChIP-seq: SEACR’s control is an IgG.";
/// IgG and Input DNA in one study (Q1234): the footer's line.
const ONE_KIND: &str = "Make the controls one kind";
pub(crate) const NO_IGG: &str =
    "No control: peaks are the strongest 5% of regions, nf-core’s rule without one.";
const NO_IGG_CARD: &str = "With IgG, SEACR keeps a peak only where the sample’s signal stands above the IgG’s. Without, it keeps each sample’s strongest 5% of regions.";
pub(crate) const SINGLE_END: &str = "nf-core/cutandrun takes paired-end reads only: “This pipeline does not support single-end reads.” Every file here is a read 1 with no read 2.";
const SINGLE_END_ADVICE: &str =
    "If the read 2 files are elsewhere, put them beside these and choose the folder again.";
const SPIKE_LINE: &str = "Pick E. coli DNA if you added it to every tube, or if your own enzyme carries enough of it. It lets a change across the whole genome show.";
pub(crate) const PAIRED_ONLY: &str = "CUT&RUN needs paired-end reads.";
pub(crate) const PAIRED_ONLY_TAG: &str = "CUT&Tag needs paired-end reads.";

/// The ChIP-seq actions of the page.
pub(crate) struct ChipActions {
    pub edited: Act,
    pub confirm: Act,
    pub about: Rc<dyn Fn(String)>,
    pub target: Rc<dyn Fn(ChipTarget)>,
    /// CUT&RUN and CUT&Tag: the spike-in each tube carries (Q976).
    pub spike_in: Rc<dyn Fn(ChipSpikeIn)>,
    pub control_kind: Rc<dyn Fn(String, Option<ChipControlKind>)>,
    pub control: Rc<dyn Fn(String, String)>,
    /// Read the flagged `_1` and `_2` files as two samples each (Q1109).
    pub two_samples: Act,
}

/// CUT&RUN and CUT&Tag: how the ticked controls find the peaks (Q1229,
/// Q1234): SEACR against IgG or with none, MACS2 against Input DNA, none
/// when both kinds are ticked.
fn cut_caller(draft: &Draft) -> Option<CutCaller> {
    let rows: Vec<AtacAssignment> = draft
        .groups
        .iter()
        .filter(|field| field.is_control())
        .filter(|field| {
            draft
                .selection
                .samples
                .iter()
                .any(|s| s.included && s.name == field.sample)
        })
        .map(|field| AtacAssignment {
            sample: field.sample.clone(),
            control_kind: field.control_kind.get_untracked(),
            ..AtacAssignment::default()
        })
        .collect();
    CutCaller::of(&rows)
}

fn included_controls(draft: &Draft) -> Vec<String> {
    draft
        .groups
        .iter()
        .filter(|field| field.is_control())
        .filter(|field| {
            draft
                .selection
                .samples
                .iter()
                .any(|s| s.included && s.name == field.sample)
        })
        .map(|field| field.sample.clone())
        .collect()
}

/// CUT&RUN or CUT&Tag: a control is optional and the reads are paired.
fn cut(draft: &Draft) -> bool {
    draft
        .chip
        .as_ref()
        .is_some_and(|chip| chip.choice.method.is_cut())
}

/// CUT&RUN or CUT&Tag with no ticked file paired: nf-core/cutandrun can't
/// run it (plan section 4).
pub(crate) fn single_end_refused(draft: &Draft) -> bool {
    let included: Vec<_> = draft
        .selection
        .samples
        .iter()
        .filter(|s| s.included)
        .collect();
    cut(draft)
        && !included.is_empty()
        && included
            .iter()
            .all(|s| s.lanes.iter().all(|lane| lane.read2.is_none()))
}

/// The ticked samples (not controls) that lack an antibody or a control;
/// CUT&RUN and CUT&Tag need a control only when one is named.
fn missing(draft: &Draft) -> bool {
    let optional = cut(draft);
    let controls = included_controls(draft);
    draft
        .selection
        .samples
        .iter()
        .filter(|s| s.included)
        .any(|sample| {
            draft
                .groups
                .iter()
                .find(|field| field.sample == sample.name)
                .is_none_or(|field| {
                    let control = field.control.get_untracked();
                    !field.is_control()
                        && (field.antibody.get_untracked().trim().is_empty()
                            || !(controls.contains(&control)
                                || (optional && control.trim().is_empty())))
                })
        })
}

fn groups(draft: &Draft) -> BTreeMap<String, Vec<u32>> {
    let mut groups = BTreeMap::<String, Vec<u32>>::new();
    if let Ok(rows) = draft.assignments() {
        for row in rows.into_iter().filter(|row| !row.is_control()) {
            groups.entry(row.group).or_default().push(row.replicate);
        }
    }
    for group in groups.values_mut() {
        group.sort_unstable();
    }
    groups
}

fn counts(draft: &Draft) -> (usize, usize) {
    let controls = included_controls(draft).len();
    let all = draft
        .selection
        .samples
        .iter()
        .filter(|s| s.included)
        .count();
    (all.saturating_sub(controls), controls)
}

/// "4 samples and 4 controls, single-end, 6.1 GB".
pub(crate) fn rail(draft: &Draft) -> Option<String> {
    if draft.pending {
        return None;
    }
    let (samples, controls) = counts(draft);
    let included: Vec<_> = draft
        .selection
        .samples
        .iter()
        .filter(|s| s.included)
        .collect();
    let paired = included
        .iter()
        .filter(|s| s.lanes.first().is_some_and(|lane| lane.read2.is_some()))
        .count();
    let layout = match paired {
        0 => "single-end",
        n if n == included.len() => "paired-end",
        _ => "mixed reads",
    };
    let size = included.iter().map(|s| words::sample_bytes(s)).sum();
    Some(format!(
        "{samples} {} and {controls} {}, {layout}, {}",
        if samples == 1 { "sample" } else { "samples" },
        if controls == 1 { "control" } else { "controls" },
        decimal_size(size)
    ))
}

/// "Every sample and control has its reads: single-end, 36 or 51 bases long."
fn reads_line(draft: &Draft) -> String {
    let included: Vec<_> = draft
        .selection
        .samples
        .iter()
        .filter(|s| s.included)
        .collect();
    let paired = included
        .iter()
        .filter(|s| s.lanes.first().is_some_and(|lane| lane.read2.is_some()))
        .collect::<Vec<_>>();
    let mut lengths: Vec<u32> = draft
        .chip
        .iter()
        .flat_map(|chip| &chip.read_lengths)
        .filter(|(name, _)| included.iter().any(|s| s.name == *name))
        .map(|(_, n)| *n)
        .collect();
    lengths.sort_unstable();
    lengths.dedup();
    let bases = match lengths.as_slice() {
        [] => String::new(),
        [one] => format!(", {one} bases long"),
        many => format!(
            ", {} bases long",
            listed(&many.iter().map(u32::to_string).collect::<Vec<_>>()).replace(" and ", " or ")
        ),
    };
    let layout = if paired.is_empty() {
        "single-end".to_owned()
    } else if paired.len() == included.len() {
        "paired-end".to_owned()
    } else {
        let names: Vec<String> = paired.iter().map(|s| s.name.clone()).collect();
        return format!(
            "Every sample and control has its reads: single-end{bases}; {} {} paired-end.",
            listed(&names),
            if names.len() == 1 { "is" } else { "are" }
        );
    };
    format!("Every sample and control has its reads: {layout}{bases}.")
}

/// The samples left out, said once: another antibody's, and unused controls.
fn left_out(draft: &Draft) -> Vec<String> {
    let Some(chip) = &draft.chip else {
        return Vec::new();
    };
    let unticked: Vec<&str> = draft
        .selection
        .samples
        .iter()
        .filter(|s| !s.included)
        .map(|s| s.name.as_str())
        .collect();
    let mut others = BTreeMap::<String, usize>::new();
    let mut controls = Vec::new();
    for name in &unticked {
        let Some(field) = draft.groups.iter().find(|f| f.sample == *name) else {
            continue;
        };
        if field.is_control() {
            if chip.reason(name).is_some() {
                controls.push((*name).to_owned());
            }
        } else {
            let antibody = field.antibody.get_untracked();
            if !antibody.is_empty() && !antibody.eq_ignore_ascii_case(&chip.choice.antibody) {
                *others.entry(antibody).or_default() += 1;
            }
        }
    }
    let mut lines = Vec::new();
    let mut sentence = String::new();
    for (antibody, n) in &others {
        sentence.push_str(&format!(
            "The {n} {antibody} {} left out of this analysis. ",
            if *n == 1 { "sample is" } else { "samples are" }
        ));
    }
    if !controls.is_empty() {
        let what = &chip.choice.antibody;
        sentence.push_str(&format!(
            "{} {} no {what} sample’s control, so {} left out{}.",
            listed(&controls),
            if controls.len() == 1 { "is" } else { "are" },
            if controls.len() == 1 {
                "it is"
            } else {
                "they are"
            },
            if others.is_empty() { "" } else { " too" }
        ));
    }
    let sentence = sentence.trim().to_owned();
    if !sentence.is_empty() {
        lines.push(sentence);
    }
    // ENCODE's ChIP-seq number: CUT&RUN and CUT&Tag need far fewer reads
    // (phase 3's drawing `reads-cuttag` has no such line).
    if chip.choice.target == ChipTarget::BroadMark && !chip.choice.method.is_cut() {
        lines.push("For a wide mark ENCODE asks for 45 million usable reads per sample. Read quality says how many each one has.".into());
    }
    lines
}

/// Reads too short for BWA, ticked or not: the line stays (Q1007). ChIP-seq
/// only: CUT&RUN's and CUT&Tag's Bowtie2 places 25-base reads (phase 3).
fn short_lines(draft: &Draft) -> Vec<String> {
    let Some(chip) = &draft.chip else {
        return Vec::new();
    };
    if cut(draft) {
        return Vec::new();
    }
    chip.read_lengths
        .iter()
        .filter(|(_, n)| *n < 30)
        .map(|(name, n)| {
            let ticked = draft
                .selection
                .samples
                .iter()
                .any(|s| s.included && s.name == *name);
            let lead = format!(
                "{name}’s reads are {n} bases long. BWA can’t place reads shorter than about 30 bases, so none of them would be left"
            );
            if ticked {
                format!("{lead}.")
            } else {
                format!("{lead}: it is unticked. Tick it to keep it anyway.")
            }
        })
        .collect()
}

/// The Controls card: which control serves which samples.
fn controls_card_lines(draft: &Draft) -> Vec<String> {
    let rows = draft.assignments().unwrap_or_default();
    let samples: Vec<_> = rows.iter().filter(|r| !r.is_control()).collect();
    let controls: Vec<String> = included_controls(draft);
    if controls.is_empty() {
        return vec![if cut(draft) {
            "No IgG among these files.".into()
        } else {
            "No controls yet.".into()
        }];
    }
    if controls.len() == 1
        && samples
            .iter()
            .all(|r| r.control.as_deref() == Some(&controls[0]))
    {
        let n = samples.len();
        return vec![format!(
            "{} is the control of {}.",
            controls[0],
            if n == 1 {
                "the sample".to_owned()
            } else {
                format!("all {n} samples")
            }
        )];
    }
    let mut by_group = BTreeMap::<&str, Vec<&str>>::new();
    for row in &samples {
        if let Some(control) = &row.control {
            let list = by_group.entry(row.group.as_str()).or_default();
            if !list.contains(&control.as_str()) {
                list.push(control.as_str());
            }
        }
    }
    by_group
        .into_iter()
        .map(|(group, list)| {
            let n = samples.iter().filter(|r| r.group == group).count();
            if list.len() == 1 {
                format!(
                    "{} is the control of the {n} {group} {}.",
                    list[0],
                    if n == 1 { "sample" } else { "samples" }
                )
            } else {
                let names: Vec<String> = list.iter().map(|s| (*s).to_owned()).collect();
                format!(
                    "{} are the controls of {group}’s samples, replicate by replicate.",
                    listed(&names)
                )
            }
        })
        .collect()
}

pub(crate) fn body(page: &Page, a: &ReadsActions, c: &ChipActions) -> View {
    let palette = gp();
    let draft = page.draft;
    let Some(chip) = &draft.chip else {
        return column();
    };
    let selection = &draft.selection;
    let editable = !page.fixed && !page.guide.saving;
    let sheet = selection.sample_sheet.as_deref().map(words::file_name);
    let (samples, controls) = counts(draft);
    let assigned = if draft.pending {
        let message = if chip.nothing_guessed && !draft.edited {
            NOTHING
        } else if draft.edited || sheet.is_some() {
            "Check the groups, the antibody and each sample’s control, then Confirm."
        } else {
            GUESSED
        };
        mark_line(GuidedOutcome::Warning, message, true)
    } else if let Some(sheet) = sheet.filter(|_| draft.from_sheet) {
        ok_line(format!(
            "{sheet} names each file’s sample, group, antibody and control: used as written."
        ))
    } else if page.planned.is_some() && from_plan_sheet(page) {
        // Phase 5's `reads-from-plan`: the plan's own list, nothing guessed.
        let control = included_controls(draft)
            .first()
            .and_then(|name| draft.groups.iter().find(|f| f.sample == *name))
            .and_then(|f| f.control_kind.get_untracked())
            .map_or("control", |kind| kind.label());
        let antibody = if chip.choice.antibody.trim().is_empty() {
            "the antibody".to_owned()
        } else {
            chip.choice.antibody.trim().to_owned()
        };
        ok_line(format!(
            "Groups, replicates, {antibody} and each sample’s {control} from Experiment design’s list: the names match, so nothing is guessed."
        ))
    } else {
        ok_line("Groups, the antibody and each sample’s control confirmed.")
    };
    let mut checks = column()
        .gap(px(look::GAP_6))
        .child(mark_line(
            if samples == 0 {
                GuidedOutcome::Warning
            } else {
                GuidedOutcome::Pass
            },
            reads_line(draft),
            samples == 0,
        ))
        .child(assigned);
    for text in short_lines(draft) {
        checks = checks.child(mark_line(GuidedOutcome::Warning, text, true));
    }
    // Where the reads and the plan differ: the reads win (phase 5).
    for said in page.compared {
        checks = checks.child(muted(said.clone()).test_id("chip-from-plan"));
    }
    let split: Vec<&(String, String)> = chip
        .ends_differ
        .iter()
        .filter(|(name, _)| selection.samples.iter().any(|s| s.name == *name))
        .collect();
    if !split.is_empty() {
        let mut lines = column().gap(px(look::GAP_6));
        for (_, text) in &split {
            lines = lines.child(mark_line(GuidedOutcome::Warning, text.clone(), true));
        }
        checks = checks.child(
            lines.child(
                row()
                    .child(
                        small_button(
                            if split.len() == 1 {
                                "Read as Two Samples"
                            } else {
                                "Read Each as Two Samples"
                            },
                            Kind::Plain,
                            editable,
                            act(&c.two_samples),
                        )
                        .test_id("chip-two-samples"),
                    )
                    .child(line(
                        "If they are the two ends of the same reads, leave them as they are.",
                        palette.muted,
                    )),
            ),
        );
    }
    if single_end_refused(draft) {
        checks = checks
            .child(mark_line(GuidedOutcome::Fail, SINGLE_END, true).test_id("chip-single-end"))
            .child(muted(SINGLE_END_ADVICE));
    }
    if missing(draft) && controls == 0 && !cut(draft) {
        checks = checks.child(mark_line(GuidedOutcome::Warning, NEEDS_CONTROL, true));
    }
    for text in left_out(draft) {
        checks = checks.child(muted(text));
    }
    if cut(draft) && controls == 0 && samples > 0 {
        checks = checks.child(muted(NO_IGG).test_id("chip-no-igg"));
    }
    let named_groups = groups(draft);
    if samples > 0
        && let [(only, _)] = named_groups.iter().collect::<Vec<_>>().as_slice()
    {
        checks = checks.child(muted(format!(
            "One group, {only}: Read quality and the Signal judge each sample. Find changed regions needs a second group."
        )));
    }
    let size: u64 = selection
        .samples
        .iter()
        .filter(|s| s.included)
        .map(words::sample_bytes)
        .sum();
    let summary = format!(
        "{} {} and {} {}, {}, in {}",
        samples,
        if samples == 1 { "sample" } else { "samples" },
        controls,
        if controls == 1 { "control" } else { "controls" },
        decimal_size(size),
        words::common_folder(selection).unwrap_or_default()
    );
    let mut body = column()
        .test_id("chip-reads")
        .child(title("Your reads"))
        .child(prose(if cut(draft) {
            CUT_EXPLANATION
        } else {
            EXPLANATION
        }))
        .child(muted(words::LINKED))
        .child(checks)
        .child(bold(summary))
        .child(
            row()
                .child(t("Organism"))
                .children(
                    [
                        (ReadsOrganism::Human, "Human"),
                        (ReadsOrganism::Mouse, "Mouse"),
                    ]
                    .into_iter()
                    .map(|(kind, label)| {
                        let choose = a.organism.clone();
                        widgets::enabled(
                            pill(label, selection.organism == kind, move || choose(kind)),
                            editable,
                        )
                    }),
                )
                .child(line(
                    "It picks the reference: GENCODE 50 for human, M39 for mouse.",
                    palette.muted,
                )),
        );
    if chip.antibodies.len() > 1 {
        let counts: BTreeMap<String, usize> = chip
            .antibodies
            .iter()
            .map(|antibody| {
                let n = draft
                    .groups
                    .iter()
                    .filter(|f| {
                        !f.is_control() && f.antibody.get_untracked().eq_ignore_ascii_case(antibody)
                    })
                    .count();
                (antibody.clone(), n)
            })
            .collect();
        body = body.child(
            row()
                .child(t("This analysis is about"))
                .children(chip.antibodies.iter().map(|antibody| {
                    let n = counts.get(antibody).copied().unwrap_or_default();
                    let about = c.about.clone();
                    let name = antibody.clone();
                    widgets::enabled(
                        pill(
                            &format!("{antibody} · {n} {}", if n == 1 { "sample" } else { "samples" }),
                            antibody.eq_ignore_ascii_case(&chip.choice.antibody),
                            move || about(name.clone()),
                        ),
                        editable,
                    )
                    .test_id(&format!("chip-about-{antibody}"))
                }))
                .child(line(
                    "One antibody in an analysis: another analysis from this folder can be about the other.",
                    palette.muted,
                )),
        );
    }
    let antibody = chip.choice.antibody.trim();
    let target_line = if antibody.is_empty() {
        "Type each sample’s antibody first.".to_owned()
    } else {
        let what = match (chip.choice.method.is_cut(), chip.choice.target) {
            (false, ChipTarget::Factor) => "sharp peaks, and the Motifs step applies.",
            (false, ChipTarget::SharpMark) => "sharp peaks, and no Motifs step.",
            (false, ChipTarget::BroadMark) => "wide peaks, and no Motifs step.",
            (true, ChipTarget::Factor) => {
                "the Motifs step applies, and Read quality expects short fragments."
            }
            (true, _) => {
                "no Motifs step. SEACR finds sharp and wide peaks alike; this sets what Read quality expects."
            }
        };
        let planned = page
            .planned
            .is_some_and(|plan| plan.target() == chip.choice.target);
        if planned {
            format!("From Experiment design: {what}")
        } else if chip.target_guessed {
            format!("Guessed from “{antibody}”: {what}")
        } else {
            let mut what = what.to_owned();
            if let Some(first) = what.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            what
        }
    };
    body = body
        .child(row().child(t("The antibody is against a")).children(
            ChipTarget::ALL.into_iter().map(|target| {
                let choose = c.target.clone();
                widgets::enabled(
                    pill(
                        target.label(),
                        !antibody.is_empty() && chip.choice.target == target,
                        move || choose(target),
                    ),
                    editable && !antibody.is_empty(),
                )
                .test_id(&format!("chip-target-{}", target.label()))
            }),
        ))
        .child(line(target_line, palette.muted).test_id("chip-target-line"));
    if chip.choice.method.is_cut() {
        body = body
            .child(
                row()
                    .child(t("Spike-in"))
                    .children(ChipSpikeIn::ALL.into_iter().map(|spike| {
                        let choose = c.spike_in.clone();
                        widgets::enabled(
                            pill(spike.label(), chip.choice.spike_in == spike, move || {
                                choose(spike)
                            }),
                            editable,
                        )
                        .test_id(&format!("chip-spike-{}", spike.label()))
                    })),
            )
            .child(line(
                if chip.choice.spike_in == ChipSpikeIn::EColi
                    && page
                        .planned
                        .is_some_and(|plan| plan.across == Some(sandhill_proto::ChipAcross::Yes))
                {
                    "From Experiment design: added to every tube."
                } else {
                    SPIKE_LINE
                },
                palette.muted,
            ));
    }
    body = body.child(table(page, a, c, editable));
    if page.fixed {
        body = body.child(muted("The samples are fixed after finding peaks starts."));
    }
    let groups = named_groups;
    let mut group_card = card("Groups");
    for (group, replicates) in &groups {
        let numbers = listed(&replicates.iter().map(u32::to_string).collect::<Vec<_>>());
        let kind = if replicates.len() == 1 {
            "replicate"
        } else {
            "replicates"
        };
        group_card = group_card.child(line(format!("{group}: {kind} {numbers}."), palette.muted));
    }
    if !page.fixed {
        group_card = group_card.child(line(
            match (&sheet, draft.pending, draft.edited) {
                (_, false, _) => "Confirmed. Typing in a row asks again.".to_owned(),
                (Some(sheet), true, false) => format!("From {sheet}. Type in a row to change it."),
                (_, true, true) => "Check the groups and replicates.".to_owned(),
                (None, true, false) => {
                    "Guessed from the names. Type in a row to change it.".to_owned()
                }
            },
            palette.muted,
        ));
    }
    let mut controls_card = card("Controls");
    for text in controls_card_lines(draft) {
        controls_card = controls_card.child(line(text, palette.muted));
    }
    let caller = cut_caller(draft);
    controls_card = controls_card.child(match (cut(draft), controls, caller) {
        (false, _, _) => line(CONTROL_NOTE, palette.muted),
        (true, 0, _) => line(NO_IGG_CARD, palette.muted),
        (true, _, None) => {
            line(sandhill_proto::CUT_MIXED_CONTROLS, palette.warn).test_id("chip-mixed-controls")
        }
        (true, _, Some(CutCaller::Macs2)) => {
            line(INPUT_NOTE, palette.muted).test_id("chip-input-note")
        }
        (true, _, Some(CutCaller::Seacr)) => line(IGG_NOTE, palette.muted),
    });
    if draft.pending {
        controls_card = controls_card.child(
            small_button(
                "Confirm the Groups and Controls",
                Kind::Primary,
                editable && samples > 0,
                act(&c.confirm),
            )
            .test_id("chip-confirm"),
        );
    }
    let mut cards = view()
        .flex_row()
        .flex_wrap()
        .gap(px(look::GAP_8))
        .child(group_card)
        .child(controls_card);
    if chip.choice.method.is_cut() {
        cards = cards.child(card("Spike-in").child(line(
            match chip.choice.spike_in {
                ChipSpikeIn::None => "None named: each sample is scaled by its own size, and nothing about E. coli is fetched.",
                ChipSpikeIn::EColi => "Each sample’s reads from E. coli DNA are counted, and the tracks and comparisons are scaled by them. Read quality warns if any sample has fewer than 1,000.",
            },
            palette.muted,
        )));
    }
    let sheet_card = card("Sample sheet");
    cards = cards.child(match &sheet {
        Some(_) if page.planned.is_some() && from_plan_sheet(page) => sheet_card
            .child(t(sandhill_proto::DESIGN_SAMPLES.to_owned()))
            .child(line(
                "From Experiment design: each file’s group, replicate, antibody and control are used as planned.",
                palette.muted,
            ))
            .child(
                small_button("Choose Another…", Kind::Plain, editable, act(&a.sheet))
                    .test_id("reads-choose-sheet"),
            ),
        Some(sheet) => sheet_card
            .child(t((*sheet).to_owned()))
            .child(line(
                if chip.choice.method.is_cut() {
                    "Sandhill’s sample sheet with antibody and control columns, or nf-core/cutandrun’s: each file’s sample, group, replicate, antibody and control are used as written."
                } else {
                    "Sandhill’s sample sheet with antibody and control columns, or nf-core/chipseq’s: each file’s sample, group, replicate, antibody and control are used as written."
                },
                palette.muted,
            ))
            .child(
                small_button("Choose Another…", Kind::Plain, editable, act(&a.sheet))
                    .test_id("reads-choose-sheet"),
            ),
        None => sheet_card
            .child(line(
                "None found beside the reads. A sheet can name each file’s sample, group, replicate, antibody and control.",
                palette.muted,
            ))
            .child(
                small_button("Choose a Sample Sheet…", Kind::Plain, editable, act(&a.sheet))
                    .test_id("reads-choose-sheet"),
            ),
    });
    cards = cards.child(card("Checksums").child(line(
        super::inputs::checksum_line(page.guide),
        palette.muted,
    )));
    body = body.child(cards);
    if let Some(error) = &page.guide.save_error {
        body = body.child(mark_line(GuidedOutcome::Fail, error.clone(), true));
    }
    body
}

/// The reads' sheet is the plan's own samples list.
fn from_plan_sheet(page: &Page) -> bool {
    page.draft
        .selection
        .sample_sheet
        .as_deref()
        .is_some_and(|path| path.ends_with(sandhill_proto::DESIGN_SAMPLES))
}

pub(crate) fn footer(page: &Page, next: &Act) -> View {
    let p = gp();
    let refused = single_end_refused(page.draft);
    let ready = !page.draft.pending && !page.guide.saving && !refused;
    let tag = page
        .draft
        .chip
        .as_ref()
        .is_some_and(|chip| chip.choice.method == sandhill_proto::ChipMethod::CutTag);
    let mixed = cut(page.draft) && cut_caller(page.draft).is_none();
    let ready = ready && !mixed;
    let (mark, message) = if refused {
        (
            ("warning", p.warn),
            if tag { PAIRED_ONLY_TAG } else { PAIRED_ONLY },
        )
    } else if mixed {
        (("warning", p.warn), ONE_KIND)
    } else if page.draft.pending && missing(page.draft) {
        (("warning", p.warn), GIVE_CONTROLS)
    } else if page.draft.pending {
        (("warning", p.warn), CONFIRM_FIRST)
    } else {
        (("step.done", p.ok), "Ready to continue")
    };
    footer_bar(
        Some(mark),
        message.into(),
        vec![small_button("Continue", Kind::Primary, ready, act(next)).test_id("guided-continue")],
    )
}

/// A row inside a table cell: one line, never wrapped.
fn in_cell() -> View {
    view().flex_row().items_center().min_w(px(0.0))
}

/// A cell's menu button: its value and a chevron, pressed for a menu.
fn menu_cell(label: String, warn: bool, enabled: bool, open: impl Fn() + 'static) -> View {
    let p = gp();
    let colour = if warn { p.warn } else { p.text };
    // One line in the cell: the name gives way, never the arrow.
    let button = in_cell()
        .max_w(relative(1.0))
        .gap(px(look::GAP_2))
        .px(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(if warn { p.warn } else { p.line })
        .child(
            cell_text(label)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .min_w(px(0.0))
                .flex_shrink(1.0)
                .text_color(colour),
        )
        .child(view().flex_none().child(crate::icons::icon(
            "chevron.down",
            look::icon_small,
            p.muted,
        )));
    if enabled {
        button.on_press(open)
    } else {
        button
    }
}

fn table(page: &Page, a: &ReadsActions, c: &ChipActions, editable: bool) -> View {
    let p = gp();
    let draft = page.draft;
    let samples = &draft.selection.samples;
    let h = look::dense_row();
    let (use_w, sample_w, group_w, replicate_w, antibody_w, control_w, reads_w, size_w, menu_w) = (
        h * 2.7,
        h * 7.4,
        h * 4.0,
        h * 3.3,
        h * 4.6,
        h * 7.0,
        h * 3.0,
        h * 2.8,
        h * 1.3,
    );
    let files_cell = || {
        view()
            .flex_1()
            .min_w(px(h * 3.))
            .pr(px(look::GAP_6))
            .overflow_hidden()
    };
    let bold_cell = |s: &str| cell_text(s).font_weight(FontWeight::SEMIBOLD);
    let n = samples.iter().filter(|s| s.included).count();
    let all = if n == 0 {
        Some(false)
    } else if n == samples.len() {
        Some(true)
    } else {
        None
    };
    let change_all = a.tick.clone();
    let mut table = table_box().w_full().test_id("chip-reads-table").child(
        table_row(true, false)
            .child(
                cell(use_w).child(
                    in_cell()
                        .gap(px(look::GAP_4))
                        .child(
                            tick(all, editable, "Use all samples", move |on| {
                                change_all(None, on)
                            })
                            .test_id("chip-use-all"),
                        )
                        .child(bold_cell("Use")),
                ),
            )
            .child(cell(sample_w).child(bold_cell("Sample")))
            .child(cell(group_w).child(bold_cell("Group")))
            .child(cell(replicate_w).child(bold_cell("Replicate")))
            .child(cell(antibody_w).child(bold_cell("Antibody")))
            .child(cell(control_w).child(bold_cell("Control")))
            .child(cell(reads_w).child(bold_cell("Reads")))
            .child(files_cell().child(bold_cell("Files")))
            .child(cell(size_w).items_end().child(bold_cell("Size")))
            .child(cell(menu_w)),
    );
    let controls = included_controls(draft);
    let kind_word = draft
        .groups
        .iter()
        .find_map(|f| f.control_kind.get_untracked())
        .unwrap_or_else(|| {
            draft
                .chip
                .as_ref()
                .map_or(ChipControlKind::InputDna, |chip| {
                    chip.choice.method.control_kind()
                })
        });
    let guess = draft.pending && !draft.edited && draft.selection.sample_sheet.is_none();
    let rows_of = |control_rows: bool, table: View, ix_start: &mut usize| -> View {
        let mut table = table;
        for (ix, sample) in samples.iter().enumerate() {
            let Some(fields) = draft.groups.iter().find(|f| f.sample == sample.name) else {
                if control_rows {
                    continue;
                }
                // A file with no row yet is a sample.
                table = table.child(plain_row(a, sample, ix, editable));
                continue;
            };
            if fields.is_control() != control_rows {
                continue;
            }
            *ix_start += 1;
            let used = sample.included
                && !page.guide.pipeline.state.as_ref().is_some_and(|state| {
                    state.left_out.iter().any(|row| row.sample == sample.name)
                });
            let colour = if used { p.text } else { p.muted };
            let toggle = a.tick.clone();
            let menu = a.menu.clone();
            let text_field = |label: &str, value: Signal<String>, width: f32, id: &str| {
                if editable && used {
                    let edited = c.edited.clone();
                    cell(width)
                        .child(
                            field(value, "")
                                .label(format!("{label} for {}", sample.name))
                                .on_change(move |new_value: &str| {
                                    value.set(new_value.to_owned());
                                    edited();
                                })
                                .test_id(&format!("chip-{id}-{ix}")),
                        )
                        .child(typed(value))
                } else {
                    cell(width).child(cell_text(value.get_untracked()).text_color(colour))
                }
            };
            let dash = |width: f32| cell(width).child(cell_text("–").text_color(p.muted));
            let name_cell = cell(sample_w).child(
                in_cell()
                    .gap(px(look::GAP_4))
                    .child(
                        cell_text(sample.name.clone())
                            .number_of_lines(1)
                            .text_color(colour),
                    )
                    .children(guess.then(|| {
                        cell_text("Guess")
                            .select_none()
                            .text_color(p.muted)
                            .px(px(look::GAP_4))
                            .rounded(px(look::CONTROL_RADIUS))
                            .bg(p.ink(look::ROW_HOVER))
                    })),
            );
            let (group_cell, replicate_cell, antibody_cell, control_cell) = if control_rows {
                let kind = fields.control_kind.get_untracked().unwrap_or(kind_word);
                let set = c.control_kind.clone();
                let name = sample.name.clone();
                let antibody = menu_cell(kind.label().into(), false, editable && used, move || {
                    let (input, igg, back) = (set.clone(), set.clone(), set.clone());
                    let (n1, n2, n3) = (name.clone(), name.clone(), name.clone());
                    drop(popup_menu(vec![
                        MenuItem::new("Input DNA")
                            .on_select(move || input(n1.clone(), Some(ChipControlKind::InputDna))),
                        MenuItem::new("IgG")
                            .on_select(move || igg(n2.clone(), Some(ChipControlKind::Igg))),
                        MenuItem::new("A Sample, Not a Control")
                            .on_select(move || back(n3.clone(), None)),
                    ]));
                });
                (
                    dash(group_w),
                    dash(replicate_w),
                    cell(antibody_w).child(antibody),
                    dash(control_w),
                )
            } else {
                let set_kind = c.control_kind.clone();
                let name = sample.name.clone();
                let antibody = cell(antibody_w).child(
                    in_cell()
                        .gap(px(look::GAP_2))
                        .child(
                            text_field("Antibody", fields.antibody, antibody_w - h, "antibody")
                                .flex_1(),
                        )
                        .children((editable && used).then(|| {
                            widgets::icon_button("chevron.down", false)
                                .label(format!("Make {} a control", sample.name))
                                .on_press(move || {
                                    let (input, igg) = (set_kind.clone(), set_kind.clone());
                                    let (n1, n2) = (name.clone(), name.clone());
                                    drop(popup_menu(vec![
                                        MenuItem::new("Input DNA (a Control)").on_select(
                                            move || {
                                                input(n1.clone(), Some(ChipControlKind::InputDna))
                                            },
                                        ),
                                        MenuItem::new("IgG (a Control)").on_select(move || {
                                            igg(n2.clone(), Some(ChipControlKind::Igg))
                                        }),
                                    ]));
                                })
                        })),
                );
                let current = fields.control.get_untracked();
                let optional = cut(draft);
                let none = optional && current.trim().is_empty();
                let warn = used && !controls.contains(&current) && !none;
                let label = if controls.contains(&current) {
                    current
                } else if none {
                    "None".to_owned()
                } else {
                    "Choose…".to_owned()
                };
                let choose = c.control.clone();
                let options = controls.clone();
                let name = sample.name.clone();
                let control = menu_cell(
                    label,
                    warn,
                    editable && used && !options.is_empty(),
                    move || {
                        let mut items: Vec<MenuItem> = options
                            .iter()
                            .map(|control| {
                                let (choose, name, control) =
                                    (choose.clone(), name.clone(), control.clone());
                                MenuItem::new(control.clone())
                                    .on_select(move || choose(name.clone(), control.clone()))
                            })
                            .collect();
                        if optional {
                            // CUT&RUN and CUT&Tag run without IgG (plan section 7).
                            let (choose, name) = (choose.clone(), name.clone());
                            items.push(
                                MenuItem::new("None")
                                    .on_select(move || choose(name.clone(), String::new())),
                            );
                        }
                        drop(popup_menu(items));
                    },
                );
                (
                    text_field("Group", fields.group, group_w, "group"),
                    text_field("Replicate", fields.replicate, replicate_w, "replicate"),
                    antibody,
                    cell(control_w).child(control),
                )
            };
            let layout = if sample
                .lanes
                .first()
                .is_some_and(|lane| lane.read2.is_some())
            {
                "Paired"
            } else {
                "Single"
            };
            let layout = if sample.lanes.len() > 1 {
                format!("{layout} · {} lanes", sample.lanes.len())
            } else {
                layout.into()
            };
            let files = sample
                .lanes
                .iter()
                .flat_map(|lane| lane.files())
                .map(|file| words::file_name(&file.path))
                .collect::<Vec<_>>()
                .join(", ");
            table = table.child(
                table_row(false, (*ix_start).is_multiple_of(2))
                    .test_id(&format!("chip-reads-row-{ix}"))
                    .child(
                        cell(use_w)
                            .child(tick(
                                Some(used),
                                editable,
                                &format!("Use {}", sample.name),
                                move |on| toggle(Some(ix), on),
                            ))
                            .child(yes_no(used)),
                    )
                    .child(name_cell)
                    .child(group_cell)
                    .child(replicate_cell)
                    .child(antibody_cell)
                    .child(control_cell)
                    .child(cell(reads_w).child(cell_text(layout).text_color(colour)))
                    .child(
                        files_cell().child(
                            cell_text(files)
                                .number_of_lines(1)
                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                .text_color(p.muted),
                        ),
                    )
                    .child(
                        cell(size_w).items_end().child(
                            cell_text(decimal_size(words::sample_bytes(sample)))
                                .tabular_nums()
                                .text_color(colour),
                        ),
                    )
                    .child(cell(menu_w).children(editable.then(|| {
                        widgets::icon_button("more", false)
                            .label(format!("{}’s files and name", sample.name))
                            .on_press(move || menu(ix))
                    }))),
            );
        }
        table
    };
    let mut count = 0;
    table = rows_of(false, table, &mut count);
    let has_controls = draft.groups.iter().any(|f| f.is_control());
    if has_controls {
        // CUT&RUN's Inputs are Input DNA too (Q1229).
        let word = if kind_word == ChipControlKind::Igg
            && !(cut(draft) && cut_caller(draft) == Some(CutCaller::Macs2))
        {
            IGG_WORD
        } else {
            INPUT_WORD
        };
        table = table.child(
            table_row(true, false)
                .child(
                    row()
                        .gap(px(look::GAP_8))
                        .pl(px(look::GAP_8))
                        .child(cell_text("Controls").font_weight(FontWeight::SEMIBOLD))
                        .child(cell_text(word).text_color(p.muted)),
                )
                .test_id("chip-controls-head"),
        );
        let mut count = 0;
        table = rows_of(true, table, &mut count);
    }
    view().child(scroll().horizontal().w_full().child(table.min_w(px(use_w
        + sample_w
        + group_w
        + replicate_w
        + antibody_w
        + control_w
        + reads_w
        + size_w
        + menu_w
        + h * 4.
        + look::GAP_12))))
}

/// A file the guesses gave no row: drawn as a sample to type in.
fn plain_row(
    a: &ReadsActions,
    sample: &sandhill_proto::ReadsSample,
    ix: usize,
    editable: bool,
) -> View {
    let p = gp();
    let toggle = a.tick.clone();
    table_row(false, false)
        .child(
            cell(look::dense_row() * 2.7)
                .child(tick(
                    Some(sample.included),
                    editable,
                    &format!("Use {}", sample.name),
                    move |on| toggle(Some(ix), on),
                ))
                .child(yes_no(sample.included)),
        )
        .child(
            cell(look::dense_row() * 7.4).child(cell_text(sample.name.clone()).text_color(p.muted)),
        )
}
