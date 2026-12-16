//! Experiment design for Western blot and RT-qPCR (phase 5 of
//! `docs/design/western-qpcr-plan.md`, Q1158–Q1164), as drawn in
//! `docs/design/ui/western-qpcr/` (`design-western`,
//! `design-western-sheet`, `design-qpcr`, `design-qpcr-sheet`): the
//! bench's questions, the suggestions with their sources, and the loading
//! order or plate layout once it is made, with the checks beside them.
//! A plan waiting for its pictures or export shows that on its next step.

use nsh_core::prelude::*;
use sandhill_proto::{
    BENCH_SAMPLES, BenchLayout, BlotControl, BlotImager, DesignAnswers, DesignSamples, GuidedCheck,
    GuidedKind, GuidedOutcome, GuidedStatus, GuidedStep, GuidedStepId, LOADING_ORDER,
    LOADING_ORDER_PDF, PLATE_LAYOUT, PLATE_LAYOUT_PDF, PlannedHolds, QpcrChemistry,
    QpcrPlanEfficiency, QpcrRole, gene_list, plate_shape,
};

use super::super::images::view::{Mark, card, mark_line, split};
use super::super::reads::view::{footer_bar, tick};
use super::super::view::{Shown, bold, column, look_at_note, prose, row, t};
use super::DesignGuide;
use super::view::{choices, groups_table, organism_question, pills, question, suggestions, title};
use crate::icons::icon;
use crate::look;
use crate::quick::guided::copying::copies;
use crate::quick::view::{field, gp, heading, line, pill, small_button};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

pub const EXPLANATION_BLOTS: &str = "Before the gel: say what you will measure, and Sandhill suggests how to load and image it, each suggestion with its reason and source. It writes the loading order, which Lanes reads back once the pictures come.";
pub const EXPLANATION_QPCR: &str = "Before the plates: say what you will measure, and Sandhill suggests how to lay out the wells, each suggestion with its reason and source. It writes the plate layout, which Your plates reads back once the export comes.";
/// The data step's line while a plan waits.
pub const WAITING_BLOTS: &str = "waiting for the pictures";
pub const WAITING_QPCR: &str = "waiting for the export";

/// The plate's colours for its genes (data colours, never the accent).
const TINTS: [u32; 9] = [
    0x3C5488, 0xF39B7F, 0x00A087, 0xE64B35, 0x4DBBD5, 0x8491B4, 0x91D1C2, 0x7E6148, 0xB09C85,
];

fn blots(a: &DesignAnswers) -> bool {
    a.kind == GuidedKind::WesternBlot
}

fn lanes_label(n: u32) -> &'static str {
    match n {
        10 => "10",
        12 => "12",
        15 => "15",
        _ => "17",
    }
}

fn plate_label(n: u32) -> &'static str {
    if n == 384 { "384 wells" } else { "96 wells" }
}

fn modified_label(on: bool) -> &'static str {
    if on {
        "A modified form (phospho…)"
    } else {
        "As it is"
    }
}

/// The open step's page for a bench plan.
pub fn body(s: &Shown, step: &GuidedStep, d: &DesignGuide, a: &DesignAnswers) -> View {
    let p = gp();
    let made = d.made.is_some() && step.status == GuidedStatus::Done;
    let mut head = column()
        .gap(px(look::GAP_8))
        .test_id("design-page")
        .child(title("Experiment design"))
        .child(prose(if blots(a) {
            EXPLANATION_BLOTS
        } else {
            EXPLANATION_QPCR
        }));
    if let Some(error) = &d.error {
        head = head.child(line(error.clone(), p.err).max_w(|| px(look::reading_measure())));
    }
    let mut results = column().gap(px(look::GAP_8));
    results = results
        .child(samples_section(s, d, a))
        .child(if blots(a) {
            blot_section(&s.wb, a)
        } else {
            genes_section(&s.wb, a)
        })
        .child(suggestions(s, d, a));
    let layout = d.advice.as_ref().and_then(|x| x.layout.as_ref());
    // The PDF is listed only when Quarto made it; the note says why not.
    let pdf = d.made.as_ref().is_some_and(|m| m.pdf.is_some());
    if made && let Some(layout) = layout {
        results = results.child(if blots(a) {
            loading_order(a, layout, pdf)
        } else {
            plate_layout(&s.wb, d, layout, pdf)
        });
    }
    split(s.notes_beside(), head, results, notes(s, a, layout, made))
}

