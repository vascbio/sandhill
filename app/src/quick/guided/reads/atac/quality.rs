//! ATAC Read quality: measurements, ENCODE marks and the two Viewer reports.

use std::collections::BTreeMap;

use nsh_core::prelude::*;
use sandhill_proto::{
    AtacQuality, AtacQualitySample, AtacSample, GuidedOutcome, PipelineRunState, PipelineStage,
    ReadsOrganism,
};

use super::{ONE_SAMPLE, figures};
use crate::look;
use crate::quick::guided::count;
use crate::quick::guided::reads::{
    pipeline::{
        Asking, PipelineGuide,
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

/// The footer once the peaks are found and counted (Juanjose, 2026-12-06:
/// phase 2's steps follow Read quality).
pub(crate) const READY: &str = "Ready to continue";
const WAITING: &str = "Read quality opens once the peaks are found.";
const EXPLANATION: &str = "How good each sample’s library is, from the measurements nf-core’s tools made, against ENCODE’s marks for ATAC-seq.";
const TSS_METHOD: &str = "TSS enrichment follows ENCODE’s ATAC-seq pipeline v1.8.0 and uses filtered, deduplicated alignments.";

pub(crate) struct Page<'a> {
    pub report: Option<&'a AtacQuality>,
    pub pipeline: &'a PipelineGuide,
    pub samples: &'a [AtacSample],
    pub wide: bool,
    pub organism: ReadsOrganism,
    pub error: Option<&'a str>,
}

fn finished_without_consensus(state: Option<&PipelineRunState>) -> bool {
    state.is_some_and(|s| s.stage == PipelineStage::Done && s.counts.is_none())
}

pub(crate) fn later_needs_samples(state: &PipelineRunState) -> bool {
    state.stage == PipelineStage::Done
        && (state.counts.is_none() || state.assignment_samples.len() == 1)
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    Some((values[(values.len() - 1) / 2] + values[values.len() / 2]) / 2.)
}

pub(crate) fn rail(quality: &AtacQuality) -> Option<String> {
    let names = quality
        .warned_samples()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let count = quality
        .checks
        .iter()
        .filter(|check| check.outcome != GuidedOutcome::Pass)
        .count();
    (count > 0 && !names.is_empty()).then(|| {
        format!(
            "{count} {}: {}",
            if count == 1 { "warning" } else { "warnings" },
            listed(&names)
        )
    })
}

pub(crate) fn body(page: &Page, pipeline: &PipelineActions, wb: &Workbench) -> View {
    let p = gp();
    let mut body = column()
        .test_id("atac-quality")
        .child(title("Read quality"))
        .child(prose(EXPLANATION));
    let Some(report) = page.report else {
        return body.child(muted(page.error.unwrap_or(WAITING)));
    };
    let state = page.pipeline.state.as_ref();
    let one = finished_without_consensus(state);
    let median_fragments = median(
        report
            .samples
            .iter()
            .filter_map(|sample| sample.usable_fragments)
            .map(|n| n as f64 / 1_000_000.)
            .collect(),
    );
    let median_tss = median(
        report
            .samples
            .iter()
            .filter_map(|sample| sample.tss_enrichment)
            .collect(),
    );
    let warnings = report
        .checks
        .iter()
        .filter(|check| check.outcome != GuidedOutcome::Pass)
        .count();
    let single_end = report.samples.iter().all(|sample| !sample.paired);
    let tiles = row()
        .gap(px(look::GAP_6))
        .child(text_tile(
            if single_end {
                "Median usable reads"
            } else {
                "Median usable fragments"
            },
            median_fragments.map_or_else(|| "—".into(), |v| format!("{v:.1} M")),
            p.text,
        ))
        .child(text_tile(
            "Median TSS enrichment",
            median_tss.map_or_else(|| "—".into(), |v| format!("{v:.1}")),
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
    let results = column()
        .child(tiles)
        .child(figures::grid(&report.samples, &groups, !one));
    let mut notes = column()
        .gap(px(look::GAP_6))
        .max_w(px(super::super::view::READS_NOTE_WIDTH));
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
                "Its column leaves the region counts. The regions stay as found.".into(),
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
                    .test_id("atac-leave-out"),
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
    let tss = match page.organism {
        ReadsOrganism::Human => ", above 7 for human (under 5 is concerning)",
        ReadsOrganism::Mouse => ", above 15 for mouse (under 10 is concerning)",
        _ => "",
    };
    notes = notes.child(look_at_note(format!(
        "usable fragments, ENCODE’s 25 million per replicate (fewer than 10 million is a warning); TSS enrichment, the signal at gene starts against their surroundings{tss}; FRiP, the share of fragments in the consensus regions, above 30% (under 20% is a warning); both fragment-size features, open DNA under 100 bases and one nucleosome around 200; nonduplicates above 90%. Mitochondrial reads are never a warning by themselves: their cost shows in usable fragments."
    )));
    body = body.child(t(report.sentence.clone()).max_w(|| px(look::reading_measure())));
    if one {
        body = body.child(mark_line(GuidedOutcome::Warning, ONE_SAMPLE, true));
    }
    body = beside_notes(page.wide, body, results, notes);
    // A plan that asked for paired-end reads adds so to the line
    // (`docs/design/done/experiment-design-plan.md`, section 6).
    let planned_paired = wb.guided_analysis().is_some_and(|analysis| {
        analysis.design.is_some_and(|design| {
            design
                .suggestions
                .iter()
                .any(|s| s.setting == "layout" && s.paired == Some(true))
        })
    });
    if let Some(detail) = single_end_note(&report.samples, planned_paired) {
        body = body.child(
            line(detail, p.muted)
                .max_w(|| px(look::reading_measure()))
                .test_id("atac-single-end-note"),
        );
    }
    body = body.child(table(&report.samples)).child(muted(TSS_METHOD));
    for (title, detail, path, name, id) in [
        (
            "Open MultiQC’s Report",
            "Every tool’s measurements and figures, in the Viewer.",
            &report.multiqc_report,
            "multiqc_report.html",
            "atac-open-multiqc",
        ),
        (
            "Open ataqv’s Report",
            "ATAC-seq’s own: fragment sizes, gene starts and chromosomes, sample by sample.",
            &report.ataqv_report,
            "ataqv · index.html",
            "atac-open-ataqv",
        ),
    ] {
        let wb = wb.clone();
        let path = path.clone();
        let button = small_button(title, Kind::Plain, path.is_some(), move || {
            if let Some(path) = &path {
                wb.guide_show_html_named(path, name);
            }
        });
        body = body.child(row().child(button.test_id(id)).child(line(detail, p.muted)));
    }
    // The Signal tab, in place of Open in IGV (Juanjose, 2026-12-07,
    // `docs/design/done/genome-browser-plan.md`, question GB2).
    if wb.signal_possible() {
        let show = wb.clone();
        let button = small_button("Show the Signal", Kind::Plain, true, move || {
            show.show_signal(None)
        });
        body = body.child(row().child(button.test_id("atac-show-signal")).child(line(
            "Each group’s signal along the genome, in a tab beside the Guide.",
            p.muted,
        )));
    }
    if let Some(first) = page
        .samples
        .iter()
        .find(|s| s.pipeline_sample() != s.assignment.sample)
    {
        body = body.child(muted(format!(
            "Both reports name the samples as nf-core does: {} is {}. MultiQC’s FRiP is nf-core’s own count, once per peak a read touches, so it can be higher than the table’s.",
            first.pipeline_sample(), first.assignment.sample,
        )));
    }
    for note in &report.notes {
        body = body.child(muted(note.clone()));
    }
    body
}

pub(crate) fn footer(page: &Page, next: View) -> View {
    let p = gp();
    let state = page.pipeline.state.as_ref();
    let (mark, message) = if state.is_some_and(later_needs_samples) {
        (
            Some(("warning", p.warn)),
            "The steps after Read quality need two or more samples with peaks.",
        )
    } else if state.is_some_and(|s| s.stage == PipelineStage::Done) {
        return footer_bar(Some(("step.done", p.ok)), READY.into(), vec![next]);
    } else if page.report.is_some() {
        (
            Some(("warning", p.warn)),
            "The pipeline stopped before finding peaks in every sample.",
        )
    } else {
        (None, "Waiting for Find the peaks.")
    };
    footer_bar(mark, message.into(), vec![])
}

fn single_end_note(samples: &[AtacQualitySample], planned_paired: bool) -> Option<String> {
    let single: Vec<_> = samples.iter().filter(|s| !s.paired).collect();
    if single.is_empty() {
        return None;
    }
    let all = single.len() == samples.len();
    let mut lead = if all {
        "Every sample is single-end".into()
    } else {
        let names = single.iter().map(|s| s.sample.clone()).collect::<Vec<_>>();
        format!(
            "{} {} single-end",
            listed(&names),
            if names.len() == 1 { "is" } else { "are" }
        )
    };
    if planned_paired {
        lead.push_str(", though the plan asked for paired-end");
    }
    let mut missing = Vec::new();
    if single.iter().any(|s| s.mitochondrial.is_none()) {
        missing.push("mitochondrial share".into());
    }
    if single.iter().any(|s| s.duplicate_autosomal.is_none()) {
        missing.push("nonduplicates".into());
    }
    let ataqv = if missing.is_empty() {
        String::new()
    } else {
        format!(
            " Where ataqv has no measurement for {}, the table shows —.",
            listed(&missing)
        )
    };
    let plot = if all {
        ""
    } else {
        " The fragment-size figure draws paired-end samples only."
    };
    Some(format!(
        "{lead}: with one end of each fragment there are no fragment sizes.{ataqv}{plot}"
    ))
}

pub(super) fn table(samples: &[AtacQualitySample]) -> View {
    let p = gp();
    let headings = [
        "Read pairs",
        "Aligned",
        "Usable fragments",
        "Mitochondrial",
        "Nonduplicate",
        "TSS enrichment",
        "FRiP",
        "Peaks",
    ];
    let values: Vec<_> = samples.iter().map(measurements).collect();
    let widths: [_; 8] = std::array::from_fn(|i| {
        numeric_column_width(
            headings[i],
            values.iter().filter_map(|row| row[i].as_deref()),
        )
    });
    let sample_width = look::dense_row() * 3.8;
    let mut header = table_row(true, false)
        .test_id("atac-quality-headings")
        .child(cell(sample_width).child(cell_text("Sample").font_weight(FontWeight::SEMIBOLD)));
    for (heading, width) in headings.into_iter().zip(widths) {
        header = header.child(numeric_cell(
            width,
            cell_text(heading).font_weight(FontWeight::SEMIBOLD),
        ));
    }
    let mut table = table_box().test_id("atac-quality-table").child(header);
    for (i, (sample, values)) in samples.iter().zip(values).enumerate() {
        let mut row = table_row(false, i % 2 == 1)
            .test_id(&format!("atac-quality-row-{i}"))
            .child(cell(sample_width).child(
                // Cut in the middle: replicates differ at their ends.
                cell_text(sample.sample.clone()).text_overflow(nsh_core::EllipsizeMode::Middle),
            ));
        for (ix, (value, width)) in values.into_iter().zip(widths).enumerate() {
            let color = if value.is_none() {
                p.faint
            } else if ix == 2 && sample.usable_fragments.is_some_and(|n| n < 10_000_000) {
                p.err
            } else {
                p.text
            };
            row = row.child(numeric_cell(
                width,
                cell_text(value.unwrap_or_else(|| "—".into()))
                    .text_color(color)
                    .tabular_nums(),
            ));
        }
        table = table.child(row);
    }
    scrolling_table(table, sample_width + widths.iter().sum::<f32>())
}

fn measurements(sample: &AtacQualitySample) -> [Option<String>; 8] {
    let numeric = |n: u64| {
        let suffix = if sample.paired { "" } else { " reads" };
        format!("{:.1} M{suffix}", n as f64 / 1_000_000.)
    };
    let percent = |n: f64| format!("{:.1}%", n * 100.);
    [
        sample.reads.map(numeric),
        sample.alignment.map(percent),
        sample.usable_fragments.map(numeric),
        sample.mitochondrial.map(percent),
        sample.duplicate_autosomal.map(|n| percent(1. - n)),
        sample.tss_enrichment.map(|n| format!("{n:.1}")),
        sample.frip.map(|n| format!("{:.0}%", n * 100.)),
        sample.peaks.map(count),
    ]
}
