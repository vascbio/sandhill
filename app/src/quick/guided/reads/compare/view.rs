//! The comparison at the end of Read quality, drawn from plain values so
//! each state is tested without a window (drawn in screen 7 of
//! `docs/design/ui/fastq-nfcore/screens-page.html`).

use std::rc::Rc;

use nsh_core::prelude::*;
use sandhill_proto::{GuidedOutcome, ReadsCompareChangedState, ReadsComparison};

use super::{
    CHANGED, DIFFER, EXPECTED, HEADING, IN_USE, NO_WINNER, PER_GENE, PER_SAMPLE, REPORT_TICK, USE,
    WAITING_FOR_SETTINGS, after_line, agreement, card_lines, changed_intro, changed_running,
    changed_sentence, differ_rows, expected, in_use, library_both, per_gene, saved, way_name,
};
use crate::look;
use crate::quick::guided::reads::pipeline::Way;
use crate::quick::guided::reads::pipeline::view::busy_line;
use crate::quick::guided::reads::view::{
    Act, act, card, cell, cell_text, mark_line, scrolling_table, table_box, table_row,
};
use crate::quick::guided::view::{bold, column, plot_grid, row, t, text_tile};
use crate::quick::view::{gp, line, small_button};
use crate::welcome::widgets::{Kind, checkbox};

/// The button that starts the changed genes when they didn't start on
/// their own.
pub const COMPARE_CHANGED: &str = "Compare the Changed Genes";

/// What the section shows.
pub struct ComparePage<'a> {
    pub comparison: &'a ReadsComparison,
    /// Use These Counts was pressed in this window: the line under the
    /// cards.
    pub chosen: Option<Way>,
    /// A count runs, or Use These Counts or the tick is on its way: the
    /// buttons wait.
    pub busy: bool,
    /// What went wrong choosing, ticking or starting the changed genes.
    pub error: Option<&'a str>,
    /// The figure's thumbnail, drawn by the caller.
    pub figure: Option<View>,
    /// Now, in Unix seconds, for the running line.
    pub now: u64,
}

/// What the section's buttons do.
#[derive(Clone)]
pub struct CompareActions {
    pub use_counts: Rc<dyn Fn(Way)>,
    pub report: Rc<dyn Fn(bool)>,
    /// Compare the Changed Genes, and Try Again after a failure.
    pub changed: Act,
}

fn heading(s: &str) -> View {
    view().pt(px(look::GAP_8)).child(
        text(s.to_string())
            .text_size(move || px(look::label()))
            .font_weight(FontWeight::SEMIBOLD),
    )
}

fn sub(s: &str) -> View {
    view().pt(px(look::GAP_4)).child(bold(s.to_string()))
}

fn sentence(s: impl Into<String>) -> View {
    view().child(t(s.into()).max_w(|| px(look::reading_measure())))
}

/// One way's card: its tools, how long it took, and Use These Counts or
/// the line that it is in use.
fn way_card(c: &ReadsComparison, way: Way, busy: bool, a: &CompareActions) -> View {
    let p = gp();
    let used = match way {
        Way::Quick => c.quick.in_use,
        Way::Pipeline => c.pipeline.in_use,
    };
    let id = match way {
        Way::Quick => "compare-card-quick",
        Way::Pipeline => "compare-card-pipeline",
    };
    let mut k = card(way_name(way)).test_id(id);
    for l in card_lines(c, way) {
        k = k.child(line(l, p.muted));
    }
    if used {
        k.child(t(IN_USE))
    } else {
        let choose = a.use_counts.clone();
        k.child(
            small_button(USE, Kind::Plain, !busy, move || choose(way)).test_id(match way {
                Way::Quick => "compare-use-quick",
                Way::Pipeline => "compare-use-pipeline",
            }),
        )
    }
}

fn percent(v: Option<f64>) -> String {
    v.map(|v| format!("{v:.1}%")).unwrap_or_default()
}