fn samples_section(s: &Shown, d: &DesignGuide, a: &DesignAnswers) -> View {
    let wb = &s.wb;
    let mut section = column().gap(px(look::GAP_6)).child(heading("Your samples"));
    if blots(a) {
        section = section.child(question(
            "Samples",
            choices(
                wb,
                "samples",
                &[DesignSamples::Cells, DesignSamples::Tissue],
                a.samples,
                DesignSamples::label,
                |a, v| a.samples = Some(v),
            ),
        ));
    }
    section = section
        .child(question("Organism", organism_question(wb, d, a, "")))
        .child(question("Groups", groups_table(s, d, a)));
    if let Some(plan) = &a.blot {
        let wb = wb.clone();
        // The tick, then its line, which wraps beside it.
        section = section.child(question(
            "",
            row()
                .gap(px(look::GAP_6))
                .items_start()
                .child(
                    tick(
                        Some(plan.own_experiments),
                        true,
                        "Each sample from its own experiment",
                        move |on| {
                            wb.design_change(|a| {
                                a.blot.get_or_insert_with(Default::default).own_experiments = on
                            })
                        },
                    )
                    .test_id("design-own-experiments"),
                )
                .child(
                    line(
                        "Each sample from its own experiment: cells grown and treated on another day",
                        gp().text,
                    )
                    .flex_1()
                    .min_w(px(0.0)),
                ),
        ));
    }
    section
}

/// A typed answer: kept on Return and when the field is left.
pub(super) fn typed(
    wb: &Workbench,
    value: Signal<String>,
    placeholder: &str,
    width: f32,
    id: &str,
    keep: fn(&Workbench),
) -> View {
    let (submit, blur) = (wb.clone(), wb.clone());
    view().child(
        field(value, placeholder)
            .w(px(width))
            .on_submit(move |_: &str| keep(&submit))
            .on_blur(move || keep(&blur))
            .test_id(id),
    )
}

fn blot_section(wb: &Workbench, a: &DesignAnswers) -> View {
    let p = gp();
    let plan = a.blot.clone().unwrap_or_default();
    let protein = row()
        .gap(px(look::GAP_8))
        .child(typed(
            wb,
            wb.guide.design_protein,
            "PSA",
            160.0,
            "design-protein",
            Workbench::design_protein_done,
        ))
        .child(choices(
            wb,
            "modified",
            &[false, true],
            Some(plan.modified),
            modified_label,
            |a, v| a.blot.get_or_insert_with(Default::default).modified = v,
        ));
    let imager = choices(
        wb,
        "imager",
        &BlotImager::ALL,
        plan.imager,
        BlotImager::label,
        |a, v| a.blot.get_or_insert_with(Default::default).imager = Some(v),
    );
    let imager = if plan.imager == Some(BlotImager::Fluorescence) {
        imager.child(
            line(
                "A LI-COR Odyssey or a Typhoon: two colours at once.",
                p.muted,
            )
            .pl(px(look::GAP_6)),
        )
    } else {
        imager
    };
    let series = {
        let wb = wb.clone();
        pills()
            .gap(px(look::GAP_6))
            .child(
                tick(
                    Some(plan.series),
                    true,
                    "A dilution series on the gel",
                    move |on| {
                        wb.design_change(|a| {
                            a.blot.get_or_insert_with(Default::default).series = on
                        })
                    },
                )
                .test_id("design-series"),
            )
            .child(t("A dilution series on the gel".to_string()))
    };
    column()
        .gap(px(look::GAP_6))
        .child(heading("The protein and the blot"))
        .child(question("Protein", protein))
        .child(question("Imager", imager))
        .child(question(
            "Loading control",
            choices(
                wb,
                "control",
                &BlotControl::ALL,
                plan.control,
                BlotControl::label,
                |a, v| a.blot.get_or_insert_with(Default::default).control = Some(v),
            ),
        ))
        .child(question(
            "Lanes on a gel",
            choices(
                wb,
                "lanes",
                &sandhill_proto::GEL_LANES,
                plan.lanes,
                lanes_label,
                |a, v| a.blot.get_or_insert_with(Default::default).lanes = Some(v),
            ),
        ))
        .child(question("", series))
}

