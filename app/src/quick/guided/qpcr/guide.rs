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
    // A step's saved figures, each with Options… (figure-options-plan).
    let figures = crate::quick::guided::view::step_figures(s, step, false);
    with_page(s, |page| match step.id {
        GuidedStepId::Plates => pages::plates_body(page, &d),
        GuidedStepId::Targets => pages::targets_body(page, &d),
        GuidedStepId::Samples => pages::samples_body(page, &d),
        GuidedStepId::WellChecks => pages::wells_body(page, &d),
        GuidedStepId::ReferenceGenes => answer_pages::references_body(page, &d, figures),
        GuidedStepId::CompareGroups => answer_pages::compare_body(page, &d, figures),
        _ => view(),
    })
}

/// The open step's footer; the Report's is the Guide's own.
pub fn footer(s: &Shown, step: &GuidedStep) -> Option<View> {
    if matches!(step.id, GuidedStepId::Report | GuidedStepId::Design) {
        return None;
    }
    if s.analysis.waits_for_bench_data() {
        return Some(crate::quick::guided::design::bench::waiting_footer(s));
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