/// Each sample both ways: read pairs, kept, counted or aligned, and the
/// library type.
fn sample_table(c: &ReadsComparison) -> View {
    let row_h = look::row();
    let paired = c.samples.iter().all(|s| s.paired);
    let columns: [(&str, f32, bool); 6] = [
        (if paired { "Read pairs" } else { "Reads" }, 3.6, true),
        ("Kept, quick", 3.4, true),
        ("Kept, full", 3.4, true),
        ("Counted, quick", 4.2, true),
        ("Aligned, full", 4.0, true),
        ("Library type, both", 8.0, false),
    ];
    let rows: Vec<[String; 6]> = (c.samples.iter())
        .map(|s| {
            [
                s.reads
                    .map(crate::quick::guided::reads::words::reads_cell)
                    .unwrap_or_default(),
                percent(s.kept_quick),
                percent(s.kept_pipeline),
                percent(s.counted_quick),
                percent(s.aligned_pipeline),
                library_both(s.library_quick.as_deref(), s.library_pipeline.as_deref()),
            ]
        })
        .collect();
    let name_w = look::columns::column("Sample")
        .words(c.samples.iter().map(|s| &s.sample))
        .least(row_h * 4.0)
        .width();
    let widths: [f32; 6] = std::array::from_fn(|i| {
        let (title, least, _) = columns[i];
        look::columns::column(title)
            .digits(rows.iter().map(|row| &row[i]))
            .least(row_h * least)
            .width()
    });
    let bold_cell = |s: &str| cell_text(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let mut header = table_row(true, false).child(cell(name_w).child(bold_cell("Sample")));
    for ((title, _, number), width) in columns.into_iter().zip(widths) {
        let mut x = cell(width);
        if number {
            x = x.items_end();
        }
        header = header.child(x.child(bold_cell(title)));
    }
    let mut boxed = table_box().test_id("compare-samples").child(header);
    for (ix, (s, values)) in c.samples.iter().zip(rows).enumerate() {
        let mut r = table_row(false, ix % 2 == 1)
            .test_id(&format!("compare-sample-{ix}"))
            .child(cell(name_w).child(cell_text(s.sample.clone())));
        for (((_, _, number), width), value) in columns.into_iter().zip(widths).zip(values) {
            let mut x = cell(width);
            if number {
                x = x.items_end();
            }
            r = r.child(x.child(cell_text(value).tabular_nums()));
        }
        boxed = boxed.child(r);
    }
    scrolling_table(boxed, name_w + widths.iter().sum::<f32>())
}

/// A table row as tall as its wrapped words.
fn wrap_row(odd: bool) -> View {
    let p = gp();
    let r = view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::row()))
        .flex_shrink_0()
        .px(px(look::GAP_8))
        .border_b(px(look::HAIRLINE))
        .border_b_color(p.line);
    if odd {
        r.bg(p.ink(look::ROW_HOVER / 2.0))
    } else {
        r
    }
}

/// The genes that differ most, as mean counts, with why.
fn differ_table(c: &ReadsComparison) -> View {
    let row_h = look::row();
    let rows = differ_rows(&c.differ);
    let gene_w = look::columns::column("Gene")
        .words(rows.iter().map(|row| &row[0]))
        .least(row_h * 4.0)
        .width();
    let [quick_w, full_w] = [("Quick count", 1), ("Full pipeline", 2)].map(|(heading, i)| {
        look::columns::column(heading)
            .digits(rows.iter().map(|row| &row[i]))
            .least(row_h * 3.6)
            .width()
    });
    let bold_cell = |s: &str| cell_text(s.to_string()).font_weight(FontWeight::SEMIBOLD);
    let why = |s: String, header: bool| {
        let text_ = t(s);
        view()
            .flex_1()
            .min_w(px(0.0))
            .py(px(look::GAP_2))
            .child(if header {
                text_.font_weight(FontWeight::SEMIBOLD)
            } else {
                text_
            })
    };
    let mut boxed = table_box()
        .max_w(px(640.0))
        .test_id("compare-differ")
        .child(
            table_row(true, false)
                .child(cell(gene_w).child(bold_cell("Gene")))
                .child(cell(quick_w).items_end().child(bold_cell("Quick count")))
                .child(cell(full_w).items_end().child(bold_cell("Full pipeline")))
                .child(why("Why".into(), true)),
        );
    for (ix, [gene, quick, full, reason]) in rows.into_iter().enumerate() {
        boxed = boxed.child(
            wrap_row(ix % 2 == 1)
                .test_id(&format!("compare-differ-{ix}"))
                .child(cell(gene_w).child(cell_text(gene)))
                .child(
                    cell(quick_w)
                        .items_end()
                        .child(cell_text(quick).tabular_nums()),
                )
                .child(
                    cell(full_w)
                        .items_end()
                        .child(cell_text(full).tabular_nums()),
                )
                .child(why(reason, false)),
        );
    }
    boxed
}

