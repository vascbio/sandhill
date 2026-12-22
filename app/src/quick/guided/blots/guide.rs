//! The Western blot steps inside the Guide's frame (`quick::guided::view`):
//! the step list's lines, each step's page and footer (the Report's is the
//! Guide's own), the header's facts.

use nsh_core::prelude::*;
use sandhill_proto::{GuidedStatus, GuidedStep, GuidedStepId};

use super::pages::{self, Page};
use super::{answer_pages, blot};
use crate::quick::guided::images::view::Do;
use crate::quick::guided::view::Shown;

/// What each step is for, on its line before it runs.
pub fn purpose(id: GuidedStepId) -> &'static str {
    match id {
        GuidedStepId::Blots => "the imager’s pictures, and what each shows",
        GuidedStepId::Lanes => "which lane holds which sample",
        GuidedStepId::Samples => "the groups and anything else that differs",
        GuidedStepId::Bands => "each band’s number, after its background",
        GuidedStepId::Normalise => "even out the loading",
        GuidedStepId::CompareGroups => "one value per sample, tests and figures",
        GuidedStepId::Report => "figures, tables, methods and the uncropped blots",
        _ => "",
    }
}

/// Runs `f` with the page values for this drawing.
pub fn with_page<R>(s: &Shown, f: impl FnOnce(&Page) -> R) -> Option<R> {
    let blots = s.analysis.blots.as_deref()?;
    let g = s.wb.guide.blots.get();
    let page = Page {
        blots,
        g: &g,
        wide: s.notes_beside(),
        device: crate::welcome::host_label(&s.wb.host),
    };
    Some(f(&page))
}

/// A step's line in the step list, and how its mark shows.
pub fn rail_line(s: &Shown, step: &GuidedStep) -> Option<(GuidedStatus, String)> {
    if step.status == GuidedStatus::OutOfDate {
        return Some((step.status, "Out of date: continue it again".into()));
    }
    let done = crate::quick::guided::finished(step.status);
    if step.id == GuidedStepId::Blots && s.analysis.waits_for_bench_data() {
        return Some((
            step.status,
            crate::quick::guided::design::bench::WAITING_BLOTS.into(),
        ));
    }
    let line = match (step.id, done) {
        (GuidedStepId::Blots, false) => s
            .analysis
            .blots
            .as_deref()
            .filter(|b| !b.pictures.is_empty())
            .map(pages::step_line)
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
    // Normalise shows its figures before its Continue: read them as soon
    // as they are saved.
    s.wb.sync_guide_figures(step);
    // A step's saved figures, each with Options… (figure-options-plan).
    let figures = crate::quick::guided::view::step_figures(s, step, false);
    let cells: Vec<View> = step
        .figures
        .iter()
        .map(|f| crate::quick::guided::view::thumbnail(&s.wb, step.id, f))
        .collect();
    let history = crate::quick::guided::ai_work::history(step, &s.wb);
    with_page(s, |page| match step.id {
        GuidedStepId::Blots => pages::blots_body(page, &d),
        GuidedStepId::Lanes => blot::lanes_body(page, &d),
        GuidedStepId::Samples => pages::samples_body(page, &d),
        GuidedStepId::Bands => blot::bands_body(page, &d),
        GuidedStepId::Normalise => answer_pages::normalise_body(page, &d, step, figures),
        GuidedStepId::CompareGroups => answer_pages::compare_body(page, &d, step, cells, history),
        _ => view(),
    })
}

/// The open step's footer; the Report's is the Guide's own, and so is
/// Normalise's and Compare groups' while R runs or says what went wrong
/// (the spinner, the time and Stop, or the error).
pub fn footer(s: &Shown, step: &GuidedStep) -> Option<View> {
    if matches!(step.id, GuidedStepId::Report | GuidedStepId::Design) {
        return None;
    }
    if s.analysis.waits_for_bench_data() {
        return Some(crate::quick::guided::design::bench::waiting_footer(s));
    }
    if matches!(
        step.id,
        GuidedStepId::Normalise | GuidedStepId::CompareGroups
    ) && (s.q.busy.is_some() || s.q.error.is_some())
    {
        return None;
    }
    let d = Do(Some(s.wb.clone()));
    with_page(s, |page| match step.id {
        GuidedStepId::Blots => pages::blots_footer(page, &d),
        GuidedStepId::Lanes => blot::lanes_footer(page, &d),
        GuidedStepId::Samples => pages::samples_footer(page, &d),
        GuidedStepId::Bands => blot::bands_footer(page, &d),
        GuidedStepId::Normalise => answer_pages::normalise_footer(page, &d, step),
        GuidedStepId::CompareGroups => answer_pages::compare_footer(page, &d, step),
        _ => view(),
    })
}
