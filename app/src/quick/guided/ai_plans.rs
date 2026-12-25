//! What the steps of an agent's card ask for, settled as Run is pressed on
//! it, and again as the window closes with other choices: the background
//! program starts those that no window is there for
//! (`docs/design/done/guide-background-plan.md`, section 7). A step that is
//! asked for from the results before it has no plan, and waits for a
//! window (`GuidedKind::goes_on_alone`).

use nsh_core::prelude::untracked;
use sandhill_proto::{
    FindCellSettings, GuideRunCard, GuideStepPlan, GuideStepWork, GuidedKind, GuidedStatus,
    GuidedStepId, StepRunStart, StepRunWork,
};

use super::run::{Asks, changed_asks, quality_asks};
use super::{ai, atac_steps, bench_runs, quick_sample_checks, step_mut, view};
use crate::quick::{Quick, groups_problem, quick_kernel, single_cell};
use crate::workbench::Workbench;

/// The plans of `card`, with the Guide as it is now. Each is what the step
/// would ask for once those before it on the card have finished.
pub(super) fn plans(wb: &Workbench, card: &GuideRunCard) -> Vec<GuideStepPlan> {
    let Some(mut quick) = wb.with_quick_untracked(Quick::clone) else {
        return Vec::new();
    };
    let Some(kind) = quick.analysis.as_ref().map(|analysis| analysis.kind) else {
        return Vec::new();
    };
    let request = &card.request;
    ai::apply(&mut quick.de, &request.changes);
    let mut plans = Vec::new();
    for step in std::iter::once(request.step).chain(request.then.iter().copied()) {
        let work = kind.goes_on_alone(step).then(|| work(wb, &quick, step));
        plans.extend(work.flatten().map(|work| GuideStepPlan { step, work }));
        if let Some(analysis) = &mut quick.analysis
            && let Some(step) = step_mut(analysis, step)
        {
            step.status = GuidedStatus::Done;
        }
    }
    plans
}

fn work(wb: &Workbench, quick: &Quick, step: GuidedStepId) -> Option<GuideStepWork> {
    if step == GuidedStepId::FindCells {
        return wb.guide.images.with_untracked(|images| {
            let (cells, settings) = (&images.cells, &images.cells.settings);
            // One that this window hasn't looked for says so itself.
            let missing = matches!(cells.review_for(settings.finder), Some(Ok(_)))
                && !cells.ready(settings.finder);
            let settled = cells.change.is_none() && !cells.find_again && !missing;
            settled.then(|| GuideStepWork::FindCells {
                settings: Box::new(settings.clone()),
                allow_scheduler_node: images.allow_node,
            })
        });
    }
    let analysis = quick.analysis.as_ref()?;
    // What its page would say in place of Run is said there.
    let cells = analysis.kind == GuidedKind::SingleCell;
    let groups = matches!(step, GuidedStepId::Quality | GuidedStepId::Changed) && !cells;
    if groups && groups_problem(quick).is_some()
        || cells && untracked(|| cells_problem(wb, quick, step))
    {
        return None;
    }
    let asks = match (analysis.kind, step) {
        (GuidedKind::SingleCell, _) => single_cell::asks(quick, &wb.sc(), step)?,
        (_, GuidedStepId::Quality) => quality_asks(quick).ok()?,
        (_, GuidedStepId::NearbyGenes) => atac_steps::nearby_asks(quick).ok()?,
        (_, GuidedStepId::Changed) => changed_asks(quick).ok()?,
        (_, GuidedStepId::CompareGroups) => bench_runs::compare_asks(quick, None).ok()?,
        _ => return None,
    };
    let kernel = if single_cell::python::is_python(analysis) {
        quick.python.kernel.clone()
    } else {
        quick_kernel(&wb.kernels.get_untracked())
    };
    let Asks { words, requests } = asks;
    Some(GuideStepWork::Run {
        kernel,
        run: Box::new(StepRunStart {
            session: quick.loaded_in.clone().unwrap_or_default(),
            step: Some(step),
            words: words.into(),
            requests,
            checks: if step == GuidedStepId::Changed {
                quick_sample_checks(quick)
            } else {
                Vec::new()
            },
            ..StepRunStart::default()
        }),
    })
}

fn cells_problem(wb: &Workbench, quick: &Quick, step: GuidedStepId) -> bool {
    view::shown(wb).is_none_or(|mut shown| {
        shown.q = quick.clone();
        shown.analysis = quick.analysis.clone().unwrap_or(shown.analysis);
        single_cell::agent::problem(&shown, step).is_some()
    })
}

/// Whether this window starts the step as its plan says: with the project
/// closed it would have asked for the same.
pub(super) fn as_planned(plans: &[GuideStepPlan], start: &StepRunStart) -> bool {
    let planned = plans.iter().find(|plan| Some(plan.step) == start.step);
    planned.is_none_or(|plan| match &plan.work {
        GuideStepWork::Run { run, .. } => {
            matches!(start.work, StepRunWork::Step)
                && run.words == start.words
                && run.requests == start.requests
                && run.checks == start.checks
        }
        GuideStepWork::FindCells { .. } => false,
    })
}

/// The same for Find the cells.
pub(super) fn cells_as_planned(plans: &[GuideStepPlan], now: &FindCellSettings) -> bool {
    plans.iter().all(|plan| match &plan.work {
        GuideStepWork::FindCells { settings, .. } => **settings == *now,
        GuideStepWork::Run { .. } => true,
    })
}
