//! The steps of an agent's card that the analyst pressed Run on. The daemon
//! keeps them until the agent has been told what came of each, whether a
//! window is there or not (`docs/design/guide-background-plan.md`,
//! section 7).

use serde::{Deserialize, Serialize};

use crate::{GuideChangeRow, GuideRunCard, GuidedStepId};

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
}

impl GuideApproved {
    /// The step that a window can start now.
    pub fn next(&self) -> Option<GuidedStepId> {
        self.waits.first().copied().filter(|_| self.runs.is_none())
    }
}
