//! CUT&RUN's and CUT&Tag's Read quality (`docs/design/chip-cut-plan.md`,
//! section 9; drawn as `quality-cuttag` and `quality-cutrun` in
//! `docs/design/ui/chip-cut/phase3-drawings.html`, approved on 2026-12-09,
//! with the marks of Q1187): enough fragments, of the sizes the method
//! makes, few copies in the samples, and the spike-in's reads when one was
//! named. The background program writes the checks; this page draws them,
//! with Find the Peaks Again by Sample Size under a spike-in's warning.

use std::collections::BTreeMap;

use nsh_core::prelude::*;
use sandhill_proto::{
    AtacQualitySample, ChipMethod, ChipSpikeIn, ChipTarget, GuidedOutcome, PipelineStage,
};

use super::{figures, quality::Page};
use crate::look;
use crate::quick::guided::count;
use crate::quick::guided::reads::{
    pipeline::{
        Asking,
        view::{PipelineActions, ask_row},
        words::curly,
    },
    view::{
        act, cell, cell_text, mark_line, muted, numeric_cell, numeric_column_width,
        scrolling_table, table_box, table_row, title,
    },
};
use crate::quick::guided::view::{beside_notes, column, look_at_note, prose, row, t, text_tile};
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

const EXPLANATION: &str = "How good each library is, before its peaks are trusted: enough fragments, of the sizes the method makes, and signal that stands out of the control’s.";
const WAITING: &str = "Read quality opens once the peaks are found.";
pub(crate) const BY_SAMPLE_SIZE: &str = "Find the Peaks Again by Sample Size";
const BY_SAMPLE_SIZE_LINE: &str = "Scales every sample by its own size instead, reusing the finished alignments. The spike-in reads stay in this table.";

fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    Some((values[(values.len() - 1) / 2] + values[values.len() / 2]) / 2.)
}

/// Input DNA among the libraries: MACS2 found the peaks (Q1229).
fn input_dna(samples: &[AtacQualitySample]) -> bool {
    samples
        .iter()
        .any(|s| s.control == Some(sandhill_proto::ChipControlKind::InputDna))
}

fn look_at(method: ChipMethod, target: ChipTarget, spike: bool, input: bool) -> String {
    // What an IgG should look like isn't said of Input DNA (Q1229).
    let sizes = match (method, target) {
        (_, ChipTarget::Factor) if input => {
            "in the fragment sizes, a transcription factor leaves mostly short fragments, under 120 bases."
        }
        (ChipMethod::CutTag, _) if input => {
            "in the fragment sizes, a histone mark shows hills near 180 and 360 bases, one and two nucleosomes, with a ripple every 10 bases from the way Tn5 cuts."
        }
        _ if input => {
            "in the fragment sizes, a histone mark shows hills near 180 and 360 bases, one and two nucleosomes."
        }
        (ChipMethod::CutTag, ChipTarget::Factor) | (_, ChipTarget::Factor) => {
            "in the fragment sizes, a transcription factor leaves mostly short fragments, under 120 bases; IgG should look like neither."
        }
        (ChipMethod::CutTag, _) => {
            "in the fragment sizes, a histone mark shows hills near 180 and 360 bases, one and two nucleosomes, with a ripple every 10 bases from the way Tn5 cuts. IgG should look different: few fragments, mostly short, and many of them duplicates."
        }
        _ => {
            "in the fragment sizes, a histone mark shows hills near 180 and 360 bases, one and two nucleosomes. IgG should look different: few fragments, mostly short, and many of them duplicates."
        }
    };
    let spike = if spike {
        " The spike-in share tells how much DNA the antibody brought down: a sample with less of the protein or mark on its DNA has a larger share. A sample with almost none had little E. coli DNA in its tube, and its share says nothing."
    } else {
        " Two replicates should have about as many peaks as each other."
    };
    format!("{sizes}{spike}")
}

/// Where Find the Peaks Again by Sample Size goes: once, under the last
/// warning of a spike-in too thin to scale by (plan section 5; the CTCF
/// run had four, 2026-12-10).
fn way_back_after(checks: &[sandhill_proto::GuidedCheck], spike: bool) -> Option<usize> {
    checks.iter().rposition(|check| {
        spike
            && check.outcome != GuidedOutcome::Pass
            && check.text.contains("reads from the spike-in")
    })
}

