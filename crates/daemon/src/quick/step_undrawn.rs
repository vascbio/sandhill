//! Figures that a step's saved tables still lack (Juanjose, 2026-12-24,
//! `docs/design/done/guide-background-plan.md`, "Drawing only the missing
//! figures"): which they are, and whether they can still be drawn from those
//! tables. The background program and the windows ask the same.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use sandhill_proto::{
    GuideAuthor, GuideChangeRow, GuidedAnalysis, GuidedStatus, GuidedStep, GuidedStepId,
    GuidedUndrawn, QuickCard, QuickRequest, draws_figure,
};

use super::step_kept::{ran_with, two_parts};
use super::step_result::{finished, step};
use super::{card, folder, guided, record};

/// The figures of a step whose tables are saved without them, as its run
/// asked for them.
pub fn missing(step: &GuidedStep) -> Vec<&QuickRequest> {
    if step.status != GuidedStatus::OutOfDate {
        return Vec::new();
    }
    let there = |request: &QuickRequest| step.figures.iter().any(|f| draws_figure(request, f));
    let plots = step.requests.iter();
    plots
        .filter(|request| matches!(request, QuickRequest::Plot { .. }) && !there(request))
        .collect()
}

/// Whether nothing in the record or on the `card` has changed that the
/// tables of `id` were made from. What puts a step out of date takes away
/// its mark; the samples' groups are the card's, and so are new cutoffs that
/// wait for a run.
pub fn in_date(analysis: &GuidedAnalysis, card: &QuickCard, id: GuidedStepId) -> bool {
    let Some(own) = step(analysis, id).filter(|_| two_parts(analysis.kind, id)) else {
        return false;
    };
    let Some(undrawn) = &own.undrawn else {
        return false;
    };
    let mut on = undrawn.on.iter();
    let cutoffs = ran_with(&own.requests).map(|settings| settings.cutoffs);
    !missing(own).is_empty()
        && on.all(|id| step(analysis, *id).is_some_and(|step| finished(step.status)))
        && undrawn.groups == groups(card)
        && cutoffs.is_none_or(|cutoffs| cutoffs == card.cutoffs)
}

/// Whether the figures that `id` lacks can be drawn from its tables: these
/// too are as they were.
pub(crate) fn drawable(
    root: &Path,
    analysis: &GuidedAnalysis,
    card: &QuickCard,
    id: GuidedStepId,
) -> bool {
    let undrawn = step(analysis, id).and_then(|step| step.undrawn.as_deref());
    in_date(analysis, card, id) && undrawn.is_some_and(|undrawn| untouched(root, undrawn))
}

/// The steps of the analysis in `root` whose missing figures can be drawn.
pub(crate) fn all_drawable(root: &Path) -> Result<Vec<GuidedStepId>> {
    let analysis = guided::read(root)?;
    let card = folder::card(root)?;
    let steps = analysis.steps.iter().map(|step| step.id);
    Ok(steps
        .filter(|id| drawable(root, &analysis, &card, *id))
        .collect())
}

/// Whether the tables in `root` hold what they did.
pub(crate) fn untouched(root: &Path, undrawn: &GuidedUndrawn) -> bool {
    let mut tables = undrawn.tables.iter();
    tables.all(|(file, held)| digest(&root.join(file)).as_ref() == Some(held))
}

fn digest(file: &Path) -> Option<String> {
    Some(record::digest(&std::fs::read(file).ok()?))
}

fn groups(card: &QuickCard) -> String {
    let factors = serde_json::to_vec(card::factors(card));
    record::digest(&factors.unwrap_or_default())
}

/// What `id` keeps beside its new tables until their figures are there;
/// `at` says where such a table is now.
pub(crate) fn begin(
    analysis: &GuidedAnalysis,
    id: GuidedStepId,
    card: &QuickCard,
    at: impl Fn(&str) -> PathBuf,
    made: Made,
) -> Box<GuidedUndrawn> {
    let earlier = analysis.steps.iter().take_while(|step| step.id != id);
    let outputs = step(analysis, id).map_or(&[][..], |step| &step.outputs);
    let tables = outputs
        .iter()
        .filter_map(|file| Some((file.clone(), digest(&at(file))?)));
    Box::new(GuidedUndrawn {
        tables: tables.collect::<BTreeMap<_, _>>(),
        groups: groups(card),
        on: earlier
            .filter(|step| finished(step.status))
            .map(|step| step.id)
            .collect(),
        script: made.script,
        took_ms: made.took_ms,
        author: made.author,
        changes: made.changes,
    })
}

/// The run that made the tables, as far as it got.
pub(crate) struct Made {
    pub script: u64,
    pub took_ms: u64,
    pub author: Option<GuideAuthor>,
    pub changes: Vec<GuideChangeRow>,
}