fn genes_section(wb: &Workbench, a: &DesignAnswers) -> View {
    let p = gp();
    let plan = a.qpcr.clone().unwrap_or_default();
    column()
        .gap(px(look::GAP_6))
        .child(heading("The genes and the plates"))
        .child(question(
            "Genes of interest",
            typed(
                wb,
                wb.guide.design_genes,
                "KLK3, TMPRSS2, FKBP5",
                280.0,
                "design-genes",
                Workbench::design_genes_done,
            ),
        ))
        .child(question(
            "Reference genes",
            row()
                .gap(px(look::GAP_8))
                .child(typed(
                    wb,
                    wb.guide.design_references,
                    "GAPDH, HPRT1, TBP",
                    280.0,
                    "design-references",
                    Workbench::design_references_done,
                ))
                .child(line(
                    "Two or three; Reference genes checks them on these samples.",
                    p.muted,
                )),
        ))
        .child(question(
            "Plate",
            choices(
                wb,
                "plate",
                &[96u32, 384],
                plan.plate,
                plate_label,
                |a, v| a.qpcr.get_or_insert_with(Default::default).plate = Some(v),
            ),
        ))
        .child(question(
            "Chemistry",
            choices(
                wb,
                "chemistry",
                &QpcrChemistry::ALL,
                plan.chemistry,
                QpcrChemistry::label,
                |a, v| a.qpcr.get_or_insert_with(Default::default).chemistry = Some(v),
            ),
        ))
        .child(question(
            "Efficiency",
            choices(
                wb,
                "efficiency",
                &QpcrPlanEfficiency::ALL,
                plan.efficiency,
                QpcrPlanEfficiency::label,
                |a, v| a.qpcr.get_or_insert_with(Default::default).efficiency = Some(v),
            ),
        ))
}

/// "written", beside a heading.
pub(super) fn written(name: &str) -> View {
    let p = gp();
    row().gap(px(look::GAP_6)).child(heading(name)).child(
        view()
            .px(px(look::GAP_4))
            .rounded(px(look::CONTROL_RADIUS))
            .bg(p.ink(look::ROW_HOVER))
            .child(t("written".to_string()).font_weight(FontWeight::SEMIBOLD)),
    )
}

pub(super) fn files(list: &[(&str, &str)], pdf: bool) -> View {
    let p = gp();
    let mut out = column().gap(px(look::GAP_2)).test_id("design-files");
    for (file, what) in list.iter().filter(|(f, _)| pdf || !f.ends_with(".pdf")) {
        out = out.child(
            row()
                .gap(px(look::GAP_8))
                .child(icon("table", look::icon_small, p.muted))
                .child(bold(file.to_string()))
                .child(line(what.to_string(), p.muted)),
        );
    }
    out
}

