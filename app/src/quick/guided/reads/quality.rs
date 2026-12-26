//! Read quality, for either way of counting: the quick count's
//! (`docs/design/fastq-bulk-plan.md`, drawn in
//! `docs/design/ui/fastq-bulk/screens-page.html`, screen 6) and the full
//! pipeline's (`docs/design/fastq-nfcore-plan.md`, section 6; drawn in
//! `docs/design/ui/fastq-nfcore/screens-page.html`, screen 6, with its four
//! figures). The numbers and checks are the background program's
//! (`ReadsQuality`); the page is drawn from plain values, so each state is
//! tested without a window.

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedOutcome, ReadsQuality, ReadsQualityCheckKind, ReadsQualitySample, ReadsRoute,
};

use super::pipeline::Way;
use super::pipeline::view::{line_button, pills};
use super::pipeline::words::curly;
use super::view::{
    Act, act, cell, cell_text, footer_bar, mark_line, scrolling_table, table_box, table_row, title,
};
use crate::look;
use crate::quick::guided::view::{
    beside_notes, bold, column, look_at_note, plot_grid, prose, row, t, text_tile,
};
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::Kind;

/// The rail's line before Read quality has run.
pub const PURPOSE: &str = "how well each sample’s reads were counted";

pub const EXPLANATION_QUICK: &str =
    "How each sample’s reads were trimmed and counted, from fastp’s and Salmon’s own measurements.";
pub const EXPLANATION_PIPELINE: &str = "How each sample’s reads were trimmed, aligned and counted, from the measurements nf-core’s tools made.";
pub const WAITING: &str = "Read quality shows once the reads are counted.";
pub const LOOK_QUICK: &str = "the share counted, usually above 70% for a good library on the right organism; reads per sample, where under a third of the median is a warning; the library type, the same in every sample; ribosomal RNA, where above 20% means the depletion or poly-A selection didn’t work well. A high duplicated share is normal in RNA-seq for highly expressed genes, and never a warning by itself.";
pub const LOOK_PIPELINE: &str = "the share uniquely aligned, usually at least 70% for a good library on the right organism (under 50% is a warning, and under 30% the step asks whether the organism is right); reads per sample, where under a third of the median is a warning; the library type, the same in every sample; ribosomal RNA, where above 20% means the depletion or poly-A selection didn’t work well; reads between genes, where more than one in five suggests DNA in the RNA; coverage along genes, even from one end to the other in a good library. A high duplicated share is normal in RNA-seq for highly expressed genes, and never a warning by itself.";
pub const REPORT_QUICK: &str =
    "MultiQC’s page, with every figure fastp and Salmon made, in the Viewer.";
pub const REPORT_PIPELINE: &str =
    "nf-core’s MultiQC page, with every figure the pipeline’s tools made, in the Viewer.";
/// The report line in an experiment's analysis made from a run.
pub fn report_of_the_run(samples: usize) -> String {
    format!("MultiQC’s page of the whole run, with its {samples} samples, in the Viewer.")
}
pub const NO_ALIGNMENTS: &str = "This way counts without aligning the reads, so there are no alignments to open in a genome browser.";
pub const ALSO_RUN: &str = "Also Run the Full Pipeline…";
pub const QUICK_WAY: &str =
    "The same reads can also be counted the quick way, in a few hours, to compare the two.";
pub const ALSO_COUNT: &str = "Also Count the Quick Way…";

/// What Read quality shows.
pub struct QualityPage<'a> {
    pub route: ReadsRoute,
    /// The measurements, once the reads are counted.
    pub quality: Option<&'a ReadsQuality>,
    /// The figures' thumbnails, drawn by the caller.
    pub figures: Vec<View>,
    /// Both counts: the Counts pills, with the line beside them.
    pub pills: Option<Option<String>>,
    /// Also Run the Full Pipeline… is offered: a quick count on a server,
    /// the full pipeline not started.
    pub also_run: bool,
    /// Also Count the Quick Way… is offered: the full pipeline's counts in
    /// use, the quick count not started.
    pub also_count: bool,
    /// Both counts, side by side, drawn by the caller at the end.
    pub compare: Option<View>,
    /// The Guide's own Leave Out question and the samples left out, drawn by
    /// the caller.
    pub leave_out: Option<View>,
    /// Samples already left out, which get no Leave Out button.
    pub left_out: Vec<String>,
    /// For single-cell counts a warning names a library, while the Guide
    /// leaves out the biological sample that contains that library.
    pub library_samples: std::collections::HashMap<String, String>,
    /// Results beside their notes.
    pub wide: bool,
    /// A run of several experiments: each experiment with its samples, in
    /// order, the table's rows grouped under them
    /// (`docs/design/experiment-groups-plan.md`, section 4); empty for one.
    pub experiments: Vec<(String, Vec<String>)>,
    /// An experiment's analysis made from a run: the run's samples, which
    /// its copy of MultiQC's report covers (section 4).
    pub run_samples: Option<usize>,
}

