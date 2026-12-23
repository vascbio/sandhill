//! Experiment design for ChIP-seq, CUT&RUN and CUT&Tag (phase 5 of
//! `docs/design/chip-cut-plan.md`, approved as drawn on 2026-12-11,
//! Q1248 to Q1252), as drawn in `docs/design/ui/chip-cut/`
//! (`design-cutrun`, `design-chip-broad`, `design-undecided`,
//! `design-sheet`): the method and the antibody first, the samples, the
//! suggestions with their sources, or while the method isn't decided the
//! three side by side; the checks and notes beside them; and the sheet and
//! its samples list once written.

use nsh_core::prelude::*;
use sandhill_proto::{
    ChipAcross, ChipCells, ChipCompare, ChipCompareMark, ChipControlKind, ChipLibrary, ChipMethod,
    ChipPlan, ChipPlanMethod, ChipTarget, DESIGN_SAMPLES, DESIGN_SHEET_PDF, DESIGN_SHEET_TEXT,
    DESIGN_SUMMARY, DesignAnswers, DesignCollected, DesignKept, DesignSamples, DesignSuggestion,
    GuidedStatus, GuidedStep, design_chip_libraries,
};

use super::super::images::view::{Mark, card, mark_line, split};
use super::super::view::{Shown, bold, column, look_at_note, prose, row, t};
use super::DesignGuide;
use super::view::{
    batches, choices, groups_table, organism_question, pills, question, suggestion_row,
    suggestions, title,
};
use crate::icons::icon;
use crate::look;
use crate::quick::guided::copying::{copied, copies};
use crate::quick::view::{FACT_LABEL, gp, heading, line, pill};
use crate::workbench::Workbench;

/// The page's first line, as drawn.
pub const EXPLANATION_CHIP: &str = "Before sequencing: say what you will map and in what samples, and Sandhill suggests the method, the control, the cells and the reads, each suggestion with its reason and source. It writes the sheet for the sequencing facility and the sample list that Your reads reads back.";

fn plan(a: &DesignAnswers) -> ChipPlan {
    a.chip.clone().unwrap_or_default()
}

fn set_chip(a: &mut DesignAnswers) -> &mut ChipPlan {
    a.chip.get_or_insert_with(Default::default)
}

/// The open step's page for a ChIP-seq, CUT&RUN or CUT&Tag plan.
pub fn body(s: &Shown, step: &GuidedStep, d: &DesignGuide, a: &DesignAnswers) -> View {
    let p = gp();
    let made = d.made.is_some() && step.status == GuidedStatus::Done;
    let mut head = column()
        .gap(px(look::GAP_8))
        .test_id("design-page")
        .child(title("Experiment design"))
        .child(prose(EXPLANATION_CHIP));
    if let Some(error) = &d.error {
        head = head.child(line(error.clone(), p.err).max_w(|| px(look::reading_measure())));
    }
    let undecided = plan(a).method == Some(ChipPlanMethod::NotDecided);
    let mut results = column()
        .gap(px(look::GAP_8))
        .child(method_section(&s.wb, a))
        .child(samples_section(s, d, a));
    let compare = d.advice.as_ref().and_then(|x| x.compare.clone());
    results = match (undecided, compare) {
        (true, Some(compare)) if a.complete() => results.child(compare_section(s, d, &compare)),
        _ => results.child(suggestions(s, d, a)),
    };
    if made {
        results = results.child(sheet_section(d, a));
    }
    split(s.notes_beside(), head, results, notes(s, d, a, made))
}

/// "Guessed from “AR”: the Motifs step applies."
fn target_line(chip: &ChipPlan) -> String {
    let steps = if chip.target().motifs() {
        "the Motifs step applies"
    } else {
        "no Motifs step"
    };
    match (chip.target.is_none(), chip.antibody()) {
        (_, "") => "Type the antibody’s target, and Sandhill guesses what it is.".into(),
        (true, name) => format!("Guessed from “{name}”: {steps}."),
        (false, _) => {
            let mut said = steps.to_string();
            if let Some(first) = said.get(..1) {
                said.replace_range(..1, &first.to_uppercase());
            }
            format!("{said}.")
        }
    }
}

