//! An agent's requests to run single-cell's steps, in R and in Python
//! (`docs/design/ai-guide-plan.md`, “Single-cell, in R and Python”):
//! what a step's page would stop, and the run itself. The card, the states
//! and the answer are the Guides' shared ones (`guided::ai_work`).

use sandhill_proto::GuidedStepId;

use super::python::download::Reviewed;
use super::{compare, python, view};
use crate::quick::guided::view::Shown;
use crate::workbench::Workbench;

/// Why a step can't run with what its page shows now, if it can't: what
/// keeps its Run button off, and what its footer says in place of Run.
/// What only an earlier step's results can tell is left until that step
/// has run.
pub(crate) fn problem(s: &Shown, id: GuidedStepId) -> Option<String> {
    use GuidedStepId::{Clusters, Compare, Normalise, Pathways, Quality};
    let python = python::is_python(&s.analysis);
    let (form, py) = (s.sc.form.as_ref(), s.sc.py.as_ref());
    if python {
        let doublets = py.is_none_or(|form| form.cutoffs.doublets);
        if let Some(block) = python::block(&s.q.python, id, doublets) {
            return Some(block.text());
        }
    }
    let name = id.label_in(s.analysis.kind);
    let open = match id {
        Quality if python => py.is_some_and(|form| form.cutoff_fields.is_some()),
        Quality => form.is_some_and(|form| form.cutoff_fields.is_some()),
        Compare => {
            s.sc.compare
                .as_ref()
                .is_some_and(|form| form.editor.is_some())
        }
        _ => false,
    };
    if open {
        return Some(format!(
            "{name} has its choices open in the Guide. Apply or cancel them there first."
        ));
    }
    let unread = match id {
        Normalise => py.is_some_and(|form| form.normalisation().is_none()),
        Clusters if python => py.is_some_and(|form| form.clustering().is_none()),
        Clusters => form.is_some_and(|form| form.cluster_settings().is_none()),
        _ => false,
    };
    if unread {
        return Some(format!(
            "{name} has a number in the Guide that can’t be read. Correct it there first."
        ));
    }
    if !super::ready_before(&s.analysis, id) {
        return None;
    }
    match id {
        Compare => compare::design(&s.q)
            .and_then(|design| design.description().err())
            .map(Into::into),
        Pathways if python => python::pathways::problem(s).map(Into::into).or_else(|| {
            let plan = python::pathways::chosen(&s.sc).filter(|plan| !plan.ready())?;
            Some(format!(
                "Pathways needs {} first: review its download in the Guide, on Pathways.",
                plan.info.label
            ))
        }),
        Pathways => view::pathways_problem(s).map(Into::into),
        _ => None,
    }
}

/// Runs a step as its own Run button does. A Python Pathways whose gene
/// sets aren't here never gets this far ([`problem`]): the button would
/// open their download's review, which only the analyst answers.
pub(crate) fn run(wb: &Workbench, id: GuidedStepId) {
    use GuidedStepId::{Clusters, Compare, Markers, Normalise, Pathways, Quality};
    match (id, wb.guide_is_python()) {
        (Quality, true) => wb.py_run_quality(),
        (Normalise, true) => wb.py_run_normalise(),
        (Clusters, true) => wb.py_run_clusters(),
        (Markers, true) => wb.py_run_markers(),
        (Compare, true) => wb.py_run_compare(),
        (Pathways, true) => wb.py_run_pathways(),
        (Quality, false) => wb.sc_run_quality(),
        (Clusters, false) => wb.sc_run_clusters(),
        (Markers, false) => wb.sc_run_markers(),
        (Compare, false) => wb.sc_run_compare(),
        (Pathways, false) => wb.sc_run_pathways(),
        _ => (),
    }
}
