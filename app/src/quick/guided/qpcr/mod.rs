//! The RT-qPCR Guide. Phase 1, "Plates in and checked" (Juanjose,
//! 2026-12-08, Q1016 to Q1034, phase 0's answers Q1043 to Q1051 and the
//! screens' Q1052 to Q1056; `docs/design/western-qpcr-plan.md`, sections
//! 10 to 12, drawn in `docs/design/ui/western-qpcr/`): Your plates,
//! Targets, Your samples, and Replicates and blanks. Reference genes,
//! Compare groups and the Report follow in phase 2: their names show
//! faint in the step list until then. Everything is worked by the
//! background program on the device that holds the exports: no R runs.
//!
//! - `run`: the workbench's side: the record read, each change sent with
//!   the latest revision;
//! - `pages`: the steps' pages and footers, drawn from plain values;
//! - `guide`: the hooks into the Guide's frame (`quick::guided::view`).

pub(crate) mod guide;
pub(crate) mod pages;
pub(crate) mod run;

#[cfg(test)]
mod tests;

use nsh_core::prelude::*;
use sandhill_proto::{
    GuidedAnalysis, GuidedKind, GuidedQpcr, GuidedStepId, ImageSampleUnit, QpcrEdits,
    QpcrTargetKind,
};

pub fn is_qpcr(analysis: &GuidedAnalysis) -> bool {
    analysis.kind == GuidedKind::Rtqpcr
}

/// Phase 2's steps: their names faint in the step list, never opened.
pub fn later(analysis: &GuidedAnalysis, id: GuidedStepId) -> bool {
    is_qpcr(analysis)
        && matches!(
            id,
            GuidedStepId::ReferenceGenes | GuidedStepId::CompareGroups | GuidedStepId::Report
        )
}

/// What colours the plate's wells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColourBy {
    #[default]
    Target,
    Sample,
    Group,
}

/// A question open in the row under the plate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    /// These Wells Are Another Target… (Q1044, Q1053).
    AnotherTarget,
    /// Change the Sample…
    Sample,
}

/// Where a target's efficiency comes from, as Targets is being filled in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Efficiency {
    Assumed,
    Standards,
    Typed,
}

/// A row of Targets.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetRow {
    pub target: String,
    pub kind: QpcrTargetKind,
    pub efficiency: Efficiency,
    pub percent: Signal<String>,
    pub source: Signal<String>,
}

/// A row of Your samples.
#[derive(Clone, Debug, PartialEq)]
pub struct SampleRow {
    pub sample: String,
    pub keep: bool,
    pub group: Signal<String>,
    pub experiment: Signal<String>,
}

/// The Guide's own state for an RT-qPCR analysis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QpcrGuide {
    /// Whose state this is: a new analysis starts again.
    pub project: Option<String>,
    /// The record's RT-qPCR part, as last read.
    pub qpcr: Option<GuidedQpcr>,
    /// Your plates' answers, sent whole with every change.
    pub edits: QpcrEdits,
    /// Each plate's target, typed once, by plate.
    pub plate_targets: Vec<(String, Signal<String>)>,
    /// The plate shown.
    pub plate: usize,
    pub colour_by: ColourBy,
    /// The wells selected on the plate shown.
    pub selected: Vec<String>,
    /// A question open under the plate, with its field.
    pub asking: Option<(Asking, Signal<String>)>,
    /// Paste a Layout…: the pasted text, while its field is open.
    pub pasting: Option<Signal<String>>,
    pub targets: Vec<TargetRow>,
    pub unit: Option<ImageSampleUnit>,
    pub samples: Vec<SampleRow>,
    /// Leave Out a Well… asking in its row: the plate, the well, the reason.
    pub leave_out: Option<(String, String, Signal<String>)>,
    /// A change is on its way to the device.
    pub sending: bool,
    pub error: Option<String>,
}

impl QpcrGuide {
    pub fn revision(&self) -> Option<u64> {
        self.qpcr.as_ref().map(|q| q.revision)
    }

    /// The typed target field of `plate`.
    pub fn plate_target(&self, plate: &str) -> Option<Signal<String>> {
        self.plate_targets
            .iter()
            .find(|(p, _)| p == plate)
            .map(|(_, s)| *s)
    }
}