fn method_section(wb: &Workbench, a: &DesignAnswers) -> View {
    let p = gp();
    let chip = plan(a);
    let target_label: fn(ChipTarget) -> &'static str = ChipTarget::label;
    let mut targets = pills();
    for target in ChipTarget::ALL {
        let wb = wb.clone();
        let name = serde_json::to_value(target)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        targets = targets.child(
            pill(
                target_label(target),
                !chip.antibody().is_empty() && chip.target() == target,
                move || wb.design_change(|a| set_chip(a).target = Some(target)),
            )
            .test_id(&format!("design-target-{name}")),
        );
    }
    targets = targets.child(
        line(target_line(&chip), p.muted)
            .pl(px(look::GAP_6))
            .test_id("design-target-line"),
    );
    let antibody = super::bench::typed(
        wb,
        wb.guide.design_antibody,
        "AR",
        120.0,
        "design-antibody",
        Workbench::design_antibody_done,
    );
    let mut section = column()
        .gap(px(look::GAP_6))
        .child(heading("The method and the antibody"))
        .child(question(
            "Method",
            choices(
                wb,
                "method",
                &ChipPlanMethod::ALL,
                chip.method,
                ChipPlanMethod::label,
                |a, v| set_chip(a).method = Some(v),
            ),
        ))
        .child(question("Antibody against", antibody))
        .child(question("", targets));
    match chip.decided() {
        Some(ChipMethod::ChipSeq) => {
            section = section.child(question(
                "Control",
                pills()
                    .child(pill("Input DNA", true, || {}).test_id("design-control-input-dna"))
                    .child(
                        line(
                            "ChIP-seq’s control: Sandhill needs one for every sample.",
                            p.muted,
                        )
                        .pl(px(look::GAP_6)),
                    ),
            ));
        }
        Some(_) => {
            let kind = chip.control_kind().unwrap_or(ChipControlKind::Igg);
            let said = match kind {
                ChipControlKind::Igg => "SEACR finds each sample’s peaks against its IgG.",
                ChipControlKind::InputDna => {
                    "MACS2 finds each sample’s peaks against its Input DNA, as for ChIP-seq."
                }
            };
            section = section.child(question(
                "Control",
                choices(
                    wb,
                    "control",
                    &[ChipControlKind::Igg, ChipControlKind::InputDna],
                    Some(kind),
                    ChipControlKind::label,
                    |a, v| set_chip(a).control = Some(v),
                )
                .child(line(said, p.muted).pl(px(look::GAP_6))),
            ));
        }
        None => {}
    }
    section
}

fn samples_section(s: &Shown, d: &DesignGuide, a: &DesignAnswers) -> View {
    let wb = &s.wb;
    let p = gp();
    let chip = plan(a);
    let target = if chip.antibody().is_empty() {
        "the antibody’s target".to_string()
    } else {
        chip.antibody().to_string()
    };
    let across = choices(
        wb,
        "across",
        &ChipAcross::ALL,
        chip.across,
        ChipAcross::label,
        |a, v| set_chip(a).across = Some(v),
    )
    .child(
        line(
            format!("Could the treatment change how much {target} binds everywhere at once?"),
            p.muted,
        )
        .pl(px(look::GAP_6)),
    );
    let in_batches = a.collected == Some(DesignCollected::InBatches);
    let mut collected = choices(
        wb,
        "collected",
        &DesignCollected::ALL,
        a.collected,
        DesignCollected::label,
        |a, v| a.collected = Some(v),
    );
    if in_batches {
        collected = collected.child(batches(wb, a));
    }
    let mut section = column()
        .gap(px(look::GAP_6))
        .child(heading("Your samples"))
        .child(question(
            "Samples",
            choices(
                wb,
                "samples",
                &[DesignSamples::Cells, DesignSamples::Tissue],
                a.samples,
                DesignSamples::label,
                |a, v| a.samples = Some(v),
            ),
        ))
        .child(question(
            "Kept as",
            choices(
                wb,
                "kept",
                &DesignKept::CHIP,
                a.kept,
                DesignKept::label,
                |a, v| a.kept = Some(v),
            ),
        ))
        .child(question(
            "Cells per sample",
            choices(
                wb,
                "chip-cells",
                &ChipCells::ALL,
                chip.cells,
                ChipCells::label,
                |a, v| set_chip(a).cells = Some(v),
            ),
        ))
        .child(question("Organism", organism_question(wb, d, a, "")))
        .child(question("Across the genome", across))
        .child(question("Groups", groups_table(s, d, a)))
        .child(question("Collected", collected));
    if in_batches {
        let spread = super::batches_line(a).unwrap_or_else(|| {
            "Days or plates. Set how many, and Sandhill fills in each library’s batch in the sheet, with a control for each group in each batch.".into()
        });
        section = section.child(question(
            "",
            view()
                .test_id("design-batches-line")
                .child(line(spread, p.muted).max_w(|| px(look::reading_measure()))),
        ));
    }
    section
}