/// Each gel as a strip of lanes: lane, what it holds, sample and load;
/// the series shaded.
fn loading_order(a: &DesignAnswers, layout: &BenchLayout, pdf: bool) -> View {
    let p = gp();
    let mut section = column()
        .gap(px(look::GAP_6))
        .test_id("design-loading-order")
        .child(written("The loading order"));
    for gel in 1..=layout.gels() {
        section = section.child(prose(if layout.gels() == 1 {
            "Gel 1, from the left with the wells at the top, as you load it. Lanes reads it back when the pictures come.".to_string()
        } else {
            format!("Gel {gel}, from the left with the wells at the top, as you load it.")
        }));
        let lanes: Vec<_> = layout.lanes.iter().filter(|l| l.gel == gel).collect();
        let cell = |text: String, shaded: bool| {
            let mut c = view()
                .flex_1()
                .min_w(px(0.0))
                .items_center()
                .py(px(look::GAP_2))
                .child(
                    t(text)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail),
                );
            if shaded {
                c = c.bg(p.ink(look::ROW_HOVER));
            }
            c
        };
        let mut strip = copies(view())
            .gap(px(0.0))
            .border(px(look::HAIRLINE))
            .border_color(p.line)
            .rounded(px(look::CONTROL_RADIUS))
            .overflow_hidden()
            .max_w(px(860.0));
        for (label, value) in [("Lane", 0usize), ("Holds", 1), ("Sample", 2), ("Load", 3)] {
            let mut r = view().flex_row().child(
                view()
                    .w(px(80.0))
                    .flex_none()
                    .pl(px(look::GAP_6))
                    .py(px(look::GAP_2))
                    .child(line(label.to_string(), p.muted)),
            );
            for l in &lanes {
                let shaded = l.holds == PlannedHolds::Series;
                let text = match value {
                    0 => l.lane.to_string(),
                    1 => l.holds.label().to_string(),
                    2 if l.holds == PlannedHolds::Marker => "Ladder".into(),
                    2 => l.sample.clone(),
                    _ => l.load_ug.map_or_else(
                        || {
                            if l.holds == PlannedHolds::Marker {
                                "5 µl".into()
                            } else {
                                "–".into()
                            }
                        },
                        |u| format!("{u} µg"),
                    ),
                };
                r = r.child(cell(text, shaded));
            }
            strip = strip.child(r);
        }
        section = section.child(strip.test_id(&format!("design-gel-{gel}")));
    }
    if a.blot.as_ref().is_some_and(|b| b.series) {
        section = section.child(line(
            format!(
                "Shaded: the dilution series, one pooled lysate made from equal parts of the {} samples.",
                a.total_samples()
            ),
            p.muted,
        ));
    }
    section.child(files(
        &[
            (
                LOADING_ORDER_PDF,
                "to print: each gel, its lanes, the loads, and a line for each antibody’s lot",
            ),
            (
                LOADING_ORDER,
                "lane, what it holds, sample, group, experiment and load: what Lanes reads back",
            ),
            (
                BENCH_SAMPLES,
                "the samples, groups and experiments, for Your samples",
            ),
        ],
        pdf,
    ))
}

