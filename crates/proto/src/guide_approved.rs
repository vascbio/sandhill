//! The steps of an agent's card that the analyst pressed Run on. The daemon
//! keeps them until the agent has been told what came of each, whether a
//! window is there or not (`docs/design/done/guide-background-plan.md`,
//! section 7).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    FindCellSettings, GuideChangeRow, GuideHolds, GuideRunCard, GuidedKind, GuidedStepId,
    StepRunStart,
};

/// The daemon's message to a project's windows that the steps of an
/// approved card went on, wait for a window or are over: an
/// `Option<GuideApproved>`.
pub const GUIDE_APPROVED: &str = "guide_approved";

/// What is left of an approved card.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct GuideApproved {
    pub id: String,
    pub card: GuideRunCard,
    /// What the card said would change.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<GuideChangeRow>,
    /// The step that runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs: Option<GuidedStepId>,
    /// The steps after it, in order. With none running, the first waits for
    /// a window that takes it ([`crate::Call::TakeApprovedStep`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waits: Vec<GuidedStepId>,
    /// The first of those is settled ([`GuideStepPlan`]): it goes on with
    /// the project closed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub settled: bool,
    /// What the pages of the steps left had at Run, or have since
    /// ([`crate::Call::ApprovedChoices`]), for a window whose pages show
    /// anything else.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forms: Vec<GuideStepForm>,
    /// How often they have been said: a window that said the last ones
    /// takes none of an earlier time.
    #[serde(default)]
    pub chosen: u32,
}

/// The daemon's message to a project's windows that a step couldn't begin
/// with the project closed, or that this isn't to be said any more: an
/// `Option<GuideNotBegun>`.
pub const GUIDE_NOT_BEGUN: &str = "guide_not_begun";

/// A step of an approved card that couldn't begin while no window had the
/// project open. The card is over; the step's page says this until the step
/// begins or its choices change.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct GuideNotBegun {
    /// The card's.
    pub id: String,
    pub step: GuidedStepId,
    pub agent: String,
    pub why: String,
    /// What it would have begun with: the step's page, if it holds choices
    /// that the record hasn't, and the Guide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<GuideStepForm>,
    #[serde(default)]
    pub holds: GuideHolds,
}

/// The choices on a step's page, at Run or as they were made since. The
/// record has them only once the step has run.
/// `form` is the app's own: nobody else reads it.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct GuideStepForm {
    pub step: GuidedStepId,
    pub form: Value,
}

/// What a step of an agent's card asks for, as the window that has Run on
/// it makes it there and then. The daemon starts the step with this when no
/// window has the project open.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct GuideStepPlan {
    pub step: GuidedStepId,
    pub work: GuideStepWork,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GuideStepWork {
    /// A run in the Guide's R or Python.
    Run {
        /// The one that a window would start for it. Not used while `run`'s
        /// session is known: then it is that one's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kernel: Option<String>,
        run: Box<StepRunStart>,
    },
    /// Immunofluorescence's Find the cells, a job of its own.
    FindCells {
        settings: Box<FindCellSettings>,
        #[serde(default)]
        allow_scheduler_node: bool,
    },
}

impl GuidedKind {
    /// Whether what `id` asks for is settled as Run is pressed on a card,
    /// whatever the steps before it on the card give: then it goes on with
    /// the project closed. The others are asked for from what a window
    /// shows of the results before them, and wait for one.
    pub fn goes_on_alone(self, id: GuidedStepId) -> bool {
        use GuidedStepId::*;
        match self {
            Self::BulkRnaseq => matches!(id, Quality | Changed),
            Self::BulkAtacseq | Self::ChipCut => matches!(id, Quality | NearbyGenes | Changed),
            Self::SingleCell => matches!(id, Quality | Normalise | Clusters | Markers),
            // Compare groups may wait for R to start.
            Self::Rtqpcr | Self::WesternBlot => id == CompareGroups,
            Self::Immunofluorescence => id == FindCells,
            // No agent asks for its one step.
            Self::Brightfield | Self::SampleSize => false,
        }
    }
}

impl GuideApproved {
    /// The step that a window can start now.
    pub fn next(&self) -> Option<GuidedStepId> {
        self.waits.first().copied().filter(|_| self.runs.is_none())
    }
}
