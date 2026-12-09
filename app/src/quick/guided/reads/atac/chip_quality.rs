//! ChIP-seq's Read quality (`docs/design/chip-cut-plan.md`, section 9;
//! drawn as `quality-ctcf` and `quality-k27` in
//! `docs/design/ui/chip-cut/phase1-drawings.html`, approved on 2026-12-08):
//! enough reads, few copies, and signal that stands out of the control's,
//! against ENCODE's marks, with the controls in their own part. The
//! background program writes the checks; this page draws them.

use std::collections::BTreeMap;

use nsh_core::prelude::*;
use sandhill_proto::{AtacQualitySample, ChipTarget, GuidedOutcome, PipelineStage};

use super::{figures, quality::Page};
use crate::look;
use crate::quick::guided::count;
use crate::quick::guided::reads::{
    pipeline::{
        Asking,
        view::{PipelineActions, ask_row},
        words::{curly, listed},
    },
    view::{
        act, cell, cell_text, footer_bar, mark_line, muted, numeric_cell, numeric_column_width,
        scrolling_table, table_box, table_row, title,
    },
};
use crate::quick::guided::view::{beside_notes, column, look_at_note, prose, row, t, text_tile};
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

const EXPLANATION: &str = "How good each library is, before its peaks are trusted: enough reads, few copies, and signal that stands out of the control’s.";
/// Phase 1 ends at Read quality (Juanjose, 2026-12-08, Q1012).
pub(crate) const LAST_FOR_NOW: &str = "Read quality is the last step for now.";
const WAITING: &str = "Read quality opens once the peaks are found.";
const METHODS: [&str; 3] = [
    "NSC and RSC come from the strand cross-correlation: ENCODE’s guidelines flag NSC under 1.05 and RSC under 0.8.",
    "Not duplicates stands in for ENCODE’s library complexity (NRF): above 0.9 is ideal, 0.8 to 0.9 compliant, 0.5 to 0.8 acceptable.",
    "Reads in peaks counts each read once across the antibody’s merged peaks.",
];

fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    Some((values[(values.len() - 1) / 2] + values[values.len() / 2]) / 2.)
}

fn look_at(target: ChipTarget) -> &'static str {
    match target {
        ChipTarget::BroadMark => {
            "in the fingerprint, a wide mark bends away from its control less than a transcription factor does, but it should still bend. The cross-correlation of a wide mark is nearly flat; that is no fault. Two replicates of one cell line should have peaks of about the same number."
        }
        _ => {
            "in the fingerprint, an antibody’s line should bend away from its control’s: the more it bends, the more of its reads sit in few places. In the cross-correlation, the hill at the fragment length should stand above the one at the read length. Replicates of one group should look alike."
        }
    }
}

/// "Every sample is single-end: fragment sizes can’t be measured, and
/// nf-core stretches each read to 200 bases for the tracks."
fn single_end_note(samples: &[AtacQualitySample]) -> Option<String> {
    let (controls, sampled): (Vec<_>, Vec<_>) = samples.iter().partition(|s| s.control.is_some());
    if sampled.iter().any(|s| s.paired) {
        return None;
    }
    let paired: Vec<String> = controls
        .iter()
        .filter(|s| s.paired)
        .map(|s| s.sample.clone())
        .collect();
    if paired.is_empty() {
        return Some("Every sample is single-end: fragment sizes can’t be measured, and nf-core stretches each read to 200 bases for the tracks.".into());
    }
    Some(format!(
        "Every sample is single-end, and {} {} paired-end: the samples’ fragment sizes can’t be measured, and nf-core stretches each single-end read to 200 bases for the tracks.",
        listed(&paired),
        if paired.len() == 1 { "is" } else { "are" }
    ))
}

