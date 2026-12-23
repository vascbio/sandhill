//! The Python Guide's step pages, as drawn in
//! `docs/design/ui/single-cell-python/screens-page.html` (its `G`): the R
//! Guide's own parts (title, checks, tiles, figures, the footer) with
//! OmicVerse's steps.

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedOutcome, GuidedStatus, GuidedStep, GuidedStepId, SC_PYTHON_MARKERS, ScPythonQualityMode,
};

use super::{
    Block, MARKERS_CAUTION, PyCutoffFields, PyForm, QualityTable, REPAIR, block, explanation,
    look_at, modes_line, own_environment_note, quality_table, resolution_text, rules,
    samples as quality_samples,
};
use crate::look;
use crate::quick::guided::copying::copies;
use crate::quick::guided::view::{
    Shown, beside_notes, bold, column, input_problems, look_at_note, number_tile, preview, prose,
    result_table, row, sample_checks, step_figures, step_title, t, text_tile,
};
use crate::quick::guided::{ai_work, finished};
use crate::quick::single_cell::{input_names, organism, read_samples, ready_before};
use crate::quick::view::{GUIDE_NUMBER_FIELD, field, gp, line, pill, small_button};
use crate::welcome::widgets::{self, Kind};
use crate::workbench::Workbench;

/// The open step of a Python analysis: its title; why it stopped or can't
/// run, in red, with the way to R and Python; what it is for; its rules
/// and choices; what it makes, or what it found beside its checks.
pub fn step_body(s: &Shown, step: &GuidedStep) -> View {
    let q = &s.q;
    let id = step.id;
    let ran = finished(step.status);
    let busy = s.busy();
    if ran {
        s.wb.sync_guide_figures(step);
    }
    let form = s.sc.py.clone();
    let doublets = form.as_ref().is_none_or(|f| f.cutoffs.doublets);
    let mut page = column().child(step_title(s, id));
    // A step an agent asked to run waits here for the analyst's Run, on the
    // card its conversation shows too, as in R.
    page = page.children(ai_work::card(&s.wb, Some(id), None));
    page = page.children(stopped(s, id, doublets));
    // The Report keeps what it is for once written (drawn).
    if !ran || id == GuidedStepId::Report {
        page =
            page.child(prose(explanation(id).unwrap_or_else(|| {
                crate::quick::guided::view::explanation(id, true)
            })));
    }
    if id == GuidedStepId::Samples && s.links.status.linked {
        page = page.child(line(
            "Your files stay where they are: data/ links to them. Moving or deleting them stops this analysis.",
            gp().muted,
        ));
    }
    page = page.children(input_problems(s));
    let Some(form) = form else {
        return page;
    };
    // As in R: a step whose earlier steps haven't run shows no choices.
    let choices = if ran {
        q.guide_choices == Some(id)
    } else {
        ready_before(&s.analysis, id)
    };
    match id {
        GuidedStepId::Samples => page.child(samples(s, step, busy)),
        GuidedStepId::Quality => {
            page = page.child(t(rules(&form.cutoffs)).max_w(|| px(look::reading_measure())));
            if let Some(fields) = &form.cutoff_fields {
                page = page.child(cutoffs_form(&s.wb, fields, busy));
            }
            if ran {
                with_notes(s, page, quality_results(s, step), step)
            } else {
                before_run(s, page, step)
            }
        }
        GuidedStepId::Normalise => {
            if choices {
                page = page.child(normalise_form(s, &form, busy));
            }
            if ran {
                with_notes(s, page, normalise_results(s, step), step)
            } else {
                before_run(s, page, step)
            }
        }
        GuidedStepId::Clusters => {
            if choices {
                page = page.child(clusters_form(&s.wb, &form, busy));
            }
            if ran {
                with_notes(s, page, clusters_results(s, step), step)
            } else {
                before_run(s, page, step)
            }
        }
        // Wilcoxon only, so nothing to choose; the caution before and after.
        GuidedStepId::Markers => {
            page =
                page.child(line(MARKERS_CAUTION, gp().muted).max_w(|| px(look::reading_measure())));
            if ran {
                with_notes(s, page, markers_results(s, step, busy), step)
            } else {
                before_run(s, page, step)
            }
        }
        // Names as typed, with SCSA's and the AI helper's suggestions.
        GuidedStepId::Names => {
            if choices {
                page = page.child(super::names::names_form(s, busy));
            }
            if ran {
                with_notes(s, page, super::names::names_results(s, step, busy), step)
            } else {
                before_run(s, page, step)
            }
        }
        // What it compares, the cutoffs and PyDESeq2 as a line; Change…
        // without a method; the results by cell type and the shares.
        GuidedStepId::Compare => {
            page = page.child(super::compare::compare_body(s, step, busy));
            if ran {
                with_notes(
                    s,
                    page,
                    super::compare::compare_results(s, step, busy),
                    step,
                )
            } else {
                before_run(s, page, step)
            }
        }
        // The libraries by name and year, the download said before Run.
        GuidedStepId::Pathways => {
            page = page.child(super::pathways::pathways_body(s, step, busy));
            if ran {
                with_notes(
                    s,
                    page,
                    super::pathways::pathways_results(s, step, busy),
                    step,
                )
            } else {
                before_run(s, page, step)
            }
        }
        // As in R: the file written, Open, Show the HTML in Finder, and the
        // figures added from a notebook; then the methods as the report
        // writes them, and what the step makes.
        GuidedStepId::Report => page
            .children(crate::quick::guided::view::report_files(s, step))
            .children(ai_work::figures(&s.wb))
            .children(methods_box(step))
            .child(preview(s, id)),
        // Compare conditions onward: the footer says they aren't ready yet.
        _ => page,
    }
}