/// What Read quality's buttons do.
#[derive(Clone)]
pub struct QualityActions {
    pub way: Rc<dyn Fn(Way)>,
    pub open_report: Act,
    pub also_run: Act,
    pub also_count: Act,
    /// Leave Out a Sample…, with the sample a warning names.
    pub leave_out: Rc<dyn Fn(String)>,
    pub next: Act,
}

fn pipeline(route: ReadsRoute) -> bool {
    route == ReadsRoute::Pipeline
}

/// "What this step makes": two figures for the quick count, four for the
/// full pipeline, and the table.
fn makes(route: ReadsRoute) -> View {
    let p = gp();
    let item = |name: &str, detail: &str| {
        view()
            .flex_row()
            .gap(px(look::GAP_6))
            .child(view().w(px(look::icon_small())).flex_none())
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .max_w(|| px(look::reading_measure()))
                    .child(bold(name.to_string()))
                    .child(line(detail.to_string(), p.muted)),
            )
    };
    let full = pipeline(route);
    let mut v = view()
        .gap(px(look::GAP_8))
        .mt(px(look::GAP_6))
        .test_id("quality-makes")
        .child(
            text("What this step makes")
                .text_size(move || px(look::label()))
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(bold("Plots"))
        .child(item(
            "Read pairs per sample",
            if full {
                "Compare the size of each library and how much of it aligned."
            } else {
                "Compare the size of each library and how much of it was counted."
            },
        ))
        .child(item(
            "Reads on ribosomal RNA genes",
            "See whether a sample kept too much ribosomal RNA.",
        ));
    if full {
        v = v
            .child(item(
                "Where the reads fall",
                "Reads in exons, in introns and between genes: many between genes suggests DNA in the RNA.",
            ))
            .child(item(
                "Coverage along genes",
                "See whether reads cover genes evenly from one end to the other.",
            ));
    }
    v.child(bold("Tables")).child(item(
        "Read quality",
        if full {
            "Read each sample’s reads, trimming, alignment and where its reads fall."
        } else {
            "Read each sample’s reads, trimming, counting and library type."
        },
    ))
}

fn percent0(v: Option<f64>) -> String {
    v.map(|v| format!("{v:.0}%")).unwrap_or_default()
}

fn percent1(v: Option<f64>) -> String {
    v.map(|v| format!("{v:.1}%")).unwrap_or_default()
}

/// A table's column: its title, its least width in rows, whether it is a
/// number, and each sample's cell with whether it is a warning.
struct Column {
    title: &'static str,
    width: f32,
    number: bool,
    value: fn(&ReadsQualitySample) -> (String, bool),
}

