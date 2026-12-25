//! A Guide's step that the daemon carries to its end, whether a window
//! follows it or not (`docs/design/done/guide-background-plan.md`, Q1801 A).

use serde::{Deserialize, Serialize};

use crate::{
    GeneIds, GuideAuthor, GuideChangeRow, GuidedCheck, GuidedInputsStatus, GuidedKind,
    GuidedLanguage, GuidedStepId, QuickCard, QuickColours, QuickCutoffs, QuickDifferentialTable,
    QuickProblem, QuickRequest, QuickTable,
};

/// The daemon's message to a project's windows that its run began, is being
/// stopped or has ended: a [`StepRun`].
pub const STEP_RUN: &str = "step_run";

/// The daemon's message to whoever follows the device's runs
/// ([`crate::Call::FollowStepRuns`]) that one began, went on or ended, or
/// is forgotten: a [`StepRunNews`].
pub const STEP_RUN_NEWS: &str = "step_run_news";

/// What a run does with what its requests make.
#[derive(Debug, Clone, PartialEq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StepRunWork {
    /// The step's own Run. Find changed genes or regions and Pathways put
    /// their tables into the project, then go on to the figures from them.
    #[default]
    Step,
    /// New cutoffs for Find changed genes or regions, whose figures the
    /// requests draw; then the figures elsewhere that new colours change.
    Cutoffs {
        cutoffs: QuickCutoffs,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        colours: Option<QuickColours>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        then: Vec<(GuidedStepId, QuickRequest)>,
    },
    /// Saved figures drawn again with other options or colours: the step
    /// of each request.
    Redraw { steps: Vec<GuidedStepId> },
    /// A figure from the Signal, which Find changed regions keeps.
    Figure,
    /// The figures that the step's saved tables still lack, as the run that
    /// made the tables asked for them (Juanjose, 2026-12-24).
    Missing,
}

impl StepRunWork {
    pub fn kind(&self) -> StepRunKind {
        match self {
            Self::Step => StepRunKind::Step,
            Self::Cutoffs { .. } => StepRunKind::Cutoffs,
            Self::Redraw { .. } => StepRunKind::Redraw,
            Self::Figure => StepRunKind::Figure,
            Self::Missing => StepRunKind::Missing,
        }
    }
}

/// [`StepRunWork`] as a window that follows the run has to know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StepRunKind {
    #[default]
    Step,
    Cutoffs,
    Redraw,
    Figure,
    Missing,
}

impl StepRunKind {
    /// A step's own Run, not a change to what it made.
    pub fn is_step(&self) -> bool {
        *self == Self::Step
    }
}

/// A run as Run was pressed. It doesn't change any more.
#[derive(Debug, Clone, PartialEq, Default, Deserialize, Serialize)]
pub struct StepRunStart {
    /// The Guide's R or Python.
    pub session: String,
    /// `None` when R reads the samples, which is no step of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<GuidedStepId>,
    /// What the step's page says meanwhile: "Checking cell quality…".
    pub words: String,
    #[serde(default, skip_serializing_if = "is_step")]
    pub work: StepRunWork,
    /// Sent one after another.
    pub requests: Vec<QuickRequest>,
    /// The card as the window has it, for the figures that follow a step's
    /// tables.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Box<QuickCard>>,
    /// What there is to say of the samples that Find changed genes or
    /// regions compares.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<GuidedCheck>,
    /// The agent whose request the analyst approved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<GuideAuthor>,
    /// What the agent's card said would change.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<GuideChangeRow>,
}

fn is_step(work: &StepRunWork) -> bool {
    work.kind().is_step()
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
    #[serde(default, skip_serializing_if = "StepRunKind::is_step")]
    pub kind: StepRunKind,
    /// What it is at now.
    pub words: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<StepRunPhase>,
    /// Since Run was pressed.
    pub elapsed_ms: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopping: bool,
    /// What it was asked for, in the answer to
    /// [`crate::Call::CurrentStepRun`] and once it has ended without a
    /// result: the step's page shows the choices it runs with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requests: Vec<QuickRequest>,
    /// Once its tables, or the new cutoffs with their figures, are in the
    /// project: they stay whatever becomes of the figures after them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<Box<StepRunFirst>>,
    /// Once its result is in the project, or can't be put there now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<StepRunEnd>,
}

/// A part of a run that is counted: 1 of 3 comparisons.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct StepRunPhase {
    pub name: String,
    pub done: u64,
    pub total: u64,
}

/// What the first part of a run in two put on the card.
#[derive(Debug, Clone, PartialEq, Default, Deserialize, Serialize)]
pub struct StepRunFirst {
    /// Find changed genes' results, and what the genes in them are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differential: Vec<QuickDifferentialTable>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gene_ids: Option<GeneIds>,
    /// Pathways'.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<QuickTable>,
    /// The analysis's copy of the gene sets it was given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gmt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cutoffs: Option<QuickCutoffs>,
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
    /// The figures it drew that aren't a step's Run's, each in its step.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub figures: Vec<(GuidedStepId, String)>,
    /// Why its result isn't in the project yet: the disk is full, or the
    /// project's drive is gone. The daemon tries again when the project is
    /// opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unwritten: Option<String>,
    /// R or Python wrote straight over the step's files, as an older daemon
    /// had them do: of a run that didn't finish some may be new.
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

/// A run as it is told outside its project: in Recent, in a notification
/// and beside its R in the device menu.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StepRunNews {
    pub project: String,
    /// The run's id.
    pub run: String,
    /// The R or Python it runs in; none for a job.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    pub guide: GuidedKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<GuidedLanguage>,
    /// The step whose page it is on; none for figures of several steps, or
    /// one from the Signal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<GuidedStepId>,
    #[serde(default, skip_serializing_if = "StepRunKind::is_step")]
    pub kind: StepRunKind,
    /// By the device's clock, which can differ from the app's: only to tell
    /// which of two runs is the newer.
    #[serde(default)]
    pub started_ms: i64,
    /// What it is at: "Checking cell quality…".
    pub words: String,
    pub elapsed_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<StepRunEnded>,
    /// A window has shown how it ended, or its analysis is gone: there is
    /// nothing more to say of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StepRunEnded {
    pub how: StepRunHow,
    pub took_ms: u64,
    pub ago_ms: u64,
    /// None in a run that an older daemon ended, and while its result can't
    /// be written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<StepRunLeft>,
    /// The words of the check that failed, or why its result isn't kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// Why its result isn't in the project yet, as in [`StepRunEnd`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unwritten: Option<String>,
}

/// What a run left in its project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StepRunLeft {
    /// Its result.
    Result,
    /// Its result, out of date at once: a step before it, or its settings,
    /// changed meanwhile.
    Stale,
    /// Only a check that failed.
    Check,
    /// Nothing, though it finished: its result had no place to go.
    Lost,
    /// Its new tables (or cutoffs, or a bench step's numbers), without all
    /// of the figures after them.
    Tables,
    /// Nothing, where nothing finished was before.
    Nothing,
    /// The results of the run before it, which still stand.
    Earlier,
    /// The results of the run before it, which count as out of date now.
    OutOfDate,
    /// Some of its files may be new and others not: an older daemon had R
    /// write straight over them.
    Mixed,
}