/// What a step downloads once, said before it does: folded inside the step.
pub fn download_note(words: String) -> View {
    view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_6))
        .child(
            view()
                .flex_none()
                .mt(px(look::GAP_2))
                .child(crate::icons::icon(
                    "doc.download",
                    look::icon_small,
                    gp().muted,
                )),
        )
        .child(
            t(words)
                .flex_1()
                .min_w(px(0.0))
                .max_w(|| px(look::reading_measure())),
        )
}

/// Why the step stopped or can't run, under the title in red, and the way
/// to R and Python when a package, OmicVerse's version or Python itself
/// is what's missing.
fn stopped(s: &Shown, id: GuidedStepId, doublets: bool) -> Option<View> {
    let p = gp();
    let q = &s.q;
    // Stopped with Stop (`guided::stopped::Halted`): no error, in grey.
    if !q.stopped.is_some_and(|stopped| stopped.shows_on(id))
        && let Some(halted) = q.halted.filter(|halted| halted.shows_on(id))
    {
        return Some(
            column().child(line(halted.page(), p.muted).max_w(|| px(look::reading_measure()))),
        );
    }
    let (text, offer) = if let Some(halted) = q.stopped.filter(|halted| halted.shows_on(id)) {
        // Python itself stopped while the step ran (`guided::stopped`).
        (halted.page(), false)
    } else if let Some(error) = &q.error {
        let problem = q.problem.as_ref();
        let mut text = error.clone();
        // The pinned environment's doublet finder couldn't start (drawn).
        if problem.is_some_and(|p| p.doublet_fallback.is_some()) {
            text = format!("{text} {REPAIR}");
        }
        if !q.missing_packages.is_empty()
            && let Some(note) = own_environment_note(&q.python, q.missing_packages.len())
        {
            text = format!("{text} {note}");
        }
        let offer = problem
            .is_some_and(|p| !p.missing_packages.is_empty() || p.python_compatibility.is_some());
        (text, offer)
    } else {
        let blocked = block(&q.python, id, doublets)?;
        let mut text = blocked.text();
        if let Block::Missing(packages) = &blocked
            && let Some(note) = own_environment_note(&q.python, packages.len())
        {
            text = format!("{text} {note}");
        }
        (text, true)
    };
    let mut v = column().child(line(text, p.err).max_w(|| px(look::reading_measure())));
    if offer {
        // The project's device's R and Python.
        let host = s.wb.host.clone();
        v = v.child(
            row().child(
                small_button("Open R and Python", Kind::Plain, true, move || {
                    crate::welcome::show_page_on(crate::welcome::Page::Ready, &host)
                })
                .test_id("py-open-ready"),
            ),
        );
    }
    Some(v)
}