/// The changed genes both ways, in each state.
fn changed(c: &ReadsComparison, now: u64, busy: bool, a: &CompareActions) -> View {
    let p = gp();
    let mut v = column().gap(px(look::GAP_6)).test_id("compare-changed");
    match &c.changed_state {
        ReadsCompareChangedState::WaitingForSettings => {
            v =
                v.child(view().child(
                    line(WAITING_FOR_SETTINGS, p.muted).max_w(|| px(look::reading_measure())),
                ));
        }
        ReadsCompareChangedState::Running { started_at } => {
            v = v.child(busy_line(changed_running(*started_at, now)));
        }
        ReadsCompareChangedState::Ready => {
            v = v.child(
                row().child(
                    small_button(COMPARE_CHANGED, Kind::Plain, !busy, act(&a.changed))
                        .test_id("compare-changed-start"),
                ),
            );
        }
        ReadsCompareChangedState::Failed { message } => {
            v = v
                .child(mark_line(GuidedOutcome::Warning, message.clone(), true))
                .child(
                    row().child(
                        small_button("Try Again", Kind::Plain, !busy, act(&a.changed))
                            .test_id("compare-changed-again"),
                    ),
                );
        }
        ReadsCompareChangedState::Done => {}
    }
    if let Some(found) = c
        .changed
        .as_ref()
        .filter(|_| c.changed_state == ReadsCompareChangedState::Done)
    {
        for comparison in &found.comparisons {
            v = v
                .child(sentence(changed_intro(comparison)))
                .child(
                    row()
                        .gap(px(look::GAP_6))
                        .child(text_tile(
                            "Found both ways",
                            crate::quick::guided::count(comparison.both as u64),
                            p.text,
                        ))
                        .child(text_tile(
                            "Only the quick count",
                            crate::quick::guided::count(comparison.only_quick as u64),
                            p.text,
                        ))
                        .child(text_tile(
                            "Only the full pipeline",
                            crate::quick::guided::count(comparison.only_pipeline as u64),
                            p.text,
                        )),
                )
                .child(sentence(changed_sentence(comparison)));
        }
    }
    v
}

fn bullets(lines: Vec<String>) -> View {
    let mut v = column().gap(px(look::GAP_4)).test_id("compare-expected");
    for l in lines {
        v = v.child(
            view()
                .flex_row()
                .items_start()
                .gap(px(look::GAP_6))
                .max_w(|| px(look::reading_measure()))
                .child(t("•"))
                .child(t(l).flex_1().min_w(px(0.0))),
        );
    }
    v
}

/// Both counts, side by side: the cards, per sample, per gene with the
/// figure and the genes that differ most, the changed genes, what is
/// expected to differ, no winner, and the report's tick.
pub fn section(page: ComparePage, a: &CompareActions) -> View {
    let p = gp();
    let c = page.comparison;
    let mut body = column()
        .gap(px(look::GAP_8))
        .test_id("compare")
        .child(heading(HEADING))
        .child(
            row()
                .items_start()
                .child(way_card(c, Way::Quick, page.busy, a))
                .child(way_card(c, Way::Pipeline, page.busy, a)),
        );
    if let Some(way) = page.chosen.filter(|way| in_use(c) == Some(*way)) {
        body = body.child(
            view()
                .test_id("compare-after")
                .child(line(after_line(way), p.muted).max_w(|| px(look::reading_measure()))),
        );
    }
    if let Some(error) = page.error {
        body = body.child(mark_line(GuidedOutcome::Warning, error.to_owned(), true));
    }
    body = body
        .child(sub(PER_SAMPLE))
        .child(sample_table(c))
        .child(sub(PER_GENE))
        .child(sentence(per_gene(&c.genes)));
    if let Some(agree) = agreement(c) {
        body = body.child(sentence(agree));
    }
    if let Some(figure) = page.figure {
        body = body.child(plot_grid(vec![figure]));
    } else if let Some(note) = &c.figure_note {
        body = body
            .child(view().child(line(note.clone(), p.muted).max_w(|| px(look::reading_measure()))));
    }
    if !c.differ.is_empty() {
        body = body
            .child(view().child(line(DIFFER, p.muted)))
            .child(differ_table(c));
    }
    let report = a.report.clone();
    body.child(sub(CHANGED))
        .child(changed(c, page.now, page.busy, a))
        .child(sub(EXPECTED))
        .child(bullets(expected(c)))
        .child(sentence(NO_WINNER))
        .child(view().child(line(saved(c), p.muted)))
        .child(view().child(
            checkbox(c.in_report, REPORT_TICK, move |on| report(on)).test_id("compare-report"),
        ))
}