/// The plates as pills over the one shown: each well's sample, its gene
/// by colour, the blanks named.
fn plate_layout(wb: &Workbench, d: &DesignGuide, layout: &BenchLayout, pdf: bool) -> View {
    let p = gp();
    let shown = d.plate.min(layout.plates.len().saturating_sub(1));
    let mut chooser = row().gap(px(look::GAP_2));
    for (ix, plate) in layout.plates.iter().enumerate() {
        let label = if plate.efficiency {
            format!("Plate {} · efficiency", plate.plate)
        } else {
            format!("Plate {} · {}", plate.plate, plate.targets.join(", "))
        };
        let wb = wb.clone();
        chooser = chooser.child(
            pill(&label, ix == shown, move || {
                wb.guide.design.update(|d| d.plate = ix)
            })
            .test_id(&format!("design-plate-{}", ix + 1)),
        );
    }
    let mut section = column()
        .gap(px(look::GAP_6))
        .test_id("design-plate-layout")
        .child(written("The plate layout"))
        .child(chooser);
    if let Some(plate) = layout.plates.get(shown) {
        let (rows, cols) = plate_shape(plate.size);
        let big = plate.size == 384;
        let (w, h) = if big { (1.5, 1.05) } else { (2.35, 1.35) };
        let mut grid = view().gap(px(look::GAP_2)).test_id("design-plate");
        let mut header = view()
            .flex_row()
            .gap(px(look::GAP_2))
            .child(view().w(px(18.0)));
        for c in 1..=cols {
            header = header.child(
                view()
                    .w(move || px(look::row() * w))
                    .items_center()
                    .child(t(c.to_string()).text_color(p.muted)),
            );
        }
        grid = grid.child(header);
        for r in 0..rows {
            let letter = char::from(b'A' + r as u8);
            let mut line_view = view().flex_row().gap(px(look::GAP_2)).child(
                view()
                    .w(px(18.0))
                    .justify_center()
                    .child(t(letter.to_string()).text_color(p.muted)),
            );
            for c in 1..=cols {
                let name = format!("{letter}{c}");
                let well = layout
                    .wells
                    .iter()
                    .find(|w| w.plate == plate.plate && w.well == name);
                let mut cell = view()
                    .w(move || px(look::row() * w))
                    .h(move || px(look::row() * h))
                    .flex_none()
                    .rounded(px(look::CONTROL_RADIUS))
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .border(px(look::HAIRLINE))
                    .border_color(p.line);
                match well {
                    Some(well) => {
                        let ix = plate
                            .targets
                            .iter()
                            .position(|t| *t == well.target)
                            .unwrap_or(0);
                        let c = TINTS[ix % TINTS.len()];
                        let blank = matches!(well.holds, QpcrRole::Ntc | QpcrRole::NoRt);
                        cell = cell.bg(look::both_a(
                            c,
                            if blank { 0.10 } else { 0.22 },
                            c,
                            if blank { 0.16 } else { 0.34 },
                        ));
                        let top = match well.holds {
                            QpcrRole::Sample | QpcrRole::Standard => well.sample.clone(),
                            role => role.label().to_string(),
                        };
                        let under = match (well.holds, well.quantity) {
                            (QpcrRole::Standard, Some(q)) => format!("{q}"),
                            _ => well.target.clone(),
                        };
                        cell = cell
                            .child(
                                t(top)
                                    .text_color(p.muted)
                                    .number_of_lines(1)
                                    .text_overflow(nsh_core::EllipsizeMode::Tail),
                            )
                            .child(
                                t(under)
                                    .number_of_lines(1)
                                    .text_overflow(nsh_core::EllipsizeMode::Tail),
                            );
                    }
                    None => cell = cell.bg(p.ink(2.0)),
                }
                line_view = line_view.child(cell);
            }
            grid = grid.child(line_view);
        }
        let mut legend = row().gap(px(look::GAP_8));
        for (ix, target) in plate.targets.iter().enumerate() {
            let c = TINTS[ix % TINTS.len()];
            legend = legend.child(
                row()
                    .gap(px(look::GAP_4))
                    .child(
                        view()
                            .size(px(10.0))
                            .flex_none()
                            .rounded(px(3.0))
                            .bg(look::both_a(c, 0.75, c, 0.8)),
                    )
                    .child(t(target.clone())),
            );
        }
        section = section
            .child(scroll().horizontal().w_full().child(grid))
            .child(legend)
            .child(line(
                "Paler: a blank, NTC (water) or No-RT (RNA never copied into DNA).",
                p.muted,
            ));
    }
    section.child(files(
        &[
            (
                PLATE_LAYOUT_PDF,
                "to print and pipette from: each plate, its wells, and the master mixes to make",
            ),
            (
                PLATE_LAYOUT,
                "plate, well, sample, target and what it holds: what Your plates reads back",
            ),
            (BENCH_SAMPLES, "the samples and groups, for Your samples"),
        ],
        pdf,
    ))
}

