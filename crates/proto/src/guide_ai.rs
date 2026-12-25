//! The AI and the Guide (`docs/design/ai-guide-plan.md`, Juanjose,
//! 2026-12-13, Q1318–Q1330): the agent's Guide tools, the chip that says
//! which step a message is about, and a change the agent suggests to a
//! step, which waits as a card in the Guide until Apply or Dismiss.

use super::*;

/// Where an analysis keeps the agent's suggestions, beside its record.
pub const GUIDE_SUGGESTIONS: &str = ".sandhill/suggestions.json";

/// The message chip that says which step, figure or check a message is
/// about (`{kind: "guide", name, step, figure?, check?}`).
pub const GUIDE_REF: &str = "guide";

/// The agent's tools for a guided analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuideAgentTool {
    State,
    Suggest,
    Run,
    Notebook,
}

impl GuideAgentTool {
    pub const fn method(self) -> &'static str {
        match self {
            Self::State => "guide_state",
            Self::Suggest => "guide_suggest",
            Self::Run => "guide_run",
            Self::Notebook => "guide_notebook",
        }
    }

    pub fn from_method(method: &str) -> Option<Self> {
        [Self::State, Self::Suggest, Self::Run, Self::Notebook]
            .into_iter()
            .find(|tool| tool.method() == method)
    }
}

/// What the window does after the daemon kept a suggestion: reads them
/// again (`AppRequest::method`).
pub const GUIDE_SUGGESTED: &str = "guide_suggested";

/// The run requests are choices the Guide already offers, never code.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GuideRunRequest {
    pub step: GuidedStepId,
    #[serde(default)]
    pub changes: GuideChanges,
    #[serde(default)]
    pub then: Vec<GuidedStepId>,
}

/// Who proposed the work, for the card and for the analysis's record.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GuideAuthor {
    pub agent: String,
    pub conversation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct GuideRunCard {
    pub request: GuideRunRequest,
    pub author: GuideAuthor,
}

/// A successful run, a stopped one, one whose result was lost, or an applied
/// suggestion. Older records
/// have no history.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GuideHistory {
    pub at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<GuideAuthor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<GuideChangeRow>,
    /// An experiment's analysis made, or made again, from a run of
    /// several: the run's name ("Made from Run 2026-12-15").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_from: Option<String>,
    /// The analyst stopped the run after so long; it has no `elapsed_ms`,
    /// which is a finished run's (Juanjose, 2026-12-22).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_ms: Option<u64>,
    /// Why the run's result isn't in the analysis, though it ran to its end
    /// after `stopped_ms`: what an older Sandhill calls stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsaved: Option<String>,
    /// What an applied suggestion chose ([`GuideChanges`]), which the page
    /// shows again until a run has used it. As it came: one that this
    /// Sandhill can't read must not keep it from reading the record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied: Option<serde_json::Value>,
}

/// What a report's Methods say of an AI, each sentence `None` where it had
/// no part: the figures from its notebooks, and the runs it asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct AiMethods {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notebooks: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assisted: Option<String>,
}

/// A result file loaded by a notebook's first chunk.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GuideNotebookInput {
    pub step: GuidedStepId,
    pub file: String,
    /// What the notebook calls the table when its folder has a new name
    /// after every run (Immunofluorescence): the chunk looks the file up
    /// by it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ran_at_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GuideNotebook {
    pub file: String,
    pub author: GuideAuthor,
    pub inputs: Vec<GuideNotebookInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GuideNotebookState {
    pub notebook: GuideNotebook,
    pub stale: Vec<GuidedStepId>,
}

/// One picture the analyst chose to copy from a Guide notebook into the report.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GuideReportFigure {
    pub file: String,
    pub caption: String,
    pub notebook: GuideNotebook,
    pub code: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale: Vec<GuidedStepId>,
}

/// The choices of a step a suggestion may change: only what the step's
/// own Change… offers. Choices as data, never code. The cutoffs are left
/// out: changing them in the Guide draws the figures again at once, and
/// Apply runs nothing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GuideChanges {
    /// Find changed genes: the method.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<QuickDeMethod>,
    /// Find changed genes: Batch handling, with its factor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch: Option<QuickDeBatch>,
    /// Count the reads: a proposed core count for the review.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cores: Option<u32>,
}

impl GuideChanges {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// One changed choice, in the Guide's own words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuideChangeRow {
    /// "Batch handling".
    pub label: String,
    /// What the step last ran with, when it has run: "None".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// "Batch in the model".
    pub to: String,
}

