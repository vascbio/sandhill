//! Compare conditions in Python (`docs/design/single-cell-python-plan.md`,
//! phase 4 and the scCODA add-on; drawn as `compare` in `docs/design/ui/
//! single-cell-python/screens-page.html`): each sample's cells of a named
//! cell type added up and compared between conditions with PyDESeq2, a
//! line of text rather than a choice; the 10-cell and 2-sample rules; the
//! results by cell type; each sample's share of each cell type, without a
//! test unless the scCODA add-on tested it, in scCODA's own words.

use nsh_core::prelude::*;
use sandhill_proto::{GuidedStep, GuidedStepId, QuickComparison};
use serde::Deserialize;

use super::view::table_button;
use crate::look;
use crate::quick::guided::view::{
    Shown, bold, column, number_tile, result_table, row, step_figures, t,
};
use crate::quick::guided::{comparison_label, cutoffs_text, finished};
use crate::quick::single_cell::compare::{self, CompareEditor};
use crate::quick::view::{GUIDE_NUMBER_FIELD, field, gp, line, small_button};
use crate::welcome::widgets::Kind;
use crate::workbench::Workbench;

/// Change…'s line in place of a method choice (drawn).
pub const ONLY_METHOD: &str = "Method: PyDESeq2, the only one in Python.";
/// Where the shares test's table is, as Open Table names it in Python.
const SHARES_TABLE: &str = "pb_shares";

/// The test, said under the cutoffs (the handoff's method line, with R's
/// fewest cells).
pub fn method_line(min_cells: u32) -> String {
    format!(
        "PyDESeq2 (DESeq2 in Python, through OmicVerse), ~ condition; at least {min_cells} cells of a cell type in each sample used."
    )
}

/// One cell type of the result (`facts.cell_types[]`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CellType {
    pub cell_type: String,
    pub compared: bool,
    pub reason: Option<String>,
    pub comparisons: Vec<Comparison>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Comparison {
    #[serde(flatten)]
    pub pair: QuickComparison,
    pub file: String,
    pub table: String,
    pub up: u64,
    pub down: u64,
}

pub fn cell_types(step: &GuidedStep) -> Vec<CellType> {
    Vec::deserialize(&step.facts["cell_types"]).unwrap_or_default()
}

/// One row of scCODA's composition table (`facts.sccoda.rows[]`).
#[derive(Clone, Debug, Deserialize)]
pub struct ShareRow {
    pub cell_type: String,
    #[serde(flatten)]
    pub pair: QuickComparison,
    pub outcome: String,
    pub log2_fold_change: Option<f64>,
}

/// scCODA's rows when it tested the shares, else none.
pub fn share_rows(step: &GuidedStep) -> Vec<ShareRow> {
    if step.facts["shares_tested"].as_bool() != Some(true) {
        return Vec::new();
    }
    Vec::deserialize(&step.facts["sccoda"]["rows"]).unwrap_or_default()
}

/// A row's result in scCODA's words: "Credible change · log2 fold change
/// +0.84", "No credible change", "Reference cell type"; never a p-value.
pub fn share_outcome(row: &ShareRow) -> String {
    match row.outcome.as_str() {
        "credible_change" => match row.log2_fold_change {
            Some(change) => format!("Credible change · log2 fold change {change:+.2}"),
            None => "Credible change".into(),
        },
        "reference" => "Reference cell type".into(),
        _ => "No credible change".into(),
    }
}

/// A reason as a sentence of its own ("only 1 stimulated sample has 10 or
/// more of them" reads "Only 1 … of them.").
pub fn sentence_case(reason: &str) -> String {
    let reason = reason.trim().trim_end_matches('.');
    let mut chars = reason.chars();
    match chars.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

/// What to look at once it ran: the PyDESeq2 note when cell types were
/// compared (drawn); else the shares figure, unless scCODA tested it.
pub fn look_at(step: &GuidedStep) -> Option<&'static str> {
    if step.facts["status"] == "compared" {
        Some(
            "compare genes higher and lower in each cell type. The test is PyDESeq2's; R's DESeq2 on the same counts gives close but not identical numbers.",
        )
    } else if step.facts["shares_tested"].as_bool() == Some(true) {
        None
    } else {
        Some(
            "the shares figure shows how much of each sample belongs to each cell type, without a test.",
        )
    }
}

impl Workbench {
    /// Compare Conditions (or Show Cell Shares with a condition of one
    /// sample): PyDESeq2 on each sample's added-up counts.
    pub fn py_run_compare(&self) {
        if self.py_blocked(GuidedStepId::Compare)
            || self.guided_starts_again(Some(GuidedStepId::Compare), Self::py_run_compare)
        {
            return;
        }
        let Some(settings) = self
            .guide
            .sc
            .with_untracked(|sc| sc.compare.as_ref().map(|f| f.settings))
        else {
            return;
        };
        let Some(request) = self
            .with_quick_untracked(|q| compare::design(q).and_then(|d| d.python_request(settings)))
            .flatten()
        else {
            return;
        };
        self.sc_run_step(
            GuidedStepId::Compare,
            "Checking which samples can be compared…",
            request,
        );
    }
}

// ---- Drawing -------------------------------------------------------------------