/// Before a run: the problems it found last time, then what it makes;
/// "Finish the earlier steps first." while they haven't run (as in R).
/// Who ran it before comes first, for a step that is out of date.
fn before_run(s: &Shown, page: View, step: &GuidedStep) -> View {
    let problems: Vec<_> = step
        .checks
        .iter()
        .filter(|c| c.outcome != GuidedOutcome::Pass)
        .cloned()
        .collect();
    page.children(ai_work::history(step, &s.wb))
        .children(
            (step.status != GuidedStatus::OutOfDate && !problems.is_empty())
                .then(|| sample_checks(&problems)),
        )
        .child(preview(s, step.id))
        .children(
            (!ready_before(&s.analysis, step.id))
                .then(|| line("Finish the earlier steps first.", gp().muted)),
        )
}

/// What a step found, beside its checks (word for word, problems first),
/// what to look at and who ran it, which start beside the title; one under
/// the other when the step is narrow (`beside_notes`, as in R).
fn with_notes(s: &Shown, page: View, results: View, step: &GuidedStep) -> View {
    let notes = view()
        .min_w(px(0.0))
        .gap(px(look::GAP_8))
        .children((!step.checks.is_empty()).then(|| sample_checks(&step.checks)))
        .children(look_at(step).map(look_at_note))
        .children(ai_work::history(step, &s.wb));
    beside_notes(s.notes_beside(), page, results, notes)
}

fn results() -> View {
    view().gap(px(look::GAP_8)).min_w(px(0.0))
}

fn sentence(step: &GuidedStep) -> Option<View> {
    step.sentence
        .clone()
        .map(|text| view().child(t(text).max_w(|| px(look::reading_measure()))))
}

// ---- Your samples --------------------------------------------------------------

/// Your samples: Read Samples, then the checks (the app's and the
/// background program's, word for word), the samples and their
/// conditions, the organism the gene names show and what was read.
fn samples(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let p = gp();
    let read = read_samples(step);
    let mut body = column();
    if let Some(problem) = &s.sc.sheet_error {
        body = body.child(line(problem.clone(), p.warn));
    }
    if read.is_empty() {
        let blocked = block(&s.q.python, GuidedStepId::Samples, true).is_some();
        return if blocked || s.q.not_ready {
            body
        } else if busy || s.sc.sheet_loading {
            body.child(line("Reading the Cell Ranger samples...", p.muted))
        } else {
            let wb = s.wb.clone();
            body.child(
                row().child(
                    small_button("Read Samples", Kind::Primary, true, move || wb.sc_read())
                        .test_id("sc-read-samples"),
                ),
            )
        };
    }
    let checks = s.wb.sc_sample_checks();
    if !checks.is_empty() {
        body = body.child(sample_checks(&checks));
    }
    let rows: Vec<_> = read
        .iter()
        .map(|r| (r.sample.clone(), Some((r.cells, r.genes))))
        .collect();
    body.child(crate::quick::samples::view::your_samples(
        &s.wb,
        &s.q,
        column(),
        &rows,
        None,
        true,
        busy,
        s.step_width(),
    ))
    .child(line(organism(step, &read, &s.q.card), p.muted))
    .children(sentence(step))
}

// ---- Quality check ----------------------------------------------------------------