impl GuideChangeRow {
    /// Whether it was something else before.
    pub fn changes(&self) -> bool {
        self.from.as_ref() != Some(&self.to)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuideSuggestionState {
    /// Shown as a card; nothing has changed.
    #[default]
    Waiting,
    /// The user pressed Apply: the step's choices were changed.
    Applied,
    /// The user pressed Dismiss.
    Dismissed,
    /// A newer suggestion for the same choices took its place.
    Replaced,
}

/// A change an agent suggests to a step. It takes effect only when the
/// user presses Apply in the Guide (`docs/decisions/agents.md`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GuideSuggestion {
    pub id: String,
    pub step: GuidedStepId,
    pub title: String,
    pub reason: String,
    pub changes: GuideChanges,
    /// The changes as the card shows them.
    pub rows: Vec<GuideChangeRow>,
    /// "Codex" or "Claude Code".
    pub agent: String,
    /// The conversation it came from, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    pub at_ms: i64,
    #[serde(default)]
    pub state: GuideSuggestionState,
}

/// `.sandhill/suggestions.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GuideSuggestions {
    #[serde(default)]
    pub next: u64,
    #[serde(default)]
    pub list: Vec<GuideSuggestion>,
}

/// The suggestions kept at most: the waiting ones and the latest decided.
pub const GUIDE_SUGGESTIONS_KEPT: usize = 40;

impl QuickDeBatch {
    /// The choice's name under Batch handling
    /// (`app/src/quick/differential.rs` `BatchChoice::labels`).
    pub const fn label(&self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Model { .. } => "Batch in the model",
            Self::Pairs { .. } => "Pairs or donors in the model",
            Self::Sva => "Unknown batches: SVA",
            Self::Ruv => "Unknown batches: RUVSeq",
            Self::CombatSeq { .. } => "ComBat-seq",
            Self::CombatRef { .. } => "ComBat-ref",
        }
    }

    /// The factor that names the batches, for the choices that take one.
    pub fn factor(&self) -> Option<&str> {
        match self {
            Self::Model { factor }
            | Self::Pairs { factor }
            | Self::CombatSeq { factor }
            | Self::CombatRef { factor } => Some(factor),
            Self::None | Self::Sva | Self::Ruv => None,
        }
    }
}

/// The Guide's own names for the choices of Find changed genes.
pub mod guide_words {
    pub const METHOD: &str = "Method";
    pub const BATCH: &str = "Batch handling";
    pub const BATCH_FACTOR: &str = "Which factor identifies the batches?";
    pub const NOT_SET: &str = "not set";
}

impl GuideChanges {
    /// The card's rows for these changes against the choices a step last
    /// ran with (`before`), when it has run. A choice that would stay as
    /// it is gives no row.
    pub fn rows(&self, before: Option<&QuickDeSettings>) -> Vec<GuideChangeRow> {
        use guide_words::*;
        let mut rows = Vec::new();
        let mut row = |label: &str, from: Option<String>, to: String| {
            if from.as_deref() != Some(to.as_str()) {
                rows.push(GuideChangeRow {
                    label: label.into(),
                    from,
                    to,
                });
            }
        };
        if let Some(method) = self.method {
            row(
                METHOD,
                before.map(|b| b.method.label().to_string()),
                method.label().to_string(),
            );
        }
        if let Some(cores) = self.cores {
            row("Cores to use", None, cores.to_string());
        }
        if let Some(batch) = &self.batch {
            row(
                BATCH,
                before.map(|b| b.batch.label().to_string()),
                batch.label().to_string(),
            );
            if let Some(factor) = batch.factor() {
                row(
                    BATCH_FACTOR,
                    before.map(|b| b.batch.factor().unwrap_or(NOT_SET).to_string()),
                    factor.to_string(),
                );
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tools_have_their_names() {
        for tool in [GuideAgentTool::State, GuideAgentTool::Suggest] {
            assert_eq!(GuideAgentTool::from_method(tool.method()), Some(tool));
        }
        assert_eq!(GuideAgentTool::from_method("quick_state"), None);
    }

    #[test]
    fn a_suggestion_takes_only_the_choices_the_step_offers() {
        let ok: GuideChanges = serde_json::from_value(serde_json::json!({
            "batch": {"mode": "model", "factor": "day"}, "method": "edger"
        }))
        .unwrap();
        assert_eq!(
            ok.batch,
            Some(QuickDeBatch::Model {
                factor: "day".into()
            })
        );
        // Code, a formula of its own or a file is no choice of the step's.
        for bad in [
            serde_json::json!({"code": "dds <- DESeq(dds)"}),
            serde_json::json!({"formula": "~ day + group"}),
            serde_json::json!({"batch": {"mode": "model"}}),
            serde_json::json!({"method": "wilcoxon"}),
            serde_json::json!({"padj": 0.01}),
        ] {
            assert!(
                serde_json::from_value::<GuideChanges>(bad.clone()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn rows_say_the_change_in_the_guides_words() {
        let changes = GuideChanges {
            batch: Some(QuickDeBatch::Model {
                factor: "day".into(),
            }),
            method: Some(QuickDeMethod::Edger),
            cores: None,
        };
        let rows = changes.rows(None);
        assert_eq!(
            rows.iter()
                .map(|r| (r.label.as_str(), r.from.as_deref(), r.to.as_str()))
                .collect::<Vec<_>>(),
            [
                ("Method", None, "edgeR"),
                ("Batch handling", None, "Batch in the model"),
                ("Which factor identifies the batches?", None, "day"),
            ]
        );
    }
}
