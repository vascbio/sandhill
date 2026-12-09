//! The Western blot steps inside the Guide's frame (`quick::guided::view`):
//! the step list's lines (Normalise, Compare groups and the Report faint
//! until the next phase), each step's page and footer, the header's facts.

use nsh_core::prelude::*;
use sandhill_proto::{GuidedStatus, GuidedStep, GuidedStepId};

use super::blot;
use super::pages::{self, Page};
use crate::look;
use crate::quick::guided::images::view::Do;
use crate::quick::guided::view::Shown;
use crate::quick::view::{gp, line};

/// The faint rows' words, on pointing at them.
pub const LATER: &str =
    "Normalise, Compare groups and the Report come with the next phase of the Western blot Guide.";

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

/// A later step's row: faint, its number and name, never opened.
pub fn faint_row(ix: usize, step: &GuidedStep) -> View {
    let p = gp();
    let faint = p.faint;
    view()
        .flex_row()
        .items_start()
        .gap(px(look::GAP_8))
        .p(px(look::GAP_6))
        .min_h(move || px(look::row()))
        .test_id(&format!("guided-step-{}", ix + 1))
        .tooltip(look::tip(LATER))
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
                .gap(px(look::GAP_2))
                .min_w(px(0.0))
                .child(line(format!("{} {}", ix + 1, step.id.label()), p.muted))
                .child(line(purpose(step.id), p.faint)),
        )
}

/// A step's line in the step list, and how its mark shows.
pub fn rail_line(s: &Shown, step: &GuidedStep) -> Option<(GuidedStatus, String)> {
    if step.status == GuidedStatus::OutOfDate {
        return Some((step.status, "Out of date: continue it again".into()));
    }
    let done = crate::quick::guided::finished(step.status);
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

/// The open step's page.
pub fn body(s: &Shown, step: &GuidedStep) -> Option<View> {
    let d = Do(Some(s.wb.clone()));
    with_page(s, |page| match step.id {
        GuidedStepId::Blots => pages::blots_body(page, &d),
        GuidedStepId::Lanes => blot::lanes_body(page, &d),
        GuidedStepId::Samples => pages::samples_body(page, &d),
        GuidedStepId::Bands => blot::bands_body(page, &d),
        _ => view(),
    })
}

/// The open step's footer.
pub fn footer(s: &Shown, step: &GuidedStep) -> Option<View> {
    let d = Do(Some(s.wb.clone()));
    with_page(s, |page| match step.id {
        GuidedStepId::Blots => pages::blots_footer(page, &d),
        GuidedStepId::Lanes => blot::lanes_footer(page, &d),
        GuidedStepId::Samples => pages::samples_footer(page, &d),
        GuidedStepId::Bands => blot::bands_footer(page, &d),
        _ => view(),
    })
}
