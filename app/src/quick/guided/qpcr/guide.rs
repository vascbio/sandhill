//! The RT-qPCR steps inside the Guide's frame (`quick::guided::view`):
//! the step list's lines, each step's page and footer; the Report is the
//! Bulk Guides' own page.

use nsh_core::prelude::*;
use sandhill_proto::{GuidedStatus, GuidedStep, GuidedStepId};

use super::answer_pages;
use super::pages::{self, Page};
use crate::quick::guided::images::view::Do;
use crate::quick::guided::view::Shown;

/// What each step is for, on its line before it runs.
pub fn purpose(id: GuidedStepId) -> &'static str {
    match id {
        GuidedStepId::Plates => "which well holds which sample and target",
        GuidedStepId::Targets => "genes of interest and reference genes",
        GuidedStepId::Samples => "the groups and anything else that differs",
        GuidedStepId::WellChecks => "wells that disagree, and the blanks",
        GuidedStepId::ReferenceGenes => "are they steady across the groups",
        GuidedStepId::CompareGroups => "fold changes, tests and figures",
        GuidedStepId::Report => "figures, tables, methods and the MIQE list",
        _ => "",
    }
}

/// The steps whose figures R draws.
fn draws(id: GuidedStepId) -> bool {
    matches!(
        id,
        GuidedStepId::ReferenceGenes | GuidedStepId::CompareGroups
    )
}

/// Whether R works for a step, or starts for one that waits for it. R
/// starting with nothing waiting yet keeps no one from going on.
fn drawing(s: &Shown) -> bool {
    let step = crate::quick::guided::running::running_step(&s.q);
    s.q.busy.is_some() && (step.is_some() || s.q.rerun.is_some())
}

/// Runs `f` with the page values for this drawing.
pub fn with_page<R>(s: &Shown, f: impl FnOnce(&Page) -> R) -> Option<R> {
    let qpcr = s.analysis.qpcr.as_deref()?;
    let g = s.wb.guide.qpcr.get();
    let page = Page {
        analysis: &s.analysis,
        qpcr,
        g: &g,
        wide: s.notes_beside(),
    };
    Some(f(&page))
}

/// A step's line in the step list, and how its mark shows.
pub fn rail_line(s: &Shown, step: &GuidedStep) -> Option<(GuidedStatus, String)> {
    if step.status == GuidedStatus::OutOfDate {
        return Some((step.status, "Out of date: continue it again".into()));
    }
    let done = crate::quick::guided::finished(step.status);
    if step.id == GuidedStepId::Plates && s.analysis.waits_for_bench_data() {
        return Some((
            step.status,
            crate::quick::guided::design::bench::WAITING_QPCR.into(),
        ));
    }
    let line = match (step.id, done) {
        (GuidedStepId::Plates, false) => s
            .analysis
            .qpcr
            .as_deref()
            .filter(|q| !q.plates.is_empty())
            .map(super::pages::summary_rail)
            .unwrap_or_else(|| purpose(step.id).into()),
        (_, true) => step
            .sentence
            .clone()
            .unwrap_or_else(|| purpose(step.id).into()),
        _ => purpose(step.id).into(),
    };
    Some((step.status, line))
}

/// The open step's page; the Report's is the Guide's own.
pub fn body(s: &Shown, step: &GuidedStep) -> Option<View> {
    // Experiment design is the Guide's own page (phase 5).
    if matches!(step.id, GuidedStepId::Report | GuidedStepId::Design) {
        return None;
    }
    // A plan waits for its data on every later step.
    if s.analysis.waits_for_bench_data() {
        return Some(crate::quick::guided::design::bench::waiting_body(s, step));
    }
    let d = Do(Some(s.wb.clone()));
    // The page shows its figures itself: read them as soon as they are
    // saved.
    s.wb.sync_guide_figures(step);
    // A step's saved figures, each with Options… (figure-options-plan).
    let figures = crate::quick::guided::view::step_figures(s, step, false);
    let history = crate::quick::guided::ai_work::history(step, &s.wb);
    with_page(s, |page| match step.id {
        GuidedStepId::Plates => pages::plates_body(page, &d),
        GuidedStepId::Targets => pages::targets_body(page, &d),
        GuidedStepId::Samples => pages::samples_body(page, &d),
        GuidedStepId::WellChecks => pages::wells_body(page, &d),
        GuidedStepId::ReferenceGenes => {
            answer_pages::references_body(page, &d, figures, drawing(s))
        }
        GuidedStepId::CompareGroups => answer_pages::compare_body(page, &d, figures, history),
        _ => view(),
    })
}

