//! An agent's tools for a guided analysis (`docs/design/ai-guide-plan.md`,
//! Juanjose, 2026-12-13, Q1318–Q1330): `guide_state` reads the Guide's
//! steps from the daemon's record, and `guide_suggest` leaves a change as
//! a card in the Guide, which takes effect only when the user presses
//! Apply there. Neither changes the analysis, so neither asks first.

use anyhow::{Context, Result};
use sandhill_proto::{Call, GuideAgentTool};
use serde_json::{Value, json};

use super::{Tools, text_item};

pub(crate) use crate::quick::guide_ai::is_guided;

/// What an agent is told in a guided analysis, in place of Explore a
/// Table's words (which said "There is no editor in this window").
pub(crate) const GUIDANCE: &str = "You are helping with a guided analysis in Sandhill. \
The Guide, the first tab of the project's window, runs Sandhill's own tested steps on the \
user's data and keeps their record. Call guide_state first: it lists every step with its \
state and gives one step in full (the one open in the Guide, or the one you name): its \
choices, its result, its numbers, its checks and warnings, its figures and its files, in \
the Guide's own words. Answer from those. Use plain words and say what the data cannot \
show. Never name a direction, a cutoff or a result the analysis doesn't record. \
A message may say which step, figure or check it is about (\"Sandhill: the user is asking \
about the Guide: …\"): read that step with guide_state before you answer. \
guide_state never holds a table's rows: read a table with view_table or from the file the \
step names, and open a figure's picture file when you need to look at it. \
You don't run the Guide's steps, and you don't write under `.sandhill/`, `data/` or \
`results/`. When a step's choices should change, call guide_suggest with the step, the \
choices, a short title and one sentence of reason: it becomes a card in the Guide and \
changes nothing until the user presses Apply there, and the step runs only when the user \
runs it. Say that the suggestion is waiting in the Guide. guide_state's can_suggest says \
which choices a step takes; for any other change, say in words what to change and where in \
the Guide. Checks establish technical facts. Biological conclusions need the user's own \
judgement. Ordinary questions do not authorize installing packages or downloading data. \
quick_state and quick_make still work on the analysis's tables. \
For a single-cell analysis, quick_state lists each cluster with its top markers: suggest a \
cluster name only through quick_suggest with cluster_names and at least two of that \
cluster's top markers, use Unknown when the evidence is weak, and never treat a reference \
from another tissue as proof; the user confirms every name. \
After a finished reply, offer one or two short next steps as `<!-- next: First step | Second step -->`.";

pub(crate) const GUIDANCE_R: &str = "For Compare conditions, samples are the experimental units. \
A change in expression within a cell type is different from a change in its share of cells. \
Say that the shares were tested only when propeller results are present; otherwise the figure is \
descriptive only. Explain skipped cell types from the reported checks. \
For something the Guide has no step for, only write your own R code if the user asks. Run it in \
the project's R session and say that it was made by AI code.";

pub(crate) const GUIDANCE_PYTHON: &str = "This guided analysis uses Python. Continue from the \
completed Guide steps and the files guide_state names. For requested work by hand, use \
OmicVerse 2.4.3 and follow the Guide's calls and defaults. If the user asks for something the \
Guide has no step for, use Python in the project's session and say that it was made by AI code. \
Send cluster name suggestions only through `quick_suggest` with `cluster_names`. \
Use the Guide's Compare conditions step for changes within a cell type. Its unit is the sample. \
Say the shares were tested only when `facts.shares_tested` is true. Use scCODA's reference and \
credible changes from `facts.sccoda`, and explain skipped comparisons from the reported checks.";

impl Tools {
    pub(super) fn guide_work_available(&self) -> bool {
        self.agent_name() == Some("Codex")
            && self.project.as_ref().is_some_and(|project| {
                crate::quick::guided::read(std::path::Path::new(project))
                    .is_ok_and(|analysis| analysis.kind == sandhill_proto::GuidedKind::BulkRnaseq)
            })
    }