pub(crate) fn body(
    page: &Page,
    target: ChipTarget,
    pipeline: &PipelineActions,
    wb: &Workbench,
) -> View {
    let p = gp();
    let mut body = column()
        .test_id("chip-quality")
        .child(title("Read quality"))
        .child(prose(EXPLANATION));
    let Some(report) = page.report else {
        return body.child(muted(page.error.unwrap_or(WAITING)));
    };
    let state = page.pipeline.state.as_ref();
    let samples: Vec<&AtacQualitySample> = report
        .samples
        .iter()
        .filter(|s| s.control.is_none())
        .collect();
    let usable = median(
        samples
            .iter()
            .filter_map(|s| s.usable_fragments)
            .map(|n| n as f64 / 1_000_000.)
            .collect(),
    );
    let in_peaks = median(samples.iter().filter_map(|s| s.frip).collect());
    let warnings = report
        .checks
        .iter()
        .filter(|check| check.outcome != GuidedOutcome::Pass)
        .count();
    let tiles = row()
        .gap(px(look::GAP_6))
        .child(text_tile(
            "Median usable reads",
            usable.map_or_else(|| "—".into(), |v| format!("{v:.1} M")),
            p.text,
        ))
        .child(text_tile(
            "Median reads in peaks",
            in_peaks.map_or_else(|| "—".into(), |v| format!("{:.1}%", v * 100.)),
            p.text,
        ))
        .child(text_tile(
            if warnings == 1 { "Warning" } else { "Warnings" },
            warnings.to_string(),
            if warnings > 0 { p.warn } else { p.text },
        ));
    let groups = page
        .samples
        .iter()
        .map(|sample| {
            (
                sample.assignment.sample.as_str(),
                sample.assignment.group.as_str(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let results = column().child(tiles).child(figures::chip_grid(
        &report.samples,
        &groups,
        target == ChipTarget::BroadMark,
    ));
    let mut notes = column().gap(px(look::GAP_6));
    for check in &report.checks {
        notes = notes.child(mark_line(check.outcome, check.text.clone(), true));
    }
    for note in &report.advisories {
        notes = notes.child(muted(note.clone()));
    }
    if let Some(state) =
        state.filter(|state| state.stage == PipelineStage::Done && state.counts.is_some())
    {
        let can_leave_out =
            |name: &str| state.assignment_samples.iter().any(|sample| sample == name);
        if let Some(Asking::LeaveOut(sample)) = &page.pipeline.asking
            && can_leave_out(sample)
            && report.warned_samples().any(|name| name == sample)
        {
            notes = notes.child(ask_row(
                format!("Leave out {sample}?"),
                "Its column leaves the peak counts. The peaks stay as found.".into(),
                "Leave Out",
                true,
                pipeline,
                &pipeline.leave_out,
            ));
        } else if state.assignment_samples.len() > 1 && report.warned_samples().any(can_leave_out) {
            notes = notes.child(
                row().child(
                    small_button(
                        "Leave Out a Sample…",
                        Kind::Plain,
                        !page.pipeline.sending,
                        act(&pipeline.pick_leave_out),
                    )
                    .test_id("chip-leave-out"),
                ),
            );
        }
        for left in &state.left_out {
            notes = notes.child(muted(format!("{} · {}", left.sample, curly(&left.reason))));
        }
    }
    if let Some(error) = &page.pipeline.action_error {
        notes = notes.child(mark_line(GuidedOutcome::Fail, error.clone(), true));
    }
    notes = notes.child(look_at_note(look_at(target).to_owned()));
    body = body.child(t(report.sentence.clone()));
    body = beside_notes(page.wide, body, results, notes);
    if let Some(note) = single_end_note(&report.samples) {
        body = body.child(line(note, p.muted).test_id("chip-single-end-note"));
    }
    body = body.child(table(&report.samples));
    let multiqc = report.multiqc_report.clone();
    let open = wb.clone();
    body = body.child(
        row()
            .child(
                small_button(
                    "Open MultiQC’s Report",
                    Kind::Plain,
                    multiqc.is_some(),
                    move || {
                        if let Some(path) = &multiqc {
                            open.guide_show_html_named(path, "multiqc_report.html");
                        }
                    },
                )
                .test_id("chip-open-multiqc"),
            )
            .child(line(
                "Every tool’s measurements and figures, in the Viewer.",
                p.muted,
            )),
    );
    if wb.signal_possible() {
        let show = wb.clone();
        let button = small_button("Show the Signal", Kind::Plain, true, move || {
            show.show_signal(None)
        });
        body = body.child(row().child(button.test_id("chip-show-signal")).child(line(
            "Each group’s signal along the genome, with its controls in grey, in a tab beside the Guide.",
            p.muted,
        )));
    }
    for method in METHODS {
        body = body.child(muted(method));
    }
    if let Some(first) = page
        .samples
        .iter()
        .find(|s| s.pipeline_sample() != s.assignment.sample)
    {
        body = body.child(muted(format!(
            "MultiQC names the samples as nf-core does: {} is {}.",
            first.pipeline_sample(),
            first.assignment.sample,
        )));
    }
    for note in &report.notes {
        body = body.child(muted(note.clone()));
    }
    body
}

pub(crate) fn footer(page: &Page) -> View {
    let p = gp();
    let state = page.pipeline.state.as_ref();
    if state.is_some_and(|s| s.stage == PipelineStage::Done) {
        return footer_bar(Some(("step.done", p.ok)), LAST_FOR_NOW.into(), vec![]);
    }
    if page.report.is_some() {
        return footer_bar(
            Some(("warning", p.warn)),
            "The pipeline stopped before finding peaks in every sample.".into(),
            vec![],
        );
    }
    footer_bar(None, "Waiting for Find the peaks.".into(), vec![])
}

const HEADINGS: [&str; 9] = [
    "Reads",
    "Read length",
    "Aligned",
    "Usable reads",
    "Not duplicates",
    "Reads in peaks",
    "NSC",
    "RSC",
    "Peaks",
];

fn measurements(sample: &AtacQualitySample) -> [Option<String>; 9] {
    let millions = |n: u64| format!("{:.1} M", n as f64 / 1_000_000.);
    let control = sample.control.is_some();
    let dash = |v: Option<String>| if control { Some("–".into()) } else { v };
    [
        sample.reads.map(millions),
        sample.read_length.map(|n| {
            if sample.paired {
                format!("2×{n}")
            } else {
                n.to_string()
            }
        }),
        sample.alignment.map(|n| format!("{:.1}%", n * 100.)),
        sample.usable_fragments.map(millions),
        sample.not_duplicates.map(|n| format!("{n:.2}")),
        dash(sample.frip.map(|n| format!("{:.1}%", n * 100.))),
        sample.nsc.map(|n| format!("{n:.2}")),
        sample.rsc.map(|n| format!("{n:.2}")),
        dash(sample.peaks.map(count)),
    ]
}

fn table(samples: &[AtacQualitySample]) -> View {
    let p = gp();
    let values: Vec<_> = samples.iter().map(measurements).collect();
    let widths: [_; 9] = std::array::from_fn(|i| {
        numeric_column_width(
            HEADINGS[i],
            values.iter().filter_map(|row| row[i].as_deref()),
        )
    });
    let sample_width = look::dense_row() * 4.6;
    let mut header = table_row(true, false)
        .test_id("chip-quality-headings")
        .child(cell(sample_width).child(cell_text("Sample").font_weight(FontWeight::SEMIBOLD)));
    for (heading, width) in HEADINGS.into_iter().zip(widths) {
        header = header.child(numeric_cell(
            width,
            cell_text(heading).font_weight(FontWeight::SEMIBOLD),
        ));
    }
    let mut table = table_box().test_id("chip-quality-table").child(header);
    let mut drawn_controls = false;
    let mut odd = false;
    // The samples first, then the controls under their own heading.
    let mut order: Vec<_> = samples.iter().zip(values).enumerate().collect();
    order.sort_by_key(|(_, (s, _))| s.control.is_some());
    for (i, (sample, values)) in order {
        if let Some(kind) = sample.control.filter(|_| !drawn_controls) {
            drawn_controls = true;
            odd = false;
            let word = match kind {
                sandhill_proto::ChipControlKind::InputDna => {
                    "Input DNA has no peaks of its own; its numbers show the background."
                }
                sandhill_proto::ChipControlKind::Igg => {
                    "IgG has no peaks of its own; its numbers show the background."
                }
            };
            table = table.child(
                table_row(true, false)
                    .test_id("chip-quality-controls")
                    .child(
                        row()
                            .gap(px(look::GAP_8))
                            .child(cell_text("Controls").font_weight(FontWeight::SEMIBOLD))
                            .child(cell_text(word).text_color(p.muted)),
                    ),
            );
        }
        let mut drawn = table_row(false, odd)
            .test_id(&format!("chip-quality-row-{i}"))
            .child(cell(sample_width).child(cell_text(sample.sample.clone())));
        odd = !odd;
        for (ix, (value, width)) in values.into_iter().zip(widths).enumerate() {
            let low_depth = ix == 3
                && sample.control.is_none()
                && sample.usable_fragments.is_some_and(|n| n < 10_000_000);
            let color = if value.is_none() || value.as_deref() == Some("–") {
                p.faint
            } else if low_depth {
                p.err
            } else {
                p.text
            };
            drawn = drawn.child(numeric_cell(
                width,
                cell_text(value.unwrap_or_else(|| "—".into()))
                    .text_color(color)
                    .tabular_nums(),
            ));
        }
        table = table.child(drawn);
    }
    scrolling_table(table, sample_width + widths.iter().sum::<f32>())
}