pub(crate) fn body(
    page: &Page,
    choice: &sandhill_proto::ChipChoice,
    pipeline: &PipelineActions,
    wb: &Workbench,
) -> View {
    let p = gp();
    let spike = choice.spike_in == ChipSpikeIn::EColi;
    let mut body = column()
        .test_id("cut-quality")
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
            "Median usable fragments",
            usable.map_or_else(|| "—".into(), |v| format!("{v:.2} M")),
            p.text,
        ))
        .child(text_tile(
            "Median fragments in peaks",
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
    let results = column().child(tiles).child(figures::cut_grid(
        &report.samples,
        &groups,
        choice.method == ChipMethod::CutRun,
        choice.target.is_mark(),
        spike,
    ));
    let mut notes = column().gap(px(look::GAP_6));
    let done = state.is_some_and(|state| state.stage == PipelineStage::Done);
    let last_thin = way_back_after(&report.checks, spike);
    for (ix, check) in report.checks.iter().enumerate() {
        notes = notes.child(mark_line(check.outcome, check.text.clone(), true));
        if Some(ix) == last_thin {
            notes = notes.child(
                column()
                    .gap(px(look::GAP_4))
                    .child(
                        row().child(
                            small_button(
                                BY_SAMPLE_SIZE,
                                Kind::Plain,
                                done && !page.pipeline.sending,
                                act(&pipeline.by_sample_size),
                            )
                            .test_id("cut-by-sample-size"),
                        ),
                    )
                    .child(muted(BY_SAMPLE_SIZE_LINE)),
            );
        }
    }
    // A plan that planned E. coli DNA says which libraries carry too
    // little, beside the warning (phase 5 of chip-cut-plan.md).
    if let Some(note) = wb.guided_analysis().and_then(|analysis| {
        analysis
            .design
            .as_deref()
            .and_then(|design| sandhill_proto::design_chip_quality_note(design, report))
    }) {
        notes = notes.child(muted(note).test_id("cut-from-plan"));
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
                    .test_id("cut-leave-out"),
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
    notes = notes.child(look_at_note(look_at(
        choice.method,
        choice.target,
        spike,
        input_dna(&report.samples),
    )));
    body = body.child(t(report.sentence.clone()));
    body = beside_notes(page.wide, body, results, notes);
    body = body.child(table(&report.samples, choice.target, spike));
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
                .test_id("cut-open-multiqc"),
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
        body = body.child(row().child(button.test_id("cut-show-signal")).child(line(
            if input_dna(&report.samples) {
                "Each group’s signal along the genome, with its Input DNA in grey, in a tab beside the Guide."
            } else {
                "Each group’s signal along the genome, with its IgG in grey, in a tab beside the Guide."
            },
            p.muted,
        )));
    }
    for note in &report.notes {
        body = body.child(muted(note.clone()));
    }
    body
}

/// The table's columns: read pairs, alignment, chrM, duplicates, usable
/// fragments, the share under 120 bases for a transcription factor, in
/// peaks, the spike-in's reads when named, and peaks.
fn headings(target: ChipTarget, spike: bool) -> Vec<&'static str> {
    let mut out = vec![
        "Read pairs",
        "Aligned",
        "chrM",
        "Duplicates",
        "Usable fragments",
    ];
    if !target.is_mark() {
        out.push("Under 120 bases");
    }
    out.push("In peaks");
    if spike {
        out.push("Spike-in reads");
    }
    out.push("Peaks");
    out
}

fn measurements(
    sample: &AtacQualitySample,
    target: ChipTarget,
    spike: bool,
) -> Vec<Option<String>> {
    let millions = |n: u64| format!("{:.2} M", n as f64 / 1_000_000.);
    let percent = |n: f64| {
        let v = n * 100.;
        if v >= 10. {
            format!("{v:.0}%")
        } else if v >= 0.1 {
            format!("{v:.1}%")
        } else {
            format!("{v:.2}%")
        }
    };
    let control = sample.control.is_some();
    let dash = |v: Option<String>| if control { Some("–".into()) } else { v };
    let mut out = vec![
        sample.reads.map(millions),
        sample.alignment.map(|n| format!("{:.1}%", n * 100.)),
        sample.mitochondrial.map(percent),
        sample.duplicates.map(percent),
        sample.usable_fragments.map(millions),
    ];
    if !target.is_mark() {
        out.push(sample.under_120.map(percent));
    }
    out.push(dash(sample.frip.map(percent)));
    if spike {
        out.push(sample.spike_in_reads.map(|n| {
            sample.spike_in_share.map_or_else(
                || count(n),
                |share| format!("{} · {}", count(n), percent(share)),
            )
        }));
    }
    out.push(dash(sample.peaks.map(count)));
    out
}