    pub(super) async fn guide_tool(
        &self,
        tool: GuideAgentTool,
        args: &Value,
    ) -> Result<Vec<Value>> {
        if matches!(tool, GuideAgentTool::Run | GuideAgentTool::Notebook)
            && !self.guide_work_available()
        {
            anyhow::bail!(
                "Guide runs and notebooks are available in a Bulk RNA-seq Codex conversation."
            );
        }
        let project = self
            .project
            .as_ref()
            .filter(|_| self.guided)
            .context("This tool is only available in a guided analysis.")?;
        let reply: Value = self
            .client()
            .await?
            .call(Call::GuideAgent {
                project: project.clone(),
                tool,
                params: args.clone(),
                agent: self.agent_name().map(str::to_owned),
                conversation: self.terminal.clone(),
            })
            .await?;
        Ok(vec![text_item(&reply.to_string())])
    }
}

pub(super) fn work_tools() -> [Value; 2] {
    let mut changes = tool_list()[1]["inputSchema"]["properties"]["changes"].clone();
    changes["description"] =
        json!("Optional choices from guide_state. Only Find changed genes takes changes.");
    [
        json!({
            "name": "guide_run",
            "description": "Ask the analyst to run one local Bulk RNA-seq Guide step. Sandhill shows the same Run and Don’t Run card in the conversation and Guide. The analyst must press Run every time. Available steps: quality, changed, pathways. Server pipeline Start stays with the analyst. Never substitute shell or notebook code for this tool.",
            "inputSchema": {"type": "object", "required": ["step"], "additionalProperties": false, "properties": {
                "step": {"enum": ["quality", "changed", "pathways"]},
                "changes": changes,
                "then": {"type": "array", "items": {"enum": ["changed", "pathways"]}, "uniqueItems": true,
                    "description": "Optional following steps, in Guide order, to list on the same approval card."}
            }},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false},
        }),
        json!({
            "name": "guide_notebook",
            "description": "Make and open a notebook beside the Bulk RNA-seq Guide. Its first chunk loads saved Guide result tables. Use add_cell or edit_cell for the notebook’s own analysis.",
            "inputSchema": {"type": "object", "required": ["name", "files"], "additionalProperties": false, "properties": {
                "name": {"type": "string", "description": "A short notebook name, without a path or extension."},
                "files": {"type": "array", "minItems": 1, "maxItems": 12, "uniqueItems": true,
                    "items": {"type": "string"}, "description": "Saved result tables listed by guide_state."}
            }},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false},
        }),
    ]
}

/// The tools that change nothing by themselves and so never ask first,
/// though one of them leaves a card: `guide_suggest`.
pub(crate) const NEVER_ASK: [&str; 1] = ["guide_suggest"];

pub(super) fn tool_list() -> [Value; 2] {
    [
        json!({
            "name": GuideAgentTool::State.method(),
            "title": "Read the Guide",
            "description": "Read the guided analysis: every step with its state and result, and one step in full: its choices, result, numbers, checks and warnings, figures, files, methods, and the suggestions waiting on it. Without `step`, the step open in the Guide. It never returns a table's rows.",
            "inputSchema": {"type": "object", "additionalProperties": false, "properties": {
                "step": {"type": "string", "description": "A step's id from the `steps` list (for example quality, changed, pathways), to read that step instead of the open one."}
            }},
            "annotations": {"readOnlyHint": true},
        }),
        json!({
            "name": GuideAgentTool::Suggest.method(),
            "title": "Suggest a change to a step",
            "description": "Suggest a change to a step's choices. It shows as a card in the Guide and changes nothing: it takes effect only if the user presses Apply there, and the step runs only when the user runs it. Only choices guide_state lists under can_suggest are taken; everything else is refused with the reason.",
            "inputSchema": {"type": "object", "required": ["step", "title", "reason", "changes"], "additionalProperties": false, "properties": {
                "step": {"type": "string", "description": "The step's id from guide_state."},
                "title": {"type": "string", "description": "What the change does, in a few plain words: \"Compare within each day\"."},
                "reason": {"type": "string", "description": "One sentence on why, from the analysis's own results."},
                "changes": {"type": "object", "additionalProperties": false, "properties": {
                    "method": {"enum": ["deseq2", "edger", "limma"]},
                    "batch": {"type": "object", "required": ["mode"], "additionalProperties": false, "properties": {
                        "mode": {"enum": ["none", "model", "pairs", "sva", "ruv", "combat_seq", "combat_ref"]},
                        "factor": {"type": "string", "description": "For model, pairs, combat_seq and combat_ref: one of can_suggest.batch_factors."}
                    }}
                }}
            }},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false},
        }),
    ]
}