/// The groups table's last row: the controls, named, one for each group
/// (in each batch), drawn faint since they follow the groups.
pub fn controls_row(a: &DesignAnswers, name_w: f32, count_w: f32) -> Option<View> {
    let p = gp();
    let kind = plan(a).control_kind()?;
    let controls: Vec<ChipLibrary> = design_chip_libraries(a)
        .into_iter()
        .filter(ChipLibrary::is_control)
        .collect();
    if controls.is_empty() {
        return None;
    }
    let names: Vec<String> = controls.iter().map(|c| c.name.clone()).collect();
    let each = if a.batch_count().is_some_and(|n| n > 1) {
        "one for each group in each batch"
    } else {
        "one for each group"
    };
    let names = match names.as_slice() {
        [one] => format!("{one}: {each}"),
        [first, second] => format!("{first}, {second}: {each}"),
        [first, .., last] if names.len() > 4 => format!("{first} to {last}: {each}"),
        all => format!("{}: {each}", all.join(", ")),
    };
    let cell = |w: f32| view().w(px(w)).flex_shrink_0().min_w(px(0.0));
    Some(
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .min_h(move || px(look::row()))
            .test_id("design-controls-row")
            .child(cell(name_w).child(line(kind.label(), p.muted)))
            .child(cell(count_w).child(line(controls.len().to_string(), p.muted)))
            .child(line(names, p.muted).flex_1().min_w(px(0.0))),
    )
}

/// While the method isn't decided: the best fit named, the three side by
/// side, its reason with sources, and a line that picking one shows the
/// rest (Q1249).
fn compare_section(s: &Shown, d: &DesignGuide, compare: &ChipCompare) -> View {
    let p = gp();
    let mut section = column()
        .gap(px(look::GAP_6))
        .test_id("design-compare")
        .child(heading("The three methods, for these answers"))
        .child(
            bold(compare.heading.clone())
                .max_w(|| px(look::reading_measure()))
                .test_id("design-compare-heading"),
        );
    let best = |m: ChipMethod| compare.best.contains(&m) && compare.best.len() < 3;
    let shade = |m: ChipMethod, v: View| {
        if best(m) {
            v.bg(p.ink(look::ROW_HOVER))
        } else {
            v
        }
    };
    let cell = || {
        view()
            .flex_1()
            .min_w(px(0.0))
            .px(px(look::GAP_6))
            .py(px(look::GAP_4))
    };
    let mut header = view()
        .flex_row()
        .items_stretch()
        // The empty corner copies as a column name: with nothing there the
        // methods' names would paste one column to the left.
        .child(
            view()
                .w(px(FACT_LABEL))
                .flex_shrink_0()
                .child(copied("Fact")),
        );
    for method in ChipMethod::ALL {
        let name = if best(method) {
            format!("{} · suggested", method.label())
        } else {
            method.label().to_string()
        };
        header = header.child(shade(method, cell().child(bold(name))));
    }
    let mut table = copies(view())
        .gap(px(0.0))
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .child(header);
    for compared in &compare.rows {
        let mut r = view()
            .flex_row()
            .items_stretch()
            .border_t(px(look::HAIRLINE))
            .border_t_color(p.line)
            .child(
                view()
                    .w(px(FACT_LABEL))
                    .flex_shrink_0()
                    .px(px(look::GAP_6))
                    .py(px(look::GAP_4))
                    .child(line(compared.label.clone(), p.muted)),
            );
        for (method, c) in ChipMethod::ALL.iter().zip(&compared.cells) {
            let mut content = view().flex_row().items_start().gap(px(look::GAP_4));
            match c.mark {
                Some(ChipCompareMark::Ok) => {
                    content = content.child(icon("step.done", look::icon_small, p.ok))
                }
                Some(ChipCompareMark::Warn) => {
                    content = content.child(icon("warning", look::icon_small, p.warn))
                }
                None => {}
            }
            content = content.child(t(c.text.clone()).flex_1().min_w(px(0.0)));
            r = r.child(shade(*method, cell().child(content)));
        }
        table = table.child(r);
    }
    section = section.child(table.test_id("design-compare-table"));
    if let Some(why) = d
        .advice
        .as_ref()
        .and_then(|x| x.suggestions.iter().find(|s| s.setting == "method"))
    {
        let label = match compare.best.as_slice() {
            [one] => format!("Why {}", one.label()),
            [a, b] => format!("Why {} or {}", a.label(), b.label()),
            _ => "Why".into(),
        };
        let item = DesignSuggestion {
            label,
            ..why.clone()
        };
        section = section.child(suggestion_row(s, &item, None));
    }
    section.child(line(
        "Pick a method above for its full suggestions and the sheet. The rest of your answers stay.",
        p.muted,
    ))
}