fn columns(route: ReadsRoute, paired: bool) -> Vec<Column> {
    let reads = Column {
        title: if paired { "Read pairs" } else { "Reads" },
        width: 3.0,
        number: true,
        value: |s| {
            (
                s.reads.map(super::words::reads_cell).unwrap_or_default(),
                false,
            )
        },
    };
    if route == ReadsRoute::SingleCell {
        let number = |title, width, value: fn(&ReadsQualitySample) -> (String, bool)| Column {
            title,
            width,
            number: true,
            value,
        };
        return vec![
            Column {
                title: "Kit",
                width: 6.2,
                number: false,
                value: |s| {
                    (
                        s.cells
                            .as_ref()
                            .map(|c| c.kit.label().to_owned())
                            .unwrap_or_default(),
                        false,
                    )
                },
            },
            reads,
            number("Valid barcodes", 4.1, |s| {
                (
                    percent1(s.cells.as_ref().map(|c| c.percent_valid_barcodes)),
                    s.cells
                        .as_ref()
                        .is_some_and(|c| c.percent_valid_barcodes < 75.0),
                )
            }),
            number("Placed on genes", 4.4, |s| {
                (percent1(s.percent_counted), false)
            }),
            number("Cells", 2.4, |s| {
                (
                    s.cells
                        .as_ref()
                        .map(|c| super::words::reads_cell(c.called as u64))
                        .unwrap_or_default(),
                    false,
                )
            }),
            number("Mean reads per cell", 5.2, |s| {
                (cell_number(s.cells.as_ref(), |c| c.mean_reads), false)
            }),
            number("Median genes per cell", 5.5, |s| {
                (cell_number(s.cells.as_ref(), |c| c.median_genes), false)
            }),
            number("Median molecules per cell", 6.5, |s| {
                (cell_number(s.cells.as_ref(), |c| c.median_molecules), false)
            }),
            number("Reads in cells", 4.0, |s| {
                let n = s.cells.as_ref().and_then(|c| c.percent_reads_in_cells);
                (percent1(n), n.is_some_and(|n| n < 70.0))
            }),
            number("Sequencing saturation", 5.7, |s| {
                (
                    percent1(s.cells.as_ref().and_then(|c| c.percent_saturation)),
                    false,
                )
            }),
        ];
    }
    let kept = Column {
        title: "Kept",
        width: 2.4,
        number: true,
        value: |s| (percent1(s.percent_kept), false),
    };
    let duplicated = Column {
        title: "Duplicated",
        width: 3.2,
        number: true,
        value: |s| (percent0(s.percent_duplicated), false),
    };
    let ribosomal = Column {
        title: "Ribosomal RNA",
        width: 4.0,
        number: true,
        value: |s| {
            (
                percent1(s.percent_ribosomal),
                s.percent_ribosomal.is_some_and(|v| v > 20.0),
            )
        },
    };
    let mito = Column {
        title: "Mitochondrial",
        width: 3.8,
        number: true,
        value: |s| (percent1(s.percent_mitochondrial), false),
    };
    if pipeline(route) {
        vec![
            reads,
            kept,
            Column {
                title: "Aligned",
                width: 2.6,
                number: true,
                value: |s| {
                    (
                        percent0(s.percent_aligned),
                        s.percent_aligned.is_some_and(|v| v < 50.0),
                    )
                },
            },
            duplicated,
            ribosomal,
            mito,
            Column {
                title: "Exons",
                width: 2.4,
                number: true,
                value: |s| (percent0(s.percent_exonic), false),
            },
            Column {
                title: "Introns",
                width: 2.4,
                number: true,
                value: |s| (percent0(s.percent_intronic), false),
            },
            Column {
                title: "Between genes",
                width: 4.0,
                number: true,
                value: |s| {
                    (
                        percent0(s.percent_intergenic),
                        s.percent_intergenic.is_some_and(|v| v > 20.0),
                    )
                },
            },
        ]
    } else {
        vec![
            reads,
            kept,
            Column {
                title: "Counted",
                width: 2.8,
                number: true,
                value: |s| {
                    (
                        percent0(s.percent_counted),
                        s.percent_counted.is_some_and(|v| v < 50.0),
                    )
                },
            },
            Column {
                title: "Library type",
                width: 7.5,
                number: false,
                value: |s| (s.library_type_label.clone().unwrap_or_default(), false),
            },
            duplicated,
            ribosomal,
            mito,
        ]
    }
}

fn cell_number(
    cells: Option<&sandhill_proto::ReadsCellMetrics>,
    value: impl FnOnce(&sandhill_proto::ReadsCellMetrics) -> Option<f64>,
) -> String {
    cells
        .and_then(value)
        .map(|n| super::words::reads_cell(n.round() as u64))
        .unwrap_or_default()
}

/// The rows in the order shown, each with the name of the experiment it
/// begins: grouped by experiment in a run of several, samples in no
/// experiment last.
fn grouped<'a>(
    quality: &'a ReadsQuality,
    experiments: &[(String, Vec<String>)],
) -> Vec<(Option<String>, &'a ReadsQualitySample)> {
    if experiments.is_empty() {
        return quality.samples.iter().map(|s| (None, s)).collect();
    }
    let mut rows = Vec::with_capacity(quality.samples.len());
    let mut placed = std::collections::HashSet::new();
    for (name, samples) in experiments {
        let mut first = true;
        for sample in quality
            .samples
            .iter()
            .filter(|s| samples.contains(&s.sample))
        {
            rows.push((first.then(|| name.clone()), sample));
            placed.insert(sample.sample.as_str());
            first = false;
        }
    }
    let mut first = true;
    for sample in quality
        .samples
        .iter()
        .filter(|s| !placed.contains(s.sample.as_str()))
    {
        rows.push((first.then(|| "In no experiment".to_owned()), sample));
        first = false;
    }
    rows
}

