//! A Guide's step that the daemon carries to its end, whether a window
//! follows it or not (`docs/design/guide-background-plan.md`, Q1801 A).

use serde::{Deserialize, Serialize};

use crate::{
    GuideAuthor, GuideChangeRow, GuidedInputsStatus, GuidedStepId, QuickProblem, QuickRequest,
    QuickTable,
};

/// The daemon's message to a project's windows that its run began, is being
/// stopped or has ended: a [`StepRun`].
pub const STEP_RUN: &str = "step_run";

/// A run as Run was pressed. It doesn't change any more.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StepRunStart {
    /// The Guide's R or Python.
    pub session: String,
    /// `None` when R reads the samples, which is no step of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<GuidedStepId>,
    /// What the step's page says meanwhile: "Checking cell quality…".
    pub words: String,
    /// Sent one after another.
    pub requests: Vec<QuickRequest>,
    /// The agent whose request the analyst approved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<GuideAuthor>,
    /// What the agent's card said would change.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<GuideChangeRow>,
}

/// The answer to [`crate::Call::StartStepRun`].
#[derive(Debug, Clone, PartialEq, Default, Deserialize, Serialize)]
pub struct StepRunStarted {
    /// `None` when an input is missing: nothing started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<StepRun>,
    /// Where the inputs are, for a step that reads them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs: Option<GuidedInputsStatus>,
}

/// A run as it stands. A clock on another machine can differ, so times are
/// how long ago.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StepRun {
    pub id: String,
    pub session: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<GuidedStepId>,
    pub words: String,
    /// Since Run was pressed.
    pub elapsed_ms: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopping: bool,
    /// What it was asked for, in the answer to
    /// [`crate::Call::CurrentStepRun`] and once it has ended without a
    /// result: the step's page shows the choices it runs with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<QuickRequest>,
    /// Once its result is in the project, or can't be put there now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<StepRunEnd>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StepRunEnd {
    pub how: StepRunHow,
    pub ago_ms: u64,
    pub took_ms: u64,
    /// Why it failed, in plain words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<QuickProblem>,
    /// Why a Western blot's own figure couldn't be made after its groups
    /// were compared: the comparison stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blot_figure: Option<String>,
    /// The tables it made, which are on the card already.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<QuickTable>,
    /// Why its result isn't in the project yet: the disk is full, or the
    /// project's drive is gone. The daemon tries again when the project is
    /// opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unwritten: Option<String>,
    /// R or Python wrote straight over the step's files, as where the
    /// results are a disk of their own: of a run that didn't finish some may
    /// be new.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub straight: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StepRunHow {
    /// Its result is in the record, also one with a failed check.
    Finished,
    Failed,
    /// By Stop.
    Stopped,
    /// R or Python ended before it.
    KernelEnded,
    /// It stopped halfway while nobody listened, and left no answer.
    Unfinished,
}