/// The checks, the notes, the advice card and what to look at.
fn notes(s: &Shown, d: &DesignGuide, a: &DesignAnswers, made: bool) -> View {
    let p = gp();
    let chip = plan(a);
    let mut checks: Vec<(Mark, String)> = Vec::new();
    let mut muted: Vec<String> = Vec::new();
    match chip.decided() {
        None if chip.method.is_some() => muted.push(
            "The sheet waits for a method: each asks the facility for different reads.".into(),
        ),
        None => {}
        Some(method) if a.complete() => {
            let kind = chip.control_kind().unwrap_or(method.control_kind());
            if method.is_cut() {
                checks.push((
                    Mark::Ok,
                    match kind {
                        ChipControlKind::Igg => "Each group has its IgG, and every sample a control: nf-core/cutandrun compares each with it.".into(),
                        ChipControlKind::InputDna => "Each group has its Input DNA, and every sample a control: nf-core/cutandrun finds the peaks against it with MACS2.".into(),
                    },
                ));
                checks.push((
                    Mark::Ok,
                    "Paired-end and one antibody: what nf-core/cutandrun and this Guide take."
                        .into(),
                ));
            } else if a.batch_count().is_some_and(|n| n > 1) {
                checks.push((
                    Mark::Ok,
                    "Every sample has an Input DNA from its own group and batch.".into(),
                ));
            } else {
                checks.push((
                    Mark::Ok,
                    "Every sample has an Input DNA from its own group.".into(),
                ));
            }
            if let Some(n) = a.batch_count().filter(|n| *n > 1) {
                let short: Vec<String> = a
                    .group_names()
                    .into_iter()
                    .zip(&a.groups)
                    .filter(|(_, g)| g.samples < n)
                    .map(|(name, _)| name)
                    .collect();
                if short.is_empty() {
                    checks.push((Mark::Ok, "Every group is in each batch.".into()));
                } else {
                    checks.push((
                        Mark::Warn,
                        format!(
                            "{} {} fewer samples than batches, so not in every batch.",
                            super::super::reads::pipeline::words::listed(&short),
                            if short.len() == 1 { "has" } else { "have" }
                        ),
                    ));
                }
            }
        }
        Some(_) => {}
    }
    if chip.several_antibodies() {
        checks.push((
            Mark::Warn,
            "One antibody in an analysis: plan each antibody as its own.".into(),
        ));
    }
    if made {
        checks.push((
            Mark::Ok,
            "The sheet is written; change an answer and Make the Sheet Again.".into(),
        ));
    }
    if chip.decided().is_some() && !chip.antibody().is_empty() && chip.target().is_mark() {
        muted.push(
            "Motifs isn’t a step for a histone mark: Sandhill finds motifs only for a transcription factor."
                .into(),
        );
    }
    let warnings = checks.iter().filter(|(m, _)| *m != Mark::Ok).count();
    let mut notes = column()
        .gap(px(look::GAP_6))
        .test_id("design-notes")
        .child(bold(match warnings {
            0 => "No warnings".to_string(),
            1 => "1 warning".to_string(),
            n => format!("{n} warnings"),
        }));
    for (mark, said) in checks {
        notes = notes.child(mark_line(mark, said, false));
    }
    for said in muted {
        notes = notes.child(line(said, p.muted));
    }
    notes = notes.child(card("Advice, not orders", 300.0).w_full().child(line(
        "Your lab’s own way and your facility’s come first: change any answer and the suggestions follow. Every rule names its source, with the day it was checked.".to_string(),
        p.muted,
    )));
    if made && s.analysis.waits_for_reads() {
        notes = notes.child(card("When the reads come", 300.0).w_full().child(line(
            "Your reads asks where they are. It fills in each library’s group, replicate, antibody and control from this list, and says where the reads and the plan differ.".to_string(),
            p.muted,
        )));
    }
    let look_at = if made {
        "the sample names: the facility usually puts them in the file names, which is how Your reads matches each file to its row."
    } else if chip.method == Some(ChipPlanMethod::NotDecided) {
        "the cells row first: it decides most. Then what the antibody is against: high salt suits a histone mark, not always a factor."
    } else if chip.across == Some(ChipAcross::Yes) && chip.decided() == Some(ChipMethod::CutRun) {
        "the spike-in line: it is the one thing that can’t be added after sequencing. Without it, samples are compared by their own size, and a change across the whole genome doesn’t show."
    } else if chip.decided() == Some(ChipMethod::ChipSeq) && chip.target() == ChipTarget::BroadMark
    {
        "the reads line: a wide mark needs more than twice a factor’s reads, and each Input as many as its deepest sample."
    } else {
        "the control row: every sample needs one, made with its own samples."
    };
    let _ = d;
    notes.child(look_at_note(look_at))
}