fn notes(s: &Shown, a: &DesignAnswers, layout: Option<&BenchLayout>, made: bool) -> View {
    let p = gp();
    let mut checks: Vec<GuidedCheck> = layout.map(|l| l.checks.clone()).unwrap_or_default();
    if made {
        checks.push(GuidedCheck {
            outcome: GuidedOutcome::Pass,
            text: if blots(a) {
                "The loading order is written; change an answer and Make the Loading Order Again."
            } else {
                "The plate layout is written; change an answer and Make the Plate Layout Again."
            }
            .into(),
        });
    }
    let warnings = checks
        .iter()
        .filter(|c| c.outcome != GuidedOutcome::Pass)
        .count();
    let mut notes = column()
        .gap(px(look::GAP_6))
        .test_id("design-notes")
        .child(bold(match warnings {
            0 => "No warnings".to_string(),
            1 => "1 warning".to_string(),
            n => format!("{n} warnings"),
        }));
    for c in &checks {
        notes = notes.child(mark_line(
            match c.outcome {
                GuidedOutcome::Warning => Mark::Warn,
                GuidedOutcome::Fail => Mark::No,
                GuidedOutcome::Pass => Mark::Ok,
            },
            c.text.clone(),
            false,
        ));
    }
    let look_at = match (blots(a), made) {
        (true, false) => {
            "the summary line: it is what the loading order is made from. A dilution series costs five lanes once and tells you, for every later gel with these antibodies, which loads to trust."
        }
        (false, false) => {
            "the summary line: it is what the plate layout is made from. Putting each gene’s samples on one plate costs nothing and saves calibrating between plates later."
        }
        (true, true) => {
            "that the lanes are in the order you will really load them. A lane moved at the bench is easiest to fix here, before the pictures are read."
        }
        (false, true) => {
            "each plate as you will pipette it: each gene’s rows, the blanks below them. A row moved at the bench is easiest to fix here."
        }
    };
    notes = notes.child(look_at_note(look_at));
    let card = if made && s.analysis.waits_for_bench_data() {
        let wb = s.wb.clone();
        let (heading, said, label) = if blots(a) {
            (
                "When the pictures come",
                "Your blots asks for them here. Lanes then names each lane from this order and says where the pictures and the plan differ.",
                "Add the Pictures…",
            )
        } else {
            (
                "When the export comes",
                "Your plates asks for it here. Each well then takes its sample and gene from this layout, and Sandhill says where the export and the plan differ.",
                "Add the Export…",
            )
        };
        card(heading, 300.0)
            .w_full()
            .child(line(said.to_string(), p.muted))
            .child(
                small_button(label, Kind::Plain, true, move || wb.design_add_data())
                    .test_id("design-add-data"),
            )
    } else {
        card("Advice, not orders", 300.0).w_full().child(line(
            "Your lab’s own way comes first: change any answer and the suggestions follow. Every rule names its source, with the day it was checked.".to_string(),
            p.muted,
        ))
    };
    notes.child(card)
}

/// The footer: Make the Loading Order (or the Plate Layout), then Again
/// and Continue once it is made.
pub fn footer(s: &Shown, step: &GuidedStep, d: &DesignGuide, a: &DesignAnswers) -> View {
    let p = gp();
    let wb = s.wb.clone();
    let what = if blots(a) {
        "Loading Order"
    } else {
        "Plate Layout"
    };
    let lower = what.to_lowercase();
    if d.making {
        return footer_bar(None, format!("Making the {lower}…"), Vec::new());
    }
    let fits = d
        .advice
        .as_ref()
        .and_then(|x| x.layout.as_ref())
        .is_none_or(|l| l.fits);
    let ready = a.complete() && !d.saving && fits;
    let make = |label: String, kind: Kind| {
        let wb = wb.clone();
        small_button(&label, kind, ready, move || wb.design_make_sheet())
            .test_id("design-make-sheet")
    };
    if d.made.is_some() && step.status == GuidedStatus::Done {
        let next = wb.clone();
        let line_ = if blots(a) {
            "The loading order is written. Add the pictures when the blot is imaged."
        } else {
            "The plate layout is written. Add the export when the plates have run."
        };
        return footer_bar(
            Some(("step.done", p.ok)),
            line_.into(),
            vec![
                make(format!("Make the {what} Again"), Kind::Plain),
                small_button("Continue", Kind::Primary, !d.saving, move || {
                    next.guided_open_next(GuidedStepId::Design)
                })
                .test_id("guided-continue"),
            ],
        );
    }
    let message = if !a.complete() {
        format!("Answer every question to make the {lower}.")
    } else if !fits {
        "The plan doesn’t fit yet: see the notes.".into()
    } else if d.made.is_some() {
        format!("The answers changed since the {lower} was made: make it again.")
    } else if blots(a) {
        "Make the loading order to print and load the gel from.".into()
    } else {
        "Make the plate layout to print and pipette from.".into()
    };
    let label = if d.made.is_some() {
        format!("Make the {what} Again")
    } else {
        format!("Make the {what}")
    };
    footer_bar(None, message, vec![make(label, Kind::Primary)])
}