/// The per-sample table, scrolled sideways when the pane is narrow.
fn table(quality: &ReadsQuality, route: ReadsRoute, experiments: &[(String, Vec<String>)]) -> View {
    let p = gp();
    let row_h = look::row();
    let paired = quality.samples.iter().all(|s| s.paired);
    let cols = columns(route, paired);
    let name_heading = if route == ReadsRoute::SingleCell {
        "Library"
    } else {
        "Sample"
    };
    let name_w = look::columns::column(name_heading)
        .words(quality.samples.iter().map(|s| &s.sample))
        .least(row_h * 4.0)
        .width();
    let widths: Vec<f32> = (cols.iter())
        .map(|c| {
            look::columns::column(c.title)
                .digits(quality.samples.iter().map(|s| (c.value)(s).0))
                .least(row_h * c.width)
                .width()
        })
        .collect();
    let bold_cell = |s: &str| cell_text(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let mut header = table_row(true, false).child(cell(name_w).child(bold_cell(name_heading)));
    for (c, width) in cols.iter().zip(&widths) {
        let mut x = cell(*width);
        if c.number {
            x = x.items_end();
        }
        header = header.child(x.child(bold_cell(c.title)));
    }
    let mut boxed = table_box().test_id("quality-table").child(header);
    let whole_w = name_w + widths.iter().sum::<f32>();
    for (ix, (begins, s)) in grouped(quality, experiments).into_iter().enumerate() {
        if let Some(name) = begins {
            boxed = boxed.child(
                table_row(false, false)
                    .test_id(&format!("quality-experiment-{ix}"))
                    .child(cell(whole_w).child(bold_cell(&name))),
            );
        }
        let mut r = table_row(false, ix % 2 == 1)
            .test_id(&format!("quality-row-{ix}"))
            .child(cell(name_w).child(cell_text(s.sample.clone())));
        for (c, width) in cols.iter().zip(&widths) {
            let (value, warn) = (c.value)(s);
            let mut x = cell(*width);
            if c.number {
                x = x.items_end();
            }
            let text_ = cell_text(value).tabular_nums();
            r = r.child(x.child(if warn {
                text_.text_color(p.warn)
            } else {
                text_
            }));
        }
        boxed = boxed.child(r);
    }
    scrolling_table(boxed, whole_w)
}

/// The tiles under the summary.
fn tiles(quality: &ReadsQuality, route: ReadsRoute) -> View {
    let p = gp();
    let paired = quality.samples.iter().all(|s| s.paired);
    let mut r = row().gap(px(look::GAP_6)).child(text_tile(
        if route == ReadsRoute::SingleCell {
            "Libraries"
        } else {
            "Samples"
        },
        quality.samples.len().to_string(),
        p.text,
    ));
    if route == ReadsRoute::SingleCell {
        let total: usize = quality
            .samples
            .iter()
            .filter_map(|row| row.cells.as_ref())
            .map(|cells| cells.called)
            .sum();
        r = r.child(text_tile(
            "Cells found",
            super::words::reads_cell(total as u64),
            p.text,
        ));
    }
    if let Some(median) = quality.median_reads {
        r = r.child(text_tile(
            if paired {
                "Median read pairs"
            } else {
                "Median reads"
            },
            super::words::reads_cell(median.round() as u64),
            p.text,
        ));
    }
    if let Some(median) = quality.median_percent_counted {
        r = r.child(text_tile(
            if pipeline(route) {
                "Median aligned"
            } else {
                "Median counted"
            },
            format!("{median:.0}%"),
            p.text,
        ));
    }
    if quality.warning_count > 0 {
        r = r.child(text_tile(
            if quality.warning_count == 1 {
                "Warning"
            } else {
                "Warnings"
            },
            quality.warning_count.to_string(),
            p.warn,
        ));
    }
    r
}

/// The checks, each a warning's Leave Out a Sample… beside it.
fn checks(
    left_out: &[String],
    library_samples: &std::collections::HashMap<String, String>,
    quality: &ReadsQuality,
    a: &QualityActions,
) -> View {
    let mut list = column()
        .gap(px(look::GAP_6))
        .max_w(px(super::view::READS_NOTE_WIDTH));
    for (ix, c) in quality.checks.iter().enumerate() {
        let warning = c.outcome != GuidedOutcome::Pass;
        list = list.child(mark_line(c.outcome, curly(&c.text), warning));
        if warning
            && let Some(library) = &c.sample
            && let sample = library_samples.get(library).unwrap_or(library)
            && !left_out.contains(sample)
            && c.kind != ReadsQualityCheckKind::LibraryType
        {
            let leave = a.leave_out.clone();
            let sample = sample.clone();
            list = list.child(
                view().child(
                    small_button("Leave Out a Sample…", Kind::Plain, true, move || {
                        leave(sample.clone())
                    })
                    .test_id(&format!("quality-leave-out-{ix}")),
                ),
            );
        }
    }
    list
}

/// Read quality's page.
pub fn body(page: QualityPage, a: &QualityActions) -> View {
    let p = gp();
    let QualityPage {
        route,
        quality,
        figures,
        pills: note,
        also_run,
        also_count,
        compare,
        leave_out,
        left_out,
        library_samples,
        wide,
        experiments,
        run_samples,
    } = page;
    let full = pipeline(route);
    let single_cell = route == ReadsRoute::SingleCell;
    let mut body = column()
        .test_id("quality-page")
        .child(title("Read quality"));
    if let Some(note) = note {
        body = body.child(pills(
            if full { Way::Pipeline } else { Way::Quick },
            note,
            &a.way,
        ));
    }
    body = body.child(prose(if single_cell {
        super::cells::QUALITY
    } else if full {
        EXPLANATION_PIPELINE
    } else {
        EXPLANATION_QUICK
    }));
    let Some(quality) = quality else {
        return body
            .child(view().child(line(WAITING, p.muted).max_w(|| px(look::reading_measure()))))
            .child(if single_cell {
                super::view::muted(
                    "Read quality shows the library measurements and the barcode rank plots.",
                )
            } else {
                makes(route)
            });
    };
    let mut results = column()
        .child(
            view()
                .child(t(curly(&quality.summary)).max_w(|| px(look::reading_measure())))
                .test_id("quality-summary"),
        )
        .child(tiles(quality, route));
    if !figures.is_empty() {
        results = results.child(plot_grid(figures));
    }
    for note in &quality.figure_notes {
        results = results
            .child(view().child(line(note.clone(), p.muted).max_w(|| px(look::reading_measure()))));
    }
    let notes = column()
        .gap(px(look::GAP_8))
        .child(checks(&left_out, &library_samples, quality, a))
        .children(leave_out)
        .child(look_at_note(if single_cell {
            super::cells::QUALITY_LOOK
        } else if full {
            LOOK_PIPELINE
        } else {
            LOOK_QUICK
        }));
    body = beside_notes(wide, body, results, notes);
    body = body.child(table(quality, route, &experiments));
    if quality.multiqc_report.is_some() {
        body = body.child(
            row()
                .child(
                    small_button(
                        "Open the Full Report",
                        Kind::Plain,
                        true,
                        act(&a.open_report),
                    )
                    .test_id("quality-open-report"),
                )
                .child(line(
                    match run_samples {
                        Some(n) => report_of_the_run(n),
                        None if full => REPORT_PIPELINE.to_owned(),
                        None => REPORT_QUICK.to_owned(),
                    },
                    p.muted,
                )),
        );
    }
    if !full && !single_cell {
        body = body.child(if also_run {
            line_button(
                NO_ALIGNMENTS.into(),
                small_button(ALSO_RUN, Kind::Plain, true, act(&a.also_run))
                    .test_id("quality-also-run"),
            )
        } else {
            view().child(line(NO_ALIGNMENTS, p.muted).max_w(|| px(look::reading_measure())))
        });
    }
    if full && also_count {
        body = body.child(line_button(
            QUICK_WAY.into(),
            small_button(ALSO_COUNT, Kind::Plain, true, act(&a.also_count))
                .test_id("quality-also-count"),
        ));
    }
    body.children(compare)
}

/// Read quality's footer: Continue once the reads are counted.
pub fn footer(counted: bool, a: &QualityActions) -> View {
    let p = gp();
    let next =
        small_button("Continue", Kind::Primary, counted, act(&a.next)).test_id("guided-continue");
    if counted {
        footer_bar(
            Some(("step.done", p.ok)),
            "Ready to continue".into(),
            vec![next],
        )
    } else {
        footer_bar(
            Some(("warning", p.warn)),
            "Finish the earlier steps first.".into(),
            vec![next],
        )
    }
}

#[cfg(test)]
mod tests;