/// The open step's footer; the Report's is the Guide's own, and so is
/// Reference genes' and Compare groups' while R runs or says what went wrong,
/// as in Western blot (Juanjose, 2026-12-22), and when R stopped, was stopped
/// or isn't there.
pub fn footer(s: &Shown, step: &GuidedStep) -> Option<View> {
    if matches!(step.id, GuidedStepId::Report | GuidedStepId::Design) {
        return None;
    }
    if s.analysis.waits_for_bench_data() {
        return Some(crate::quick::guided::design::bench::waiting_footer(s));
    }
    if draws(step.id)
        && (drawing(s)
            || s.q.error.is_some()
            || s.q.stopped.is_some_and(|stopped| stopped.shows_on(step.id))
            || s.q.halted.is_some_and(|halted| halted.shows_on(step.id)))
    {
        return None;
    }
    let d = Do(Some(s.wb.clone()));
    with_page(s, |page| match step.id {
        GuidedStepId::Plates => pages::plates_footer(page, &d),
        GuidedStepId::Targets => pages::targets_footer(page, &d),
        GuidedStepId::Samples => pages::samples_footer(page, &d),
        GuidedStepId::WellChecks => pages::wells_footer(page, &d),
        GuidedStepId::ReferenceGenes => answer_pages::references_footer(page, &d),
        GuidedStepId::CompareGroups => answer_pages::compare_footer(page, &d),
        _ => view(),
    })
}

/// Compare groups' way on in the shared footer, after R said what went
/// wrong, stopped or was stopped: its comparison run again, starting R when
/// it isn't there. Reference genes' is on its page (Draw the Figures).
pub fn run_again(s: &Shown, step: &GuidedStep) -> View {
    use crate::quick::guided::finished;
    use crate::welcome::widgets::Kind;
    let wb = s.wb.clone();
    let ran = finished(step.status);
    let ready = s
        .analysis
        .qpcr
        .as_deref()
        .is_some_and(|qpcr| qpcr.references.is_some());
    crate::quick::view::small_button(
        if ran || step.status == GuidedStatus::OutOfDate {
            "Run Again"
        } else {
            "Compare the Groups"
        },
        if ran { Kind::Plain } else { Kind::Primary },
        ready && s.q.busy.is_none() && s.q.guide_draft.is_none(),
        move || wb.qpcr_compare(None),
    )
    .test_id("guided-run")
}

/// The Report's raw curves (phase 5, Q1163, drawing `report-rdes`): each
/// plate's RDES table with Open, and how to export the curves when an
/// export had none. From the record, once Your plates was continued.
pub fn raw_curves(s: &Shown) -> Option<View> {
    use crate::quick::guided::images::view::card;
    use crate::quick::guided::view::{bold, column, prose, row};
    use crate::quick::view::{gp, heading, line, small_button};
    let qpcr = s.analysis.qpcr.as_deref()?;
    if qpcr.raw_curves.is_empty() {
        return None;
    }
    let p = gp();
    let mut out = column()
        .gap(px(crate::look::GAP_6))
        .test_id("qpcr-raw-curves")
        .child(heading("The raw curves"))
        .child(prose(
            "Each well\u{2019}s fluorescence, cycle by cycle, kept as an RDES table: one row a well with its sample, target, type and Cq, then a column a cycle. The methods say where the tables are and what the values are; Sandhill doesn\u{2019}t fit the curves again.",
        ));
    let plate = |id: &str| {
        qpcr.plates
            .iter()
            .position(|p| p.id == id)
            .map_or_else(|| id.to_string(), |i| format!("plate {}", i + 1))
    };
    for c in qpcr.raw_curves.iter().filter(|c| c.file.is_some()) {
        let file = c.file.clone().unwrap_or_default();
        let wb = s.wb.clone();
        let open = file.clone();
        out = out.child(
            row()
                .gap(px(crate::look::GAP_8))
                .child(crate::icons::icon(
                    "table",
                    crate::look::icon_small,
                    p.muted,
                ))
                .child(bold(file.clone()))
                .child(line(
                    format!(
                        "{}: {} wells, {} cycles",
                        plate(&c.plate),
                        c.wells,
                        c.cycles
                    ),
                    p.muted,
                ))
                .child(
                    small_button(
                        "Open",
                        crate::welcome::widgets::Kind::Plain,
                        true,
                        move || wb.open_file(open.clone()),
                    )
                    .test_id("qpcr-raw-curves-open"),
                ),
        );
    }
    let missing: Vec<String> = qpcr
        .raw_curves
        .iter()
        .filter(|c| c.file.is_none())
        .map(|c| plate(&c.plate))
        .collect();
    if !missing.is_empty() {
        out = out.child(
            card("When an export has no curves", 420.0).child(line(
                format!(
                    "{} {} no curves in {}. A CFX\u{2019}s Quantification Cq Results hold only the Cq: in CFX Maestro, Export, All Data Sheets writes the Amplification Results beside them; then Read Again on Your plates.",
                    missing.join(", "),
                    if missing.len() == 1 { "has" } else { "have" },
                    if missing.len() == 1 { "its export" } else { "their exports" }
                ),
                p.muted,
            )),
        );
    }
    Some(out)
}