/// The sheet once written: its files, the request as the facility reads
/// it, and the samples list Your reads reads back.
fn sheet_section(d: &DesignGuide, a: &DesignAnswers) -> View {
    let p = gp();
    let pdf = d.made.as_ref().is_some_and(|m| m.pdf.is_some());
    let mut section = column()
        .gap(px(look::GAP_6))
        .test_id("design-sheet")
        .child(super::bench::written("The sheet"))
        .child(super::bench::files(
            &[
                (DESIGN_SHEET_PDF, "one page for the facility, made with Quarto"),
                (
                    DESIGN_SHEET_TEXT,
                    "the same, to paste into an email or the facility’s form",
                ),
                (
                    DESIGN_SAMPLES,
                    "each library’s sample, group, replicate, antibody, control and batch: what Your reads reads back",
                ),
                (
                    DESIGN_SUMMARY,
                    "each answer and suggestion with its reason and source",
                ),
            ],
            pdf,
        ));
    if let Some(request) = &d.request {
        section = section.child(
            view()
                .p(px(look::GAP_8))
                .rounded(px(look::CONTROL_RADIUS))
                .bg(p.ink(look::ROW_HOVER))
                .test_id("design-request")
                .child(
                    text(request.trim_end().to_string())
                        .font_family(look::mono_family())
                        .text_size(move || px(look::code())),
                ),
        );
    }
    let libraries = design_chip_libraries(a);
    let header = [
        "sample",
        "group",
        "replicate",
        "antibody",
        "control",
        "batch",
    ];
    let dash = |cell: Option<String>| cell.unwrap_or_else(|| "–".into());
    let batch = |l: &ChipLibrary| match (l.batch, a.collected) {
        (Some(n), _) => n.to_string(),
        (None, Some(DesignCollected::InBatches)) => "–".into(),
        (None, _) => "1".into(),
    };
    let cell = |s: String, bold_: bool| {
        let v = view().flex_1().min_w(px(0.0)).px(px(look::GAP_6));
        if bold_ {
            v.child(bold(s))
        } else {
            v.child(t(s).number_of_lines(1))
        }
    };
    let mut table = copies(view())
        .rounded(px(look::CONTROL_RADIUS))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .max_w(px(780.0))
        .test_id("design-samples-table");
    let mut head = row().min_h(move || px(look::row()));
    for h in header {
        head = head.child(cell(h.to_string(), true));
    }
    table = table.child(head);
    for l in &libraries {
        let cells = [
            l.name.clone(),
            dash(l.group.clone()),
            dash(l.replicate.map(|n| n.to_string())),
            l.antibody.clone(),
            dash(l.control.clone()),
            batch(l),
        ];
        let mut r = row()
            .min_h(move || px(look::row()))
            .border_t(px(look::HAIRLINE))
            .border_t_color(p.line);
        for c in cells {
            r = r.child(cell(c, false));
        }
        table = table.child(r);
    }
    let chip = plan(a);
    let control = match chip.control_kind() {
        Some(ChipControlKind::InputDna) => "An Input’s row names Input",
        _ => "An IgG’s row names IgG",
    };
    section
        .child(heading(DESIGN_SAMPLES))
        .child(table)
        .child(line(
            format!(
                "{control} as its antibody, as Your reads’ own sheet does; the method and what {} is against are kept in the analysis, not in the list.",
                if chip.antibody().is_empty() { "the antibody" } else { chip.antibody() }
            ),
            p.muted,
        ).max_w(|| px(look::reading_measure())))
}

impl Workbench {
    /// The antibody as typed, kept; what it is against is guessed again
    /// from the new name.
    pub fn design_antibody_done(&self) {
        let typed = self
            .guide
            .design_antibody
            .get_untracked()
            .trim()
            .to_string();
        let same = self.guide.design.with_untracked(|d| {
            d.answers
                .as_ref()
                .and_then(|a| a.chip.as_ref())
                .is_some_and(|c| c.antibody == typed)
        });
        if !same {
            self.design_change(|a| {
                let chip = set_chip(a);
                chip.antibody = typed;
                chip.target = None;
            });
        }
    }
}
