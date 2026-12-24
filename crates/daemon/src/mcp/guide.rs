//! An agent's tools for a guided analysis (`docs/design/ai-guide-plan.md`,
//! Juanjose, 2026-12-13, Q1318–Q1330): `guide_state` reads the Guide's
//! steps from the daemon's record, and `guide_suggest` leaves a change as
//! a card in the Guide, which takes effect only when the user presses
//! Apply there. Neither changes the analysis, so neither asks first.

use anyhow::{Context, Result};
use sandhill_proto::{
    Call, GuideAgentTool, GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStepId,
};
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
Leave running the Guide's steps to the analyst, and don't write under `.sandhill/`, `data/` or \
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
    /// The Guide this agent can run steps and make notebooks in, if any.
    pub(super) fn guide_work(&self) -> Option<GuidedAnalysis> {
        crate::quick::guide_work::works_in(self.project.as_deref())
            .filter(|_| crate::quick::guide_work::supported_agent(self.agent_name()))
    }

    pub(super) async fn guide_tool(
        &self,
        tool: GuideAgentTool,
        args: &Value,
    ) -> Result<Vec<Value>> {
        if matches!(tool, GuideAgentTool::Run | GuideAgentTool::Notebook)
            && self.guide_work().is_none()
        {
            anyhow::bail!("{}", crate::quick::guide_work::NOT_YET);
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

/// What an agent that can work this Guide is told of it, after the rest.
pub(super) fn work_guidance(kind: GuidedKind) -> String {
    // What stays the analyst's, and how the agent helps with it.
    let theirs = match kind.agent_cores_step() {
        Some(step) => {
            let counting = match step {
                GuidedStepId::FindPeaks => "Find the peaks",
                _ => "server counting",
            };
            format!(
                "For {counting} use guide_suggest for the cores; the analyst reviews and starts it."
            )
        }
        None => "The analyst confirms every other step in the Guide: say in words what to look at or change there.".into(),
    };
    // Immunofluorescence's others are never in `then`.
    let steps = kind.agent_steps().iter();
    let steps = steps.filter(|_| kind != GuidedKind::Immunofluorescence);
    let waits: Vec<_> = steps
        .filter(|step| !kind.goes_on_alone(**step))
        .map(|step| step.label_in(kind))
        .collect();
    let alone = if waits.is_empty() {
        "Once approved, a run goes on with the project closed too.".into()
    } else {
        format!(
            "Once approved, a run and its `then` go on with the project closed too, but {} and \
             any step after wait until the analyst opens the project again.",
            waits.join(", ")
        )
    };
    let cells = if kind == GuidedKind::SingleCell {
        " The steps take no changes from you: say in words which cutoff, resolution or method to change and where; \
         the analyst changes it in the Guide, and a run uses the choices shown there. \
         Naming the clusters is the analyst’s: after Marker genes, suggest the names with quick_suggest and wait until they are saved before asking for Compare conditions."
    } else {
        ""
    };
    format!(
        " For {} {} Guide step, use guide_run to ask for the analyst’s Run. \
         Every request waits for their own click on the Sandhill card, including in Bypass permissions and Full Access. \
         The status waiting means that the project is closed in Sandhill and the card waits there: say so and end your turn. \
         Sandhill sends what came of it with the user’s next message, and guide_state’s run_request says what still waits. \
         {alone} \
         {theirs} \
         For additional analysis use guide_notebook with saved tables and add_cell or edit_cell in the notebook it opens.{cells}",
        match kind {
            GuidedKind::Rtqpcr | GuidedKind::Immunofluorescence => "an",
            _ => "a",
        },
        kind.label()
    )
}

/// The suggestion's cores, for the server step of this Guide.
pub(super) fn cores_schema(kind: GuidedKind) -> Option<Value> {
    let step = kind.agent_cores_step()?.label_in(kind);
    Some(json!({"type": "integer", "minimum": 1, "maximum": 1024,
        "description": format!("Cores to use in {step}. The analyst reviews the request and starts it.")}))
}

pub(super) fn work_tools(analysis: &GuidedAnalysis) -> [Value; 2] {
    let kind = analysis.kind;
    let label = kind.label();
    let steps = analysis.agent_steps();
    let named = json!(steps)
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    let cells = kind == GuidedKind::SingleCell;
    let python = analysis.language == GuidedLanguage::Python;
    // The Guide's own order, said here so that a request is not refused
    // for it.
    let order = match kind {
        GuidedKind::SingleCell if python => {
            " Every earlier step must have run. The analyst names the clusters after markers, so a request that runs markers or a step before it ends there; ask for compare and pathways once the names are saved. Pathways needs its gene sets, which the analyst downloads on its page. List the steps to run after it in `then`."
        }
        GuidedKind::SingleCell => {
            " Every earlier step must have run. The analyst names the clusters after markers, so a request that runs markers or a step before it ends there; ask for compare and pathways once the names are saved. List the steps to run after it in `then`."
        }
        GuidedKind::Rtqpcr => {
            " It needs Reference genes confirmed first, and compares the groups the analyst chose in Change…."
        }
        GuidedKind::WesternBlot => {
            " It needs Normalise confirmed first, and compares the groups the analyst chose in Change…."
        }
        GuidedKind::Immunofluorescence => {
            " Image quality needs Your images, Channels and Your samples confirmed first; Find the cells needs the images checked, and can be listed after it in `then`; Compare groups needs the lines the analyst saves in Positive cells and Positive areas, so it is a request of its own."
        }
        _ if !kind.peaks() => "",
        _ if steps.contains(&GuidedStepId::Motifs) => {
            " Find changed regions needs Nearby genes first; Motifs and Pathways need Find changed regions. List the steps to run after it in `then`."
        }
        _ => {
            " Find changed regions needs Nearby genes first; Pathways needs Find changed regions. List the steps to run after it in `then`."
        }
    };
    let stays = if kind.agent_cores_step().is_some() {
        "Server pipeline Start stays with the analyst."
    } else {
        "The analyst confirms every other step."
    };
    let mut asks = json!({"step": {"enum": steps}});
    // Find changed genes or regions is the step that takes changes.
    if steps.contains(&GuidedStepId::Changed) {
        let mut changes = tool_list()[1]["inputSchema"]["properties"]["changes"].clone();
        changes["description"] = json!(format!(
            "Optional choices from guide_state. Only {} takes changes.",
            GuidedStepId::Changed.label_in(kind)
        ));
        asks["changes"] = changes;
    }
    let after: Vec<_> = steps
        .windows(2)
        .filter(|pair| analysis.follows(pair[0], pair[1]))
        .map(|pair| pair[1])
        .collect();
    if !after.is_empty() {
        asks["then"] = json!({"type": "array", "items": {"enum": after}, "uniqueItems": true,
            "description": "Optional following steps, in Guide order, to list on the same approval card."});
    }
    let (first, loads) = match (cells, python) {
        (true, true) => ("cell", "tables and saved cells (.h5ad)"),
        (true, false) => ("chunk", "tables and saved cells (.rds)"),
        _ => ("chunk", "tables"),
    };
    [
        json!({
            "name": "guide_run",
            "description": format!("Ask the analyst to run one local {label} Guide step. Sandhill shows the same Run and Don’t Run card in the conversation and Guide. The analyst must press Run every time. Available steps: {named}.{order} {stays} Never substitute shell or notebook code for this tool."),
            "inputSchema": {"type": "object", "required": ["step"], "additionalProperties": false, "properties": asks},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false},
        }),
        json!({
            "name": "guide_notebook",
            "description": format!("Make and open a notebook beside the {label} Guide. Its first {first} loads saved Guide result {loads}. Use add_cell or edit_cell for the notebook’s own analysis."),
            "inputSchema": {"type": "object", "required": ["name", "files"], "additionalProperties": false, "properties": {
                "name": {"type": "string", "description": "A short notebook name, without a path or extension."},
                "files": {"type": "array", "minItems": 1, "maxItems": 12, "uniqueItems": true,
                    "items": {"type": "string"}, "description": format!("Saved result {loads} listed by guide_state.")}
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

#[cfg(test)]
mod tests {
    use sandhill_proto::{ChipMethod, ChipTarget};

    use super::*;

    fn analysis(kind: GuidedKind, chip: Option<(ChipMethod, ChipTarget)>) -> GuidedAnalysis {
        serde_json::from_value(json!({
            "version": 1, "kind": kind, "name": "one", "inputs": [], "steps": [],
            "reads": {
                "selection": {"organism": "human", "samples": [], "sample_sheet": null},
                "reference": null, "tools": [],
                "atac": chip.map(|(method, target)| json!({
                    "assignments": [], "chip": {"method": method, "target": target},
                })),
            },
        }))
        .unwrap()
    }

    /// An agent is offered the steps of its own Guide, by the names that
    /// Guide uses, and told where the analyst's Start stays.
    #[test]
    fn the_run_tool_offers_the_guides_own_steps() {
        let work_tools = |kind| work_tools(&analysis(kind, None));
        let [rna, notebook] = work_tools(GuidedKind::BulkRnaseq);
        let steps = |tool: &Value| tool["inputSchema"]["properties"]["step"]["enum"].clone();
        assert_eq!(steps(&rna), json!(["quality", "changed", "pathways"]));
        assert_eq!(
            rna["description"],
            "Ask the analyst to run one local Bulk RNA-seq Guide step. Sandhill shows the same Run and Don’t Run card in the conversation and Guide. The analyst must press Run every time. Available steps: quality, changed, pathways. Server pipeline Start stays with the analyst. Never substitute shell or notebook code for this tool."
        );
        assert!(
            notebook["description"]
                .as_str()
                .unwrap()
                .contains("beside the Bulk RNA-seq Guide")
        );
        assert!(work_guidance(GuidedKind::BulkRnaseq).contains(
            " For server counting use guide_suggest for the cores; the analyst reviews and starts it."
        ));

        let [atac, _] = work_tools(GuidedKind::BulkAtacseq);
        assert_eq!(
            steps(&atac),
            json!(["quality", "nearby-genes", "changed", "motifs", "pathways"])
        );
        assert_eq!(
            atac["inputSchema"]["properties"]["then"]["items"]["enum"],
            json!(["nearby-genes", "changed", "motifs", "pathways"])
        );
        let changes = &atac["inputSchema"]["properties"]["changes"]["description"];
        assert!(changes.as_str().unwrap().contains("Find changed regions"));
        assert!(work_guidance(GuidedKind::BulkAtacseq).contains("For Find the peaks use"));
        // What waits for a window is said before it is asked for.
        for (kind, said) in [
            (
                GuidedKind::BulkAtacseq,
                "too, but Motifs, Pathways and any step after wait",
            ),
            (GuidedKind::Rtqpcr, "goes on with the project closed too."),
            (
                GuidedKind::Immunofluorescence,
                "goes on with the project closed too.",
            ),
        ] {
            assert!(
                work_guidance(kind).contains(said),
                "{}",
                work_guidance(kind)
            );
        }
        assert!(
            cores_schema(GuidedKind::BulkAtacseq).unwrap()["description"]
                .as_str()
                .unwrap()
                .contains("Find the peaks")
        );
        // ChIP-seq's Guide has the same, but for a histone mark no Motifs.
        for (method, target, motifs) in [
            (ChipMethod::ChipSeq, ChipTarget::Factor, true),
            (ChipMethod::CutRun, ChipTarget::Factor, true),
            (ChipMethod::ChipSeq, ChipTarget::SharpMark, false),
            (ChipMethod::CutTag, ChipTarget::BroadMark, false),
        ] {
            let chip = analysis(GuidedKind::ChipCut, Some((method, target)));
            let [run, _] = super::work_tools(&chip);
            let said = run["description"].as_str().unwrap();
            let expected = if motifs {
                assert!(said.contains("Motifs and Pathways need Find changed regions."));
                json!(["quality", "nearby-genes", "changed", "motifs", "pathways"])
            } else {
                assert!(said.contains("; Pathways needs Find changed regions."));
                assert!(!said.contains("otifs"), "{said}");
                json!(["quality", "nearby-genes", "changed", "pathways"])
            };
            assert_eq!(steps(&run), expected);
            assert!(said.contains("one local ChIP-seq, CUT&RUN or CUT&Tag Guide step"));
        }
        assert!(work_guidance(GuidedKind::ChipCut).contains("For Find the peaks use"));
    }

    /// RT-qPCR, Western blot and Immunofluorescence run on this Mac, and
    /// the analyst confirms most of their steps: the agent is offered the
    /// others, with no cores, no server and no changes to a choice.
    #[test]
    fn the_run_tool_leaves_what_the_analyst_confirms_to_them() {
        for (kind, offered, after) in [
            (GuidedKind::Rtqpcr, json!(["compare-groups"]), Value::Null),
            (
                GuidedKind::WesternBlot,
                json!(["compare-groups"]),
                Value::Null,
            ),
            (
                GuidedKind::Immunofluorescence,
                json!(["image-quality", "find-cells", "compare-groups"]),
                json!(["find-cells"]),
            ),
        ] {
            let [run, notebook] = work_tools(&analysis(kind, None));
            let asks = &run["inputSchema"]["properties"];
            assert_eq!(asks["step"]["enum"], offered, "{kind:?}");
            assert_eq!(asks["then"]["items"]["enum"], after, "{kind:?}");
            assert!(asks.get("changes").is_none(), "{kind:?}");
            let words = [
                run["description"].as_str().unwrap(),
                &work_guidance(kind),
                notebook["description"].as_str().unwrap(),
            ]
            .join(" ");
            assert!(words.contains(&format!("one local {} Guide step", kind.label())));
            assert!(words.contains("The analyst must press Run every time."));
            assert!(words.contains("The analyst confirms every other step"));
            assert!(!words.contains("erver") && !words.contains("cores"));
            assert!(cores_schema(kind).is_none(), "{kind:?}");
        }
    }

    /// Single-cell's steps by language, without the names, which are the
    /// analyst's, and without choices to change, which it has none of.
    #[test]
    fn single_cell_offers_its_languages_steps_and_leaves_the_names() {
        for (language, steps, first, saved) in [
            (
                GuidedLanguage::R,
                json!(["quality", "clusters", "markers", "compare", "pathways"]),
                "Its first chunk loads",
                ".rds",
            ),
            (
                GuidedLanguage::Python,
                json!([
                    "quality",
                    "normalise",
                    "clusters",
                    "markers",
                    "compare",
                    "pathways"
                ]),
                "Its first cell loads",
                ".h5ad",
            ),
        ] {
            let mut cells = analysis(GuidedKind::SingleCell, None);
            cells.language = language;
            let [run, notebook] = super::work_tools(&cells);
            let properties = &run["inputSchema"]["properties"];
            assert_eq!(properties["step"]["enum"], steps);
            // No card passes the names: Compare conditions is asked for
            // on its own, or with Pathways after it.
            let after = properties["then"]["items"]["enum"].as_array().unwrap();
            assert!(after.contains(&json!("markers")) && after.contains(&json!("pathways")));
            assert!(!after.contains(&json!("compare")));
            assert!(properties["changes"].is_null());
            let said = run["description"].as_str().unwrap();
            assert!(said.contains("one local Single-cell RNA-seq Guide step"));
            assert!(said.contains("once the names are saved"));
            assert_eq!(
                said.contains("downloads on its page"),
                language == GuidedLanguage::Python
            );
            let said = notebook["description"].as_str().unwrap();
            assert!(said.contains(first) && said.contains(saved), "{said}");
        }
        let told = work_guidance(GuidedKind::SingleCell);
        assert!(told.contains("For server counting use"));
        assert!(told.contains("Naming the clusters is the analyst’s"));
        assert!(cores_schema(GuidedKind::SingleCell).is_some());
        for bulk in [
            GuidedKind::BulkRnaseq,
            GuidedKind::BulkAtacseq,
            GuidedKind::ChipCut,
        ] {
            assert!(!work_guidance(bulk).contains("clusters"));
        }
    }
}