/// Change…: Fixed cutoffs or Deviations in each sample, the three
/// numbers, Remove doublets; hemoglobin and ribosomal shares are shown,
/// never used (no Remove red blood cells).
fn cutoffs_form(wb: &Workbench, fields: &PyCutoffFields, busy: bool) -> View {
    let p = gp();
    let mut modes = row().gap(px(look::GAP_4));
    for (mode, label, id) in [
        (
            ScPythonQualityMode::Fixed,
            "Fixed cutoffs",
            "py-cutoffs-fixed",
        ),
        (
            ScPythonQualityMode::Mads,
            "Deviations in each sample",
            "py-cutoffs-mads",
        ),
    ] {
        let pick = wb.clone();
        modes = modes.child(
            pill(label, fields.mode == mode, move || {
                if !busy {
                    pick.py_cutoffs_mode(mode)
                }
            })
            .test_id(id),
        );
    }
    let valid = fields.value().is_some();
    let (doublets, cancel, apply) = (wb.clone(), wb.clone(), wb.clone());
    column()
        .child(modes)
        .child(line(modes_line(), p.muted).max_w(|| px(look::reading_measure())))
        .child(
            row()
                .child(number_field(
                    "Fewest counts",
                    fields.min_counts,
                    busy,
                    "py-counts",
                    || {},
                ))
                .child(number_field(
                    "Fewest genes",
                    fields.min_genes,
                    busy,
                    "py-genes",
                    || {},
                )),
        )
        .child(number_field(
            "Most % mitochondrial",
            fields.max_mito,
            busy,
            "py-mito",
            || {},
        ))
        .child(
            row().child(t("Remove doublets")).child(
                widgets::switch(fields.doublets, !busy, "Remove doublets", move |on| {
                    doublets.py_change_cutoffs(|f| f.doublets = on)
                })
                .test_id("py-doublets"),
            ),
        )
        .child(line(
            "% hemoglobin and % ribosomal are shown for each sample; OmicVerse removes neither.",
            p.muted,
        ))
        .child(
            row()
                .child(
                    small_button("Cancel", Kind::Plain, true, move || {
                        cancel.py_close_cutoffs(false)
                    })
                    .test_id("py-cutoffs-cancel"),
                )
                .child(
                    small_button("Apply Cutoffs", Kind::Primary, !busy && valid, move || {
                        apply.py_close_cutoffs(true)
                    })
                    .test_id("py-cutoffs-apply"),
                ),
        )
}

/// What the Quality check found: the cells read, kept and removed, what
/// it says, OmicVerse's figures and each sample's table.
fn quality_results(s: &Shown, step: &GuidedStep) -> View {
    let p = gp();
    let facts = &step.facts;
    let n = |key: &str| facts[key].as_u64().unwrap_or(0);
    let method = facts["doublet_method_label"].as_str().unwrap_or_default();
    let mut tables = view().gap(px(look::GAP_8)).max_w(px(480.0));
    for sample in quality_samples(step) {
        tables = tables.child(sample_table(&quality_table(&sample, method)));
    }
    results()
        .child(
            row()
                .gap(px(look::GAP_6))
                .child(number_tile("Cells read", n("cells"), p.text))
                .child(number_tile("Cells kept", n("kept"), p.ok))
                .child(number_tile("Cells removed", n("removed"), p.text)),
        )
        .children(sentence(step))
        .children(step_figures(s, step, true))
        .child(tables.test_id("py-quality-tables"))
        .child(line(
            "A cell can be counted under more than one reason.",
            p.muted,
        ))
}

/// One sample's table: its line, the reasons with what each removed and
/// its cutoff, then the read shares.
fn sample_table(table: &QualityTable) -> View {
    let (header, reasons) = (
        ["Reason".to_owned(), "Removed".into(), "Cutoff".into()],
        &table.reasons,
    );
    let mut v = copies(view())
        .gap(px(look::GAP_2))
        .child(table_row(&header, true));
    for cells in reasons {
        v = v.child(table_row(cells, false));
    }
    for (ix, cells) in table.shares.iter().enumerate() {
        v = v.child(table_row(cells, ix == 0));
    }
    view()
        .gap(px(look::GAP_2))
        .child(bold(table.title.clone()))
        .child(v)
}