/// A plan's data step before the pictures or export: what it waits for,
/// and Add.
pub fn waiting_body(s: &Shown, step: &GuidedStep) -> View {
    let p = gp();
    let blots = s.analysis.kind == GuidedKind::WesternBlot;
    let first = if blots {
        GuidedStepId::Blots
    } else {
        GuidedStepId::Plates
    };
    let mut page = column()
        .gap(px(look::GAP_8))
        .test_id("design-waiting")
        .child(title(step.id.label()));
    page = page.child(prose(match (blots, step.id == first) {
        (true, true) => "Add the imager’s own pictures when the blot is imaged: Sandhill reads them on this Mac, and Lanes names each lane from your loading order.",
        (false, true) => "Add the PCR machine’s exports when the plates have run: Sandhill reads them on this Mac, and each well takes its sample and gene from your plate layout.",
        (true, false) => "This step follows once the pictures are added to Your blots.",
        (false, false) => "This step follows once the export is added to Your plates.",
    }));
    if step.id == first {
        let wb = s.wb.clone();
        page = page.child(
            row().child(
                small_button(
                    if blots {
                        "Add the Pictures…"
                    } else {
                        "Add the Export…"
                    },
                    Kind::Primary,
                    true,
                    move || wb.design_add_data(),
                )
                .test_id("design-add-data"),
            ),
        );
    }
    if let Some(error) = s.wb.guide.design.with(|d| d.error.clone()) {
        page = page.child(line(error, p.err).max_w(|| px(look::reading_measure())));
    }
    page
}

pub fn waiting_footer(s: &Shown) -> View {
    footer_bar(
        None,
        if s.analysis.kind == GuidedKind::WesternBlot {
            "Waiting for the pictures.".into()
        } else {
            "Waiting for the export.".into()
        },
        Vec::new(),
    )
}

impl Workbench {
    /// The protein as typed, kept.
    pub fn design_protein_done(&self) {
        let typed = self.guide.design_protein.get_untracked().trim().to_string();
        let same = self.guide.design.with_untracked(|d| {
            d.answers
                .as_ref()
                .and_then(|a| a.blot.as_ref())
                .is_some_and(|b| b.protein == typed)
        });
        if !same {
            self.design_change(|a| a.blot.get_or_insert_with(Default::default).protein = typed);
        }
    }

    /// The genes of interest as typed, kept.
    pub fn design_genes_done(&self) {
        let typed = gene_list(&self.guide.design_genes.get_untracked());
        let same = self.guide.design.with_untracked(|d| {
            d.answers
                .as_ref()
                .and_then(|a| a.qpcr.as_ref())
                .is_some_and(|q| q.genes == typed)
        });
        if !same {
            self.design_change(|a| a.qpcr.get_or_insert_with(Default::default).genes = typed);
        }
    }

    /// The reference genes as typed, kept.
    pub fn design_references_done(&self) {
        let typed = gene_list(&self.guide.design_references.get_untracked());
        let same = self.guide.design.with_untracked(|d| {
            d.answers
                .as_ref()
                .and_then(|a| a.qpcr.as_ref())
                .is_some_and(|q| q.references == typed)
        });
        if !same {
            self.design_change(|a| a.qpcr.get_or_insert_with(Default::default).references = typed);
        }
    }

    /// Add the Pictures… or Add the Export…: a folder on this Mac, its
    /// files linked into the plan and read; the Guide opens on them.
    pub fn design_add_data(&self) {
        let Some(analysis) = self.guided_analysis() else {
            return;
        };
        if analysis.kind == GuidedKind::WesternBlot {
            self.update_quick(|q| q.step_open = Some(GuidedStepId::Blots));
            self.blots_add_pictures();
            return;
        }
        let picked = crate::checks::pick_paths(
            nsh_core::file_dialog::OpenDialog::folders().button_label("Add"),
        );
        let wb = self.clone();
        self.task(async move {
            if let Ok(Some(paths)) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                wb.design_take_exports(path.to_string_lossy().into_owned());
            }
        });
    }

    fn design_take_exports(&self, folder: String) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let wb = self.clone();
        self.task(async move {
            let added = daemon
                .call::<sandhill_proto::GuidedQpcr>(sandhill_proto::Call::AddQpcrExports {
                    project: project.clone(),
                    folder,
                })
                .await;
            if wb.project_path().as_deref() != Some(project.as_str()) {
                return;
            }
            match added {
                Ok(_) => {
                    wb.guide.design.update(|d| d.error = None);
                    wb.design_reread_open(&daemon, &project, GuidedStepId::Plates)
                        .await;
                }
                Err(err) => wb
                    .guide
                    .design
                    .update(|d| d.error = Some(format!("{err:#}"))),
            }
        });
    }
}
