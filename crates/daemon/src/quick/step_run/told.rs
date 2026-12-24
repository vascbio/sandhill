//! What a run is told as outside its project (phase 5 of
//! `docs/design/guide-background-plan.md`): in Recent, in a notification
//! and beside its R in the device menu. Nobody there has the record open,
//! so what became of it is decided here, as its result is written.

use std::path::Path;

use sandhill_proto::{
    GuidedStatus, GuidedStepId, StepRunEnded, StepRunHow, StepRunLeft, StepRunNews,
};
use serde::{Deserialize, Serialize};

use super::RunFile;
use crate::quick::{guided, step_kept, step_result};

/// What a run left in its project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Told {
    pub left: StepRunLeft,
    /// The check that failed, in its own words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

fn told(left: StepRunLeft) -> Option<Told> {
    Some(Told { left, why: None })
}

/// What a step whose work writes its result itself left, a job of
/// Immunofluorescence's, by its state in the record now.
pub(crate) fn told_by_the_record(
    project: &str,
    step: GuidedStepId,
    finished: bool,
) -> Option<Told> {
    let analysis = guided::read(Path::new(project)).ok()?;
    let status = step_result::step(&analysis, step)?.status;
    if !finished {
        return match status {
            GuidedStatus::Done | GuidedStatus::Warning => told(StepRunLeft::Earlier),
            GuidedStatus::OutOfDate => told(StepRunLeft::OutOfDate),
            GuidedStatus::NotRun => None,
        };
    }
    match step_result::ended(&analysis, step) {
        Ok(()) => told(StepRunLeft::Result),
        Err(why) if status == GuidedStatus::NotRun => Some(Told {
            left: StepRunLeft::Check,
            why: Some(why),
        }),
        Err(_) => told(StepRunLeft::Stale),
    }
}

impl RunFile {
    /// What the run left, once its end is in the project.
    pub(super) fn told(&self) -> Option<Told> {
        let end = self.end.as_ref()?;
        let place = self.place();
        let own = self.work().is_step();
        if end.unsaved.is_some() {
            return told(StepRunLeft::Lost);
        }
        if end.how == StepRunHow::Finished {
            // Reading the samples leaves their step's state to the analyst.
            if !own || place == GuidedStepId::Samples {
                return told(StepRunLeft::Result);
            }
            return told_by_the_record(&self.project, place, true);
        }
        // A bench step's numbers are there before R draws them.
        if self.first_kept().is_some() || own && step_kept::figures_only(self.kind, place) {
            return told(StepRunLeft::Tables);
        }
        if self.staged.is_none() {
            return told(StepRunLeft::Mixed);
        }
        let before = self.itself();
        if !own || before.is_none_or(|step| !step_result::finished(step.status)) {
            return told(StepRunLeft::Nothing);
        }
        let away = self.puts_away(end) || end.how == StepRunHow::Stopped && !self.leaves_whole();
        told(if away {
            StepRunLeft::OutOfDate
        } else {
            StepRunLeft::Earlier
        })
    }

    /// The run as those who follow the device's runs hear of it;
    /// `unwritten` as in [`RunFile::state`].
    pub fn news(&self, now_ms: i64, unwritten: Option<String>) -> StepRunNews {
        let state = self.state(now_ms, unwritten);
        let own = self.work().is_step();
        StepRunNews {
            project: self.project.clone(),
            run: state.id,
            session: Some(state.session),
            guide: self.kind,
            language: self.language,
            step: own.then(|| self.place()).or(state.step),
            kind: state.kind,
            words: state.words,
            started_ms: self.started_ms,
            elapsed_ms: state.elapsed_ms,
            end: state.end.map(|end| {
                let told = self.end.as_ref().and_then(|end| end.told.clone());
                let left = told.as_ref().map(|told| told.left);
                StepRunEnded {
                    how: end.how,
                    took_ms: end.took_ms,
                    ago_ms: end.ago_ms,
                    left,
                    why: match left {
                        Some(StepRunLeft::Lost) => end.error,
                        _ => told.and_then(|told| told.why),
                    },
                    unwritten: end.unwritten,
                }
            }),
            gone: false,
        }
    }
}