fn table_row(cells: &[String; 3], header: bool) -> View {
    let p = gp();
    let label = if header {
        line(cells[0].clone(), p.muted)
    } else {
        t(cells[0].clone())
    };
    view()
        .flex_row()
        .gap(px(look::GAP_8))
        .child(label.flex_1().min_w(px(0.0)))
        .child(
            line(cells[1].clone(), p.muted)
                .flex_1()
                .min_w(px(0.0))
                .text_right(),
        )
        .child(
            line(cells[2].clone(), p.muted)
                .flex_1()
                .min_w(px(0.0))
                .text_right(),
        )
}

// ---- Normalise and Clusters ----------------------------------------------------------

/// Normalise's choices: variable genes, PCA dimensions and, with several
/// samples, Correct for Sample Differences.
fn normalise_form(s: &Shown, form: &PyForm, busy: bool) -> View {
    let p = gp();
    let wb = &s.wb;
    let (genes, dims, harmony) = (wb.clone(), wb.clone(), wb.clone());
    let mut v = column()
        .child(number_field(
            "Variable genes",
            form.variable_genes,
            busy,
            "py-variable-genes",
            move || genes.py_settings_changed(),
        ))
        .child(
            line(
                "The genes that vary most between cells, found with Pearson residuals; PCA is computed from them. Every gene is kept for later steps.",
                p.muted,
            )
            .max_w(|| px(look::reading_measure())),
        )
        .child(number_field(
            "PCA dimensions",
            form.dims,
            busy,
            "py-dims",
            move || dims.py_settings_changed(),
        ))
        .child(line(
            "More dimensions keep finer differences; fewer keep the strongest.",
            p.muted,
        ));
    if input_names(&s.q).nth(1).is_some() {
        v = v
            .child(
                widgets::enabled(
                    widgets::checkbox(
                        form.integrate,
                        "Correct for Sample Differences",
                        move |on| harmony.py_set_integration(on),
                    ),
                    !busy,
                )
                .test_id("py-integrate"),
            )
            .child(line(
                "Uses Harmony to join samples before clustering.",
                p.muted,
            ));
    }
    v
}

fn normalise_results(s: &Shown, step: &GuidedStep) -> View {
    let p = gp();
    let n = |key: &str| step.facts[key].as_u64().unwrap_or(0);
    results()
        .child(
            row()
                .gap(px(look::GAP_6))
                .child(number_tile("Variable genes", n("variable_genes"), p.text))
                .child(number_tile("Dimensions", n("dims"), p.text))
                .child(number_tile("Genes kept", n("genes"), p.text)),
        )
        .children(sentence(step))
        .children(step_figures(s, step, true))
}

/// Clusters' choice: Choose Automatically or Set It with a resolution.
fn clusters_form(wb: &Workbench, form: &PyForm, busy: bool) -> View {
    let p = gp();
    let mut choice = row().child(t("Resolution"));
    let mut pills = row().gap(px(look::GAP_4));
    for (automatic, label, id) in [
        (true, "Choose Automatically", "py-resolution-auto"),
        (false, "Set It", "py-resolution-set"),
    ] {
        let pick = wb.clone();
        pills = pills.child(
            pill(label, form.automatic == automatic, move || {
                if !busy {
                    pick.py_set_automatic(automatic)
                }
            })
            .test_id(id),
        );
    }
    choice = choice.child(pills);
    if !form.automatic {
        let (value, changed) = (form.resolution, wb.clone());
        let input = field(value, "")
            .w(px(GUIDE_NUMBER_FIELD))
            .flex_shrink_0()
            .test_id("py-resolution")
            .on_change(move |text: &str| {
                value.set(text.to_string());
                changed.py_settings_changed();
            });
        choice = choice.child(if busy {
            view().opacity(0.5).disabled(true).child(input)
        } else {
            view().child(input)
        });
    }
    column().child(choice).child(
        line(
            "Choose Automatically tries resolutions from 0.2 to 1.5 and keeps the one whose clusters hold together best when the cells are resampled. Higher resolution makes more, smaller clusters.",
            p.muted,
        )
        .max_w(|| px(look::reading_measure())),
    )
}