/// The open Compare conditions step, from what it compares to its results.
pub fn compare_body(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let p = gp();
    let mut body = column();
    let Some(design) = compare::design(&s.q) else {
        return body;
    };
    let description = match design.description() {
        Ok(description) => description,
        Err(reason) => {
            return body.child(line(reason, p.muted).max_w(|| px(look::reading_measure())));
        }
    };
    let Some(form) = s.sc.compare.clone() else {
        return body;
    };
    let ran = finished(step.status);
    let shares_only = design.shares_only();
    if !ran || form.editor.is_some() {
        body = body.child(t(description).max_w(|| px(look::reading_measure())));
        if let Some(reason) = &shares_only {
            body = body.child(line(reason.clone(), p.warn).max_w(|| px(look::reading_measure())));
        } else {
            body = body.child(t(cutoffs_text(form.settings.cutoffs, false)));
            body = match &form.editor {
                Some(editor) => body.child(editor_view(&s.wb, editor, busy)),
                None => body.child(
                    line(method_line(form.settings.min_cells), p.muted)
                        .max_w(|| px(look::reading_measure())),
                ),
            };
        }
    }
    body
}

/// Change…: no method to choose (a line says so), the two cutoffs and the
/// fewest cells, then Cancel and Apply.
fn editor_view(wb: &Workbench, editor: &CompareEditor, busy: bool) -> View {
    let p = gp();
    let (cancel, apply) = (wb.clone(), wb.clone());
    let valid = editor.value().is_some();
    let number = |value: Signal<String>, id: &str| {
        field(value, "")
            .w(px(GUIDE_NUMBER_FIELD))
            .flex_shrink_0()
            .test_id(id)
    };
    column()
        .child(line(ONLY_METHOD, p.muted))
        .child(
            row()
                .gap(px(look::GAP_4))
                .child(t("Adjusted p below"))
                .child(number(editor.padj, "py-compare-padj"))
                .child(t("|log2 fold change| above"))
                .child(number(editor.lfc, "py-compare-lfc")),
        )
        .child(
            row()
                .child(t("Fewest cells of a cell type in a sample"))
                .child(number(editor.min_cells, "py-compare-min-cells")),
        )
        .child(
            row()
                .child(
                    small_button("Cancel", Kind::Plain, !busy, move || {
                        cancel.sc_close_compare_choices(false)
                    })
                    .test_id("py-compare-cancel"),
                )
                .child(
                    small_button("Apply", Kind::Primary, !busy && valid, move || {
                        apply.sc_close_compare_choices(true)
                    })
                    .test_id("py-compare-apply"),
                ),
        )
}

/// "Higher" and "Lower", in the R Guide's colours (drawn without a total).
fn higher_lower(up: u64, down: u64) -> View {
    let hex = |c: u32| rgb(c).to_hsla();
    let higher = AdaptiveColor::new(hex(0xe41a1c), hex(0xfb9a99));
    let lower = AdaptiveColor::new(hex(0x1f78b4), hex(0xa6cee3));
    row()
        .gap(px(look::GAP_6))
        .child(number_tile("Higher", up, higher))
        .child(number_tile("Lower", down, lower))
}

/// What Compare conditions found: what it says, the figures, the summary,
/// each cell type's changed genes (or why it wasn't compared), and the
/// shares, tested by scCODA or said to have no test.
pub fn compare_results(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let p = gp();
    let wb = &s.wb;
    let facts = &step.facts;
    let mut v = view()
        .gap(px(look::GAP_8))
        .min_w(px(0.0))
        .children(
            step.sentence
                .clone()
                .map(|text| view().child(t(text).max_w(|| px(look::reading_measure())))),
        )
        .children(step_figures(s, step, facts["status"] != "skipped"));
    if facts["status"] == "skipped" {
        return v;
    }
    if step.outputs.iter().any(|f| f == compare::SUMMARY_FILE) {
        v = v.child(result_table(
            "Comparison summary",
            table_button(wb, compare::SUMMARY, compare::SUMMARY_FILE, busy),
        ));
    }
    // With a condition of one sample, every type has the same reason, said
    // once in the sentence.
    if facts["status"] != "shares_only" {
        for cell_type in cell_types(step) {
            let mut group = view()
                .gap(px(look::GAP_4))
                .child(bold(cell_type.cell_type.clone()));
            if cell_type.compared {
                for c in cell_type.comparisons {
                    group = group
                        .child(line(comparison_label(&c.pair), p.muted))
                        .child(higher_lower(c.up, c.down))
                        .child(result_table(
                            "Changed genes",
                            table_button(wb, &c.table, &c.file, busy),
                        ));
                }
            } else {
                group = group.child(
                    line(
                        sentence_case(cell_type.reason.as_deref().unwrap_or("Not compared")),
                        p.muted,
                    )
                    .max_w(|| px(look::reading_measure())),
                );
            }
            v = v.child(group);
        }
    }
    v.children(shares(s, step, busy))
}

/// "Changes in cell type shares": scCODA's credible changes when it tested
/// them, else the figure's note that it has no test.
fn shares(s: &Shown, step: &GuidedStep, busy: bool) -> Option<View> {
    let p = gp();
    let note = step.facts["shares_note"].as_str()?;
    let mut v = view()
        .gap(px(look::GAP_4))
        .test_id("py-shares")
        .child(bold("Changes in cell type shares"))
        .child(line(note.to_owned(), p.muted).max_w(|| px(look::reading_measure())));
    let rows = share_rows(step);
    for r in &rows {
        v = v.child(
            view()
                .child(t(format!("{}: {}", r.cell_type, comparison_label(&r.pair))))
                .child(line(share_outcome(r), p.muted)),
        );
    }
    if !rows.is_empty()
        && let Some(file) = step.facts["sccoda"]["file"].as_str()
    {
        v = v.child(result_table(
            "Changes in cell type shares",
            table_button(&s.wb, SHARES_TABLE, file, busy),
        ));
    }
    Some(v)
}

#[cfg(test)]
mod tests;
