//! An agent's card while it waits for the analyst, and what the agent is
//! told when it isn't run (`docs/design/done/guide-background-plan.md`, section
//! 7). It is on the disk, so it is there for days, whatever becomes of the
//! windows, the agent's call and the daemon. Nothing here starts a step:
//! Run in a window makes an approved card of it (`super::approved`).

use std::path::{Path, PathBuf};

use anyhow::Result;
use sandhill_proto::{
    GuideAsked, GuideChangeRow, GuideHolds, GuideRunCard, GuidedAnalysis, GuidedKind,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::approved::{ANALYST, Tell};
use crate::journal::now_ms;

const VERSION: u32 = 1;
/// Not an approved card's: no daemon, of any age, takes the one for the
/// other.
const FILE: &str = "asked-";

/// A card that waits, on the disk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Asked {
    version: u32,
    pub id: String,
    pub project: String,
    /// The analysis's own (`super::number`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    pub kind: GuidedKind,
    pub card: GuideRunCard,
    asked_ms: i64,
    /// The choices that change, once a window has said them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<Vec<GuideChangeRow>>,
    pub holds: GuideHolds,
    /// The number that the agent's call waits with, in this daemon.
    #[serde(skip)]
    pub request: Option<u64>,
    /// It is over without Run: what the agent is to be told, until that has
    /// reached it or its conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<Tell>,
}

impl Asked {
    pub fn new(
        project: String,
        number: Option<String>,
        kind: GuidedKind,
        card: GuideRunCard,
        rows: Option<Vec<GuideChangeRow>>,
        holds: GuideHolds,
    ) -> Self {
        Self {
            version: VERSION,
            id: uuid::Uuid::new_v4().simple().to_string(),
            project,
            number,
            kind,
            card,
            asked_ms: now_ms(),
            rows,
            holds,
            request: None,
            ends: None,
        }
    }

    /// Those in `dir` that an earlier daemon left. No agent waits with a
    /// call that the earlier one had.
    pub fn read_all(dir: &Path) -> Vec<Self> {
        super::approved::files(dir, FILE)
            .filter_map(|path| {
                let card = std::fs::read(&path).map_err(anyhow::Error::from);
                let card = card.and_then(|card| Ok(serde_json::from_slice::<Self>(&card)?));
                match card {
                    Ok(card) if card.version == VERSION => Some(card),
                    Ok(_) => None,
                    Err(err) => {
                        tracing::warn!("cannot read the card {}: {err:#}", path.display());
                        None
                    }
                }
            })
            .collect()
    }

    fn file(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{FILE}{}.json", self.id))
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        crate::files::write_atomic(&self.file(dir), &serde_json::to_vec(self)?)
    }

    pub fn forget(&self, dir: &Path) {
        if let Err(err) = std::fs::remove_file(self.file(dir))
            && err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("a card that is over is still kept: {err}");
        }
    }

    /// Whether `other`, asked for now, is what this one asks for.
    pub fn same(&self, other: &Self) -> bool {
        self.card.request == other.card.request && self.conversation() == other.conversation()
    }

    /// The conversation that asked.
    pub fn conversation(&self) -> &str {
        &self.card.author.conversation
    }

    /// What changed since the agent asked, if this is still the analysis it
    /// asked about.
    pub fn changed(&self, now: &GuideHolds) -> Option<String> {
        self.holds.changed(now, self.kind)
    }

    pub fn state(&self, waits: bool, changed: Option<String>) -> GuideAsked {
        GuideAsked {
            id: self.id.clone(),
            card: self.card.clone(),
            asked_ago_ms: u64::try_from(now_ms() - self.asked_ms).unwrap_or_default(),
            waits,
            rows: self.rows.clone(),
            changed,
        }
    }

    /// What the agent hears while the card waits and it needn't: nobody has
    /// the project open.
    pub fn waiting(&self) -> Value {
        let mut waiting = vec![self.card.request.step];
        waiting.extend(&self.card.request.then);
        json!({
            "status": "waiting", "asked_for": self.card.request.step, "waiting": waiting,
            "note": "The project is closed in Sandhill. The card waits there for the analyst, \
                     and nothing starts before they open the project and press Run on it. \
                     Sandhill sends what came of it with their next message here. Tell the \
                     user that it waits, and don’t ask again meanwhile.",
        })
    }

    /// Don't Run.
    pub fn declined(&mut self) {
        self.over(json!({
            "status": "declined", "asked_for": self.card.request.step, "declined_by": ANALYST,
        }));
    }

    /// It is taken away unanswered, for the reason `why`.
    pub fn gone(&mut self, why: &str) {
        self.over(json!({
            "status": "not_run", "asked_for": self.card.request.step, "problem": why,
        }));
    }

    fn over(&mut self, result: Value) {
        self.ends = Some(Tell {
            name: format!("{:014}-{}-asked", now_ms(), self.id),
            request: self.request.take(),
            result,
        });
    }
}

/// What guide_state says of the card that waits.
pub(crate) fn told(asked: &GuideAsked, kind: GuidedKind) -> Value {
    let named = |step: &sandhill_proto::GuidedStepId| step.label_in(kind);
    json!({
        "step": named(&asked.card.request.step),
        "then": asked.card.request.then.iter().map(named).collect::<Vec<_>>(),
        "asked_by": asked.card.author.agent,
        "state": match &asked.changed {
            Some(changed) => changed_since(&asked.card.author.agent, changed),
            None => "It waits for the analyst’s Run or Don’t Run.".into(),
        },
    })
}

/// Why a card can't run any more.
pub fn changed_since(agent: &str, changed: &str) -> String {
    format!("The Guide changed since {agent} asked: {changed}. Ask again with the current choices.")
}

/// What the analysis in `project` holds now.
pub(crate) fn holds(project: &Path) -> Result<(GuidedAnalysis, GuideHolds)> {
    let analysis = super::guided::read(project)?;
    let holds = GuideHolds::of(&analysis, &super::folder::card(project)?);
    Ok((analysis, holds))
}