fn clusters_results(s: &Shown, step: &GuidedStep) -> View {
    let p = gp();
    let facts = &step.facts;
    let n = |key: &str| facts[key].as_u64().unwrap_or(0);
    let resolution = facts["resolution"]
        .as_f64()
        .map(resolution_text)
        .unwrap_or_default();
    let label = if facts["resolution_mode"] == "automatic" {
        "Resolution, chosen"
    } else {
        "Resolution"
    };
    results()
        .child(
            row()
                .gap(px(look::GAP_6))
                .child(number_tile("Clusters", n("cluster_count"), p.text))
                .child(number_tile("Cells", n("cells"), p.text))
                .child(text_tile(label, resolution, p.text)),
        )
        .children(sentence(step))
        .children(step_figures(s, step, true))
}

// ---- Report ---------------------------------------------------------------------

/// The methods the report wrote, from the record (the version, the
/// environment, CPU mode, the privacy block, and "Protection not
/// confirmed…" when it applies), paragraph by paragraph.
fn methods_box(step: &GuidedStep) -> Option<View> {
    let p = gp();
    let methods = step.methods.as_deref().filter(|_| finished(step.status))?;
    let mut b = view()
        .max_w(|| px(look::reading_measure()))
        .gap(px(look::GAP_4))
        .px(px(look::GAP_12))
        .py(px(look::GAP_8))
        .border(px(look::HAIRLINE))
        .border_color(p.line)
        .rounded(px(look::CONTROL_RADIUS))
        .test_id("py-report-methods")
        .child(bold(super::METHODS_TITLE));
    for paragraph in methods
        .split("\n\n")
        .map(str::trim)
        .filter(|m| !m.is_empty())
    {
        b = b.child(line(paragraph.to_owned(), p.muted));
    }
    Some(b)
}

// ---- Marker genes ----------------------------------------------------------------

/// What Marker genes found: the marker rows, what it says, OmicVerse's dot
/// plot and the table.
fn markers_results(s: &Shown, step: &GuidedStep, busy: bool) -> View {
    let p = gp();
    let rows = step.facts["rows"].as_u64().unwrap_or(0);
    let mut v = results()
        .child(row().child(number_tile("Marker rows", rows, p.text)))
        .children(sentence(step))
        .children(step_figures(s, step, true));
    if step.outputs.iter().any(|f| f == SC_PYTHON_MARKERS) {
        v = v.child(result_table(
            "Marker genes",
            table_button(&s.wb, "sc_markers", SC_PYTHON_MARKERS, busy),
        ));
    }
    v
}

/// Open Table for a table a Python step saved: read from its file into
/// the Python session, then shown in the data explorer.
pub fn table_button(wb: &Workbench, table: &str, file: &str, busy: bool) -> View {
    let id = format!("py-open-table-{table}");
    let (wb, table, file) = (wb.clone(), table.to_owned(), file.to_owned());
    small_button("Open Table", Kind::Plain, !busy, move || {
        wb.py_open_table(table.clone(), file.clone())
    })
    .test_id(&id)
}

/// A labelled number field; `changed` runs as it is typed in.
fn number_field(
    label: &'static str,
    value: Signal<String>,
    disabled: bool,
    id: &str,
    changed: impl Fn() + 'static,
) -> View {
    let input = field(value, "")
        .w(px(GUIDE_NUMBER_FIELD))
        .flex_shrink_0()
        .test_id(id)
        .on_change(move |s: &str| {
            value.set(s.to_string());
            changed();
        });
    row().child(t(label)).child(if disabled {
        view().opacity(0.5).disabled(true).child(input)
    } else {
        view().child(input)
    })
}