fn table(samples: &[AtacQualitySample], target: ChipTarget, spike: bool) -> View {
    let p = gp();
    let headings = headings(target, spike);
    let values: Vec<_> = samples
        .iter()
        .map(|s| measurements(s, target, spike))
        .collect();
    let widths: Vec<f32> = (0..headings.len())
        .map(|i| {
            numeric_column_width(
                headings[i],
                values.iter().filter_map(|row| row[i].as_deref()),
            )
        })
        .collect();
    let spike_column = headings.iter().position(|h| *h == "Spike-in reads");
    let sample_width = look::dense_row() * 4.6;
    let mut header = table_row(true, false)
        .test_id("cut-quality-headings")
        .child(cell(sample_width).child(cell_text("Sample").font_weight(FontWeight::SEMIBOLD)));
    for (heading, width) in headings.iter().zip(&widths) {
        header = header.child(numeric_cell(
            *width,
            cell_text(*heading).font_weight(FontWeight::SEMIBOLD),
        ));
    }
    let mut table = table_box().test_id("cut-quality-table").child(header);
    let mut drawn_controls = false;
    let mut odd = false;
    let mut order: Vec<_> = samples.iter().zip(values).enumerate().collect();
    order.sort_by_key(|(_, (s, _))| s.control.is_some());
    for (i, (sample, values)) in order {
        if sample.control.is_some() && !drawn_controls {
            drawn_controls = true;
            odd = false;
            table = table.child(
                table_row(true, false)
                    .test_id("cut-quality-controls")
                    .child(
                        row()
                            .gap(px(look::GAP_8))
                            .child(cell_text("Controls").font_weight(FontWeight::SEMIBOLD))
                            .child(
                                cell_text(if input_dna(samples) {
                                    "Input DNA has no peaks of its own; its numbers show the background."
                                } else {
                                    "IgG has no peaks of its own; its numbers show the background."
                                })
                                .text_color(p.muted),
                            ),
                    ),
            );
        }
        let mut drawn = table_row(false, odd)
            .test_id(&format!("cut-quality-row-{i}"))
            .child(cell(sample_width).child(
                // Cut in the middle: replicates differ at their ends.
                cell_text(sample.sample.clone()).text_overflow(nsh_core::EllipsizeMode::Middle),
            ));
        odd = !odd;
        for (ix, (value, width)) in values.into_iter().zip(&widths).enumerate() {
            let thin_spike =
                Some(ix) == spike_column && sample.spike_in_reads.is_some_and(|n| n < 1_000);
            let color = if value.is_none() || value.as_deref() == Some("–") {
                p.faint
            } else if thin_spike {
                p.warn
            } else {
                p.text
            };
            drawn = drawn.child(numeric_cell(
                *width,
                cell_text(value.unwrap_or_else(|| "—".into()))
                    .text_color(color)
                    .tabular_nums(),
            ));
        }
        table = table.child(drawn);
    }
    scrolling_table(table, sample_width + widths.iter().sum::<f32>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_back_from_a_thin_spike_in_is_offered_once() {
        use sandhill_proto::{GuidedCheck, GuidedOutcome};
        let check = |outcome, text: &str| GuidedCheck {
            outcome,
            text: text.into(),
        };
        let checks = [
            check(
                GuidedOutcome::Warning,
                "A has 172 reads from the spike-in, under nf-core’s 1,000: too few to scale by.",
            ),
            check(
                GuidedOutcome::Warning,
                "B has 592 reads from the spike-in, under nf-core’s 1,000: too few to scale by.",
            ),
            check(
                GuidedOutcome::Pass,
                "Every library has more than 80% of its fragments aligned to the human genome.",
            ),
        ];
        assert_eq!(super::way_back_after(&checks, true), Some(1));
        assert_eq!(super::way_back_after(&checks, false), None);
        assert_eq!(super::way_back_after(&checks[2..], true), None);
    }

    #[test]
    fn the_columns_follow_the_target_and_the_spike_in() {
        assert_eq!(
            headings(ChipTarget::SharpMark, false),
            [
                "Read pairs",
                "Aligned",
                "chrM",
                "Duplicates",
                "Usable fragments",
                "In peaks",
                "Peaks"
            ]
        );
        let factor = headings(ChipTarget::Factor, true);
        assert!(factor.contains(&"Under 120 bases") && factor.contains(&"Spike-in reads"));
        let igg = AtacQualitySample {
            sample: "K562_IgG_rep1".into(),
            control: Some(sandhill_proto::ChipControlKind::Igg),
            spike_in_reads: Some(113_100),
            spike_in_share: Some(0.029),
            frip: Some(0.1),
            ..Default::default()
        };
        let cells = measurements(&igg, ChipTarget::Factor, true);
        // A control's in-peaks and peaks are dashes; its spike-in shows.
        assert_eq!(cells[6].as_deref(), Some("–"));
        assert_eq!(cells[7].as_deref(), Some("113,100 · 2.9%"));
        assert_eq!(cells[8].as_deref(), Some("–"));
    }
}
