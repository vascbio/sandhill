//! The RT-qPCR steps inside the Guide's frame (`quick::guided::view`):
//! the step list's lines (phase 2's steps faint, never opened), each
//! step's page and footer.

use nsh_core::prelude::*;
use sandhill_proto::{GuidedStatus, GuidedStep, GuidedStepId};

use super::pages::{self, Page};
use crate::look;
use crate::quick::guided::images::view::Do;
use crate::quick::guided::view::Shown;
use crate::quick::view::{gp, line};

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

/// Phase 2's steps: number and name faint, never opened from the list.
pub fn faint_row(ix: usize, id: GuidedStepId) -> View {
    let p = gp();
    let faint = p.faint;
    view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_8))
        .p(px(look::GAP_6))
        .min_h(move || px(look::row()))
        .test_id(&format!("guided-step-{}", ix + 1))
        .tooltip(look::tip(pages::LATER))
        .child(
            view().w(move || px(look::icon())).items_center().child(
                view()
                    .size(move || px(look::icon_small()))
                    .rounded_full()
                    .border_1()
                    .border_color(faint),
            ),
        )
        .child(
            view()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .child(line(format!("{} {}", ix + 1, id.label()), faint).number_of_lines(1))
                .child(line(purpose(id), faint).number_of_lines(1)),
        )
}

/// The open step's page.
pub fn body(s: &Shown, step: &GuidedStep) -> Option<View> {
    let d = Do(Some(s.wb.clone()));
    with_page(s, |page| match step.id {
        GuidedStepId::Plates => pages::plates_body(page, &d),
        GuidedStepId::Targets => pages::targets_body(page, &d),
        GuidedStepId::Samples => pages::samples_body(page, &d),
        GuidedStepId::WellChecks => pages::wells_body(page, &d),
        _ => view().child(crate::quick::guided::view::prose(pages::LATER)),
    })
}

/// The open step's footer.
pub fn footer(s: &Shown, step: &GuidedStep) -> Option<View> {
    let d = Do(Some(s.wb.clone()));
    with_page(s, |page| match step.id {
        GuidedStepId::Plates => pages::plates_footer(page, &d),
        GuidedStepId::Targets => pages::targets_footer(page, &d),
        GuidedStepId::Samples => pages::samples_footer(page, &d),
        GuidedStepId::WellChecks => pages::wells_footer(page, &d),
        _ => view(),
    })
}
