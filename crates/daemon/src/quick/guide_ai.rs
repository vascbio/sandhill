//! The AI and the Guide (`docs/design/ai-guide-plan.md`, Juanjose,
//! 2026-12-13, Q1318–Q1330): what an agent reads of a guided analysis,
//! and the changes it suggests to a step.
//!
//! `state` is made from the record alone, in the Guide's own words, and
//! never carries a table's rows: the agent reads tables itself, as before.
//! `suggest` keeps a suggestion beside the record; it changes nothing in
//! the analysis. A suggestion is choices as data, and only choices the
//! step's own Change… offers.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use sandhill_proto::{
    GUIDE_SUGGESTIONS, GUIDE_SUGGESTIONS_KEPT, GuideChanges, GuideSuggestion, GuideSuggestionState,
    GuideSuggestions, GuidedAnalysis, GuidedKind, GuidedOutcome, GuidedStatus, GuidedStep,
    GuidedStepId, QuickCard, QuickDeBatch, QuickDeSettings, QuickRequest, guide_words,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::files::write_atomic;

use super::{folder, guided};

/// The longest a step's numbers or requests go to the agent as they are.
const WHOLE_LIMIT: usize = 4000;
const TITLE_LIMIT: usize = 90;
const REASON_LIMIT: usize = 400;

/// What `guide_suggest` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suggested {
    pub step: GuidedStepId,
    pub title: String,
    pub reason: String,
    pub changes: GuideChanges,
}

/// Whether `project` is a guided analysis: it has a record.
pub fn is_guided(project: Option<&str>) -> bool {
    project.is_some_and(|project| {
        Path::new(project)
            .join(sandhill_proto::GUIDED_RECORD)
            .is_file()
    })
}

/// The pipeline's step has finished, so its Start is past.
fn counted(step: &GuidedStep) -> bool {
    matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning)
}

/// The steps a suggestion can change, so far: Find changed genes (and
/// regions) of the Bulk Guides (Q1329: Bulk RNA-seq first).
pub fn takes_suggestions(analysis: &GuidedAnalysis, step: GuidedStepId) -> bool {
    step == GuidedStepId::Changed
        && matches!(
            analysis.kind,
            GuidedKind::BulkRnaseq | GuidedKind::BulkAtacseq | GuidedKind::ChipCut
        )
}

fn status_words(step: &GuidedStep) -> String {
    match step.status {
        GuidedStatus::NotRun => "not run".into(),
        GuidedStatus::Done => "done".into(),
        GuidedStatus::Warning => "done, with a warning".into(),
        GuidedStatus::OutOfDate => {
            let why = step.why.as_ref().map(|why| format!(". {why}"));
            "out of date: it needs to run again".to_string() + &why.unwrap_or_default()
        }
    }
}

fn outcome_words(outcome: GuidedOutcome) -> &'static str {
    match outcome {
        GuidedOutcome::Pass => "pass",
        GuidedOutcome::Warning => "warning",
        GuidedOutcome::Fail => "fail",
    }
}

/// The settings Find changed genes last ran with.
pub fn ran_with(step: &GuidedStep) -> Option<&QuickDeSettings> {
    step.requests.iter().find_map(|request| match request {
        QuickRequest::Differential { settings, .. } => Some(&**settings),
        _ => None,
    })
}

fn duration_words(ms: u64) -> String {
    let seconds = ms / 1000;
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60),
    }
}

/// A value as it is when short, else only its short top-level entries.
fn bounded(value: &Value) -> Value {
    if value.is_null() || value.to_string().len() <= WHOLE_LIMIT {
        return value.clone();
    }
    let mut kept = serde_json::Map::new();
    if let Some(map) = value.as_object() {
        for (key, entry) in map {
            let short = match entry {
                Value::Number(_) | Value::Bool(_) => true,
                Value::String(text) => text.len() <= 200,
                _ => false,
            };
            if short {
                kept.insert(key.clone(), entry.clone());
            }
        }
    }
    kept.insert(
        "note".into(),
        json!("The rest is in the step's tables: read them when you need them."),
    );
    Value::Object(kept)
}

/// The names of the factors Batch handling could take: every factor of
/// the card but the one compared.
fn batch_factors(card: &QuickCard, before: Option<&QuickDeSettings>) -> Vec<String> {
    let factors = card
        .factors
        .as_ref()
        .and_then(|known| known.usable())
        .cloned()
        .unwrap_or_default();
    // The factor compared: the last run's first, else the card's first.
    let compared = before
        .and_then(|settings| settings.design.factors.first())
        .or(factors.first())
        .map(|factor| factor.name.clone());
    factors
        .into_iter()
        .filter(|factor| Some(&factor.name) != compared.as_ref() && factor.levels.len() >= 2)
        .map(|factor| factor.name)
        .collect()
}

fn choices_of(settings: &QuickDeSettings) -> Value {
    let mut list = vec![
        json!({"choice": guide_words::METHOD, "value": settings.method.label()}),
        json!({"choice": "Design", "value": settings.design.formula}),
        json!({"choice": guide_words::BATCH, "value": settings.batch.label()}),
    ];
    if let Some(factor) = settings.batch.factor() {
        list.push(json!({"choice": guide_words::BATCH_FACTOR, "value": factor}));
    }
    list.push(json!({
        "choice": "Changed means",
        "value": format!(
            "adjusted p below {} and |log2 fold change| above {}",
            settings.cutoffs.padj, settings.cutoffs.lfc
        ),
    }));
    let compared: Vec<String> = settings
        .outputs
        .iter()
        .map(|output| {
            format!(
                "{} vs {}",
                output.comparison.higher, output.comparison.lower
            )
        })
        .collect();
    if !compared.is_empty() {
        list.push(json!({"choice": "Compares", "value": compared.join("; ")}));
    }
    Value::Array(list)
}

fn suggestion_json(suggestion: &GuideSuggestion) -> Value {
    json!({
        "id": suggestion.id,
        "title": suggestion.title,
        "state": suggestion.state,
        "changes": suggestion.rows,
    })
}

/// What the agent reads: every step in a line, and one step in full
/// (`asked`, else the one open in the window, else the first not done).
pub fn state(
    project: &Path,
    open: Option<GuidedStepId>,
    asked: Option<GuidedStepId>,
) -> Result<Value> {
    let analysis = guided::read(project)?;
    let card = folder::card(project).unwrap_or_default();
    let kept = read_suggestions(project).unwrap_or_default();
    let waiting = |step: GuidedStepId| {
        kept.list
            .iter()
            .filter(|s| s.step == step && s.state == GuideSuggestionState::Waiting)
            .count()
    };
    let known = |id: GuidedStepId| analysis.steps.iter().any(|step| step.id == id);
    if let Some(asked) = asked {
        ensure!(
            known(asked),
            "This analysis has no step {asked:?}. Its steps are listed by guide_state without `step`."
        );
    }
    let shown = asked
        .or(open.filter(|id| known(*id)))
        .or_else(|| {
            analysis
                .steps
                .iter()
                .find(|step| !matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning))
                .map(|step| step.id)
        })
        .or(analysis.steps.last().map(|step| step.id));
    let steps: Vec<Value> = analysis
        .steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let warnings = step
                .checks
                .iter()
                .filter(|check| check.outcome != GuidedOutcome::Pass)
                .count();
            json!({
                "number": index + 1,
                "step": step.id,
                "name": step.id.label_in(analysis.kind),
                "status": status_words(step),
                "result": step.sentence,
                "warnings": warnings,
                "suggestions_waiting": waiting(step.id),
            })
        })
        .collect();
    let detail = shown
        .and_then(|id| analysis.steps.iter().find(|step| step.id == id))
        .map(|step| step_json(&analysis, &card, &kept, step));
    Ok(json!({
        "analysis": {
            "kind": analysis.kind.label(),
            "name": analysis.name,
            "language": analysis.language,
            "inputs": analysis.inputs.iter().map(|input| json!({"role": input.role, "file": input.file})).collect::<Vec<_>>(),
        },
        "open_step": open.filter(|id| known(*id)),
        "steps": steps,
        "step": detail,
    }))
}

fn step_json(
    analysis: &GuidedAnalysis,
    card: &QuickCard,
    kept: &GuideSuggestions,
    step: &GuidedStep,
) -> Value {
    let before = ran_with(step);
    let mut detail = json!({
        "step": step.id,
        "name": step.id.label_in(analysis.kind),
        "status": status_words(step),
        "what_it_is_for": guided::explanation_for(analysis, step.id),
        "result": step.sentence,
        "checks": step.checks.iter().map(|check| json!({"outcome": outcome_words(check.outcome), "text": check.text})).collect::<Vec<_>>(),
        "numbers": bounded(&step.facts),
        "figures": step.figures.iter().map(|figure| json!({"label": figure.label, "file": figure.file, "drawn_from_table": figure.table})).collect::<Vec<_>>(),
        "files": step.outputs,
        "left_out": step.left_out.iter().map(|out| json!({"sample": out.sample, "reason": out.reason})).collect::<Vec<_>>(),
        "methods": step.methods,
        "last_run_took": step.last_run_ms.map(duration_words),
        "suggestions": kept.list.iter().filter(|s| s.step == step.id).map(suggestion_json).collect::<Vec<_>>(),
    });
    if let Some(settings) = before {
        detail["choices"] = choices_of(settings);
    } else if !step.requests.is_empty() {
        let requests = serde_json::to_value(&step.requests).unwrap_or_default();
        detail["requests"] = if requests.to_string().len() <= WHOLE_LIMIT {
            requests
        } else {
            Value::Array(
                step.requests
                    .iter()
                    .filter_map(|request| serde_json::to_value(request).ok())
                    .map(|request| request["action"].clone())
                    .collect(),
            )
        };
    }
    detail["can_suggest"] = if takes_suggestions(analysis, step.id) {
        json!({
            "method": ["deseq2", "edger", "limma"],
            "batch": ["none", "model", "pairs", "sva", "ruv", "combat_seq", "combat_ref"],
            "batch_factors": batch_factors(card, before),
        })
    } else if analysis.kind.agent_cores_step() == Some(step.id)
        && analysis.reads.is_some()
        && !counted(step)
    {
        json!({"cores": "A positive whole number. The analyst reviews this choice and starts the count."})
    } else {
        Value::Null
    };
    detail
}

fn read_suggestions(project: &Path) -> Result<GuideSuggestions> {
    match fs::read(project.join(GUIDE_SUGGESTIONS)) {
        Ok(bytes) => serde_json::from_slice(&bytes).context("The suggestions can't be read."),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(GuideSuggestions::default()),
        Err(err) => Err(err).context("The suggestions can't be read."),
    }
}

fn write_suggestions(project: &Path, kept: &GuideSuggestions) -> Result<()> {
    write_atomic(
        &project.join(GUIDE_SUGGESTIONS),
        &serde_json::to_vec_pretty(kept)?,
    )
    .context("cannot keep the suggestion")
}

/// The suggestions an analysis keeps, newest first.
pub fn suggestions(project: &Path) -> Result<Vec<GuideSuggestion>> {
    let mut list = read_suggestions(project)?.list;
    list.reverse();
    Ok(list)
}

/// One sentence, trimmed, in one line.
fn one_line(text: &str, limit: usize, what: &str) -> Result<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    ensure!(!text.is_empty(), "Give the suggestion a {what}.");
    ensure!(
        text.chars().count() <= limit,
        "Keep the {what} under {limit} characters."
    );
    Ok(text)
}

/// Checks a suggestion against what the step's own Change… offers, and
/// says the change in the Guide's words. Changes nothing.
pub fn checked(
    analysis: &GuidedAnalysis,
    card: &QuickCard,
    input: &Suggested,
) -> Result<Vec<sandhill_proto::GuideChangeRow>> {
    let step = analysis
        .steps
        .iter()
        .find(|step| step.id == input.step)
        .with_context(|| format!("This analysis has no step {:?}.", input.step))?;
    if let Some(cores) = input.changes.cores {
        let counting = analysis.kind.agent_cores_step();
        ensure!(
            counting == Some(input.step)
                && analysis.reads.is_some()
                && input.changes.method.is_none()
                && input.changes.batch.is_none()
                && (1..=1024).contains(&cores),
            "{} takes a whole core count from 1 to 1024, with no other changes.",
            counting
                .unwrap_or(GuidedStepId::CountReads)
                .label_in(analysis.kind)
        );
        ensure!(
            !counted(step),
            "{} has run already: its cores are chosen before Start.",
            input.step.label_in(analysis.kind)
        );
        return Ok(input.changes.rows(None));
    }
    ensure!(
        takes_suggestions(analysis, input.step),
        "{} can't take a suggestion yet: say the change in words, and the user makes it in the Guide.",
        input.step.label_in(analysis.kind)
    );
    ensure!(
        !input.changes.is_empty(),
        "Name at least one choice to change: method or batch."
    );
    let before = ran_with(step);
    if let Some(batch) = &input.changes.batch
        && let Some(factor) = batch.factor()
    {
        let offered = batch_factors(card, before);
        if !offered.iter().any(|name| name == factor) {
            if offered.is_empty() {
                bail!(
                    "The samples have no factor that could name the batches. The user adds one in Your samples first."
                );
            }
            bail!(
                "{factor} is not a factor Batch handling can take here. It offers: {}.",
                offered.join(", ")
            );
        }
    }
    if matches!(input.changes.batch, Some(QuickDeBatch::None))
        && before.is_some_and(|settings| settings.batch == QuickDeBatch::None)
        && input.changes.method.is_none()
    {
        bail!("The step already ran with these choices.");
    }
    let rows = input.changes.rows(before);
    ensure!(!rows.is_empty(), "The step already ran with these choices.");
    Ok(rows)
}

/// Keeps a suggestion beside the record, to show as a card in the Guide.
/// An earlier one from the same conversation for the same choices of the
/// same step, still waiting, is replaced.
pub fn suggest(
    project: &Path,
    input: Suggested,
    agent: Option<String>,
    conversation: Option<String>,
    now_ms: i64,
) -> Result<GuideSuggestion> {
    let analysis = guided::read(project)?;
    let card = folder::card(project).unwrap_or_default();
    let rows = checked(&analysis, &card, &input)?;
    let title = one_line(&input.title, TITLE_LIMIT, "title")?;
    let reason = one_line(&input.reason, REASON_LIMIT, "reason")?;
    let _lock = guided::record_lock(project)?;
    let mut kept = read_suggestions(project)?;
    for earlier in &mut kept.list {
        let same_choices = (earlier.changes.method.is_some() && input.changes.method.is_some())
            || (earlier.changes.batch.is_some() && input.changes.batch.is_some())
            || (earlier.changes.cores.is_some() && input.changes.cores.is_some());
        if earlier.state == GuideSuggestionState::Waiting
            && earlier.step == input.step
            && earlier.conversation == conversation
            && same_choices
        {
            earlier.state = GuideSuggestionState::Replaced;
        }
    }
    kept.next += 1;
    let suggestion = GuideSuggestion {
        id: format!("s{}", kept.next),
        step: input.step,
        title,
        reason,
        changes: input.changes,
        rows,
        agent: agent.unwrap_or_else(|| "The AI".into()),
        conversation,
        at_ms: now_ms,
        state: GuideSuggestionState::Waiting,
    };
    kept.list.push(suggestion.clone());
    trim(&mut kept);
    write_suggestions(project, &kept)?;
    Ok(suggestion)
}

/// The waiting suggestions stay; the oldest decided ones go first.
fn trim(kept: &mut GuideSuggestions) {
    while kept.list.len() > GUIDE_SUGGESTIONS_KEPT {
        let Some(index) = kept
            .list
            .iter()
            .position(|s| s.state != GuideSuggestionState::Waiting)
        else {
            kept.list.remove(0);
            continue;
        };
        kept.list.remove(index);
    }
}

/// Apply or Dismiss, as the user chose on the card. Only a waiting
/// suggestion can be decided, and it can't go back to waiting.
pub fn set_state(project: &Path, id: &str, state: GuideSuggestionState) -> Result<()> {
    ensure!(
        matches!(
            state,
            GuideSuggestionState::Applied | GuideSuggestionState::Dismissed
        ),
        "A suggestion is applied or dismissed."
    );
    let _lock = guided::record_lock(project)?;
    let mut kept = read_suggestions(project)?;
    let found = kept
        .list
        .iter_mut()
        .find(|suggestion| suggestion.id == id)
        .context("That suggestion is no longer there.")?;
    ensure!(
        found.state == GuideSuggestionState::Waiting,
        "That suggestion was already decided."
    );
    found.state = state;
    write_suggestions(project, &kept)
}

/// What `guide_suggest` answers: the card is waiting, and nothing changed.
pub fn suggested_reply(analysis_kind: GuidedKind, suggestion: &GuideSuggestion) -> Value {
    json!({
        "suggestion": suggestion.id,
        "step": suggestion.step.label_in(analysis_kind),
        "shown_as": suggestion.rows,
        "state": "waiting",
        "note": "The suggestion is a card in the Guide. Nothing has changed: it takes effect only if the user presses Apply there, and the step runs only when the user runs it. Tell the user it is there; guide_state says later whether it was applied or dismissed.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use sandhill_proto::{
        GuidedCheck, GuidedLanguage, Known, QuickComparison, QuickCutoffs, QuickDeContrast,
        QuickDeDesign, QuickDeMethod, QuickDeOutput, QuickFactor,
    };

    fn factor(name: &str, levels: &[&str]) -> QuickFactor {
        QuickFactor::from_pairs(
            name.into(),
            levels
                .iter()
                .enumerate()
                .flat_map(|(i, level)| {
                    (1..=3).map(move |rep| (format!("S{i}_{rep}"), (*level).to_string()))
                })
                .collect(),
        )
    }

    fn card() -> QuickCard {
        QuickCard {
            factors: Some(Known::told(vec![
                factor("group", &["Vehicle", "R1881"]),
                factor("day", &["1", "2", "3"]),
                factor("lane", &["A"]),
            ])),
            ..QuickCard::default()
        }
    }

    fn settings(batch: QuickDeBatch) -> QuickDeSettings {
        QuickDeSettings {
            method: QuickDeMethod::Deseq2,
            chip: false,
            fragments: false,
            design: QuickDeDesign {
                formula: "~ group".into(),
                factors: vec![factor("group", &["Vehicle", "R1881"])],
                numeric: None,
                combined: None,
            },
            reduced: None,
            batch,
            shrink: false,
            quality_weights: false,
            low_expression: None,
            gene: "gene".into(),
            label: None,
            samples: Vec::new(),
            cutoffs: QuickCutoffs::default(),
            outputs: vec![QuickDeOutput {
                name: "counts_deseq2_R1881_vs_Vehicle".into(),
                comparison: QuickComparison {
                    higher: "R1881".into(),
                    lower: "Vehicle".into(),
                },
                contrast: QuickDeContrast::Levels {
                    factor: "group".into(),
                    higher: "R1881".into(),
                    lower: "Vehicle".into(),
                    at: Vec::new(),
                },
            }],
            normalized: "counts_deseq2_normalized".into(),
            directory: "results".into(),
            library_sizes: None,
            normalise: None,
            annotation_file: None,
        }
    }

    fn analysis(kind: GuidedKind, ran: Option<QuickDeBatch>) -> GuidedAnalysis {
        let mut steps: Vec<GuidedStep> = kind
            .steps_in(GuidedLanguage::R)
            .iter()
            .map(|id| GuidedStep::new(*id))
            .collect();
        if let Some(batch) = ran {
            let step = steps
                .iter_mut()
                .find(|step| step.id == GuidedStepId::Changed)
                .unwrap();
            step.status = GuidedStatus::Done;
            step.requests = vec![QuickRequest::Differential {
                table: "counts".into(),
                settings: Box::new(settings(batch)),
            }];
            step.sentence = Some("R1881 vs Vehicle: 742 higher and 542 lower.".into());
            step.checks = vec![GuidedCheck {
                outcome: GuidedOutcome::Pass,
                text: "Each group has 3 samples.".into(),
            }];
            step.last_run_ms = Some(48_000);
        }
        serde_json::from_value(json!({
            "version": 1, "kind": kind, "name": "LNCaP R1881", "inputs": [], "steps": steps,
        }))
        .unwrap()
    }

    fn day() -> Suggested {
        Suggested {
            step: GuidedStepId::Changed,
            title: "Compare within each day".into(),
            reason: "The day-2 samples sit apart on the PCA.".into(),
            changes: GuideChanges {
                batch: Some(QuickDeBatch::Model {
                    factor: "day".into(),
                }),
                ..GuideChanges::default()
            },
        }
    }

    #[test]
    fn a_suggestion_is_said_in_the_guides_words_against_the_last_run() {
        let ran = analysis(GuidedKind::BulkRnaseq, Some(QuickDeBatch::None));
        let rows = checked(&ran, &card(), &day()).unwrap();
        let said: Vec<_> = rows
            .iter()
            .map(|row| {
                format!(
                    "{}: {} → {}",
                    row.label,
                    row.from.as_deref().unwrap(),
                    row.to
                )
            })
            .collect();
        assert_eq!(
            said,
            [
                "Batch handling: None → Batch in the model",
                "Which factor identifies the batches?: not set → day",
            ]
        );
        // Before the step has run nothing is known of its choices.
        let fresh = analysis(GuidedKind::BulkRnaseq, None);
        let rows = checked(&fresh, &card(), &day()).unwrap();
        assert!(rows.iter().all(|row| row.from.is_none()));
    }

    #[test]
    fn only_choices_the_step_offers_are_taken() {
        let ran = analysis(GuidedKind::BulkRnaseq, Some(QuickDeBatch::None));
        let refused =
            |input: Suggested| format!("{:#}", checked(&ran, &card(), &input).unwrap_err());
        // The factor compared, one of a single level and one that isn't there.
        for name in ["group", "lane", "donor"] {
            let mut input = day();
            input.changes.batch = Some(QuickDeBatch::Model {
                factor: name.into(),
            });
            assert!(
                refused(input).contains("Batch handling can take here. It offers: day."),
                "{name}"
            );
        }
        // Nothing to change, and the choices it already ran with.
        let mut input = day();
        input.changes = GuideChanges::default();
        assert!(refused(input).contains("Name at least one choice"));
        let mut input = day();
        input.changes = GuideChanges {
            method: Some(QuickDeMethod::Deseq2),
            ..GuideChanges::default()
        };
        assert!(refused(input).contains("already ran with these choices"));
        // Another step, and a Guide whose steps take none yet.
        let mut input = day();
        input.step = GuidedStepId::Quality;
        assert!(refused(input).contains("Quality check can't take a suggestion yet"));
        let single = analysis(GuidedKind::SingleCell, None);
        let mut input = day();
        input.step = GuidedStepId::Compare;
        assert!(
            format!("{:#}", checked(&single, &card(), &input).unwrap_err())
                .contains("can't take a suggestion yet")
        );
    }

    /// The cores of the pipeline each Guide counts with, for its review
    /// (Q1325; the peaks Guides' Find the peaks, Juanjose, 2026-12-22).
    #[test]
    fn cores_are_taken_only_for_the_guides_own_server_step() {
        let selection = json!({"selection": {"organism": "human", "samples": [], "sample_sheet": null},
                   "reference": null, "tools": []});
        let cores = |step, cores| Suggested {
            step,
            title: "Use more cores".into(),
            reason: "The server is free.".into(),
            changes: GuideChanges {
                cores: Some(cores),
                ..GuideChanges::default()
            },
        };
        for (kind, own, other, name) in [
            (
                GuidedKind::BulkRnaseq,
                GuidedStepId::CountReads,
                GuidedStepId::FindPeaks,
                "Count the reads",
            ),
            (
                GuidedKind::SingleCell,
                GuidedStepId::CountReads,
                GuidedStepId::FindPeaks,
                "Count the reads",
            ),
            (
                GuidedKind::BulkAtacseq,
                GuidedStepId::FindPeaks,
                GuidedStepId::CountReads,
                "Find the peaks",
            ),
            (
                GuidedKind::ChipCut,
                GuidedStepId::FindPeaks,
                GuidedStepId::CountReads,
                "Find the peaks",
            ),
        ] {
            let mut analysis = analysis(kind, None);
            analysis.reads = Some(serde_json::from_value(selection.clone()).unwrap());
            analysis.add_missing_steps();
            let rows = checked(&analysis, &card(), &cores(own, 24)).unwrap();
            assert_eq!(rows[0].label, "Cores to use");
            assert_eq!(rows[0].to, "24");
            let step = analysis.steps.iter().find(|step| step.id == own).unwrap();
            let state = step_json(&analysis, &card(), &GuideSuggestions::default(), step);
            assert!(state["can_suggest"]["cores"].is_string());
            for refused in [
                cores(own, 0),
                cores(own, 2000),
                cores(GuidedStepId::Samples, 8),
            ] {
                let said = format!("{:#}", checked(&analysis, &card(), &refused).unwrap_err());
                assert!(said.starts_with(name), "{said}");
            }
            assert!(checked(&analysis, &card(), &cores(other, 8)).is_err());
            // Once the pipeline has run, there is no Start left to choose for.
            for step in &mut analysis.steps {
                step.status = GuidedStatus::Done;
            }
            let step = analysis.steps.iter().find(|step| step.id == own).unwrap();
            let state = step_json(&analysis, &card(), &GuideSuggestions::default(), step);
            assert_eq!(state["can_suggest"], Value::Null, "{name}");
            let late = checked(&analysis, &card(), &cores(own, 24)).unwrap_err();
            assert_eq!(
                format!("{late:#}"),
                format!("{name} has run already: its cores are chosen before Start.")
            );
        }
        // The Guides that run on this Mac take none.
        let mut plates = analysis(GuidedKind::Rtqpcr, None);
        plates.reads = Some(serde_json::from_value(selection).unwrap());
        plates.add_missing_steps();
        for step in [GuidedStepId::CountReads, GuidedStepId::Samples] {
            assert!(checked(&plates, &card(), &cores(step, 8)).is_err());
        }
    }

    fn project(ran: Option<QuickDeBatch>) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".sandhill")).unwrap();
        fs::write(
            dir.path().join(sandhill_proto::GUIDED_RECORD),
            serde_json::to_vec(&analysis(GuidedKind::BulkRnaseq, ran)).unwrap(),
        )
        .unwrap();
        fs::write(
            dir.path().join(".sandhill/quick.json"),
            serde_json::to_vec(&card()).unwrap(),
        )
        .unwrap();
        dir
    }

    #[test]
    fn the_state_says_the_step_and_never_a_tables_rows() {
        let dir = project(Some(QuickDeBatch::None));
        let record_before = fs::read(dir.path().join(sandhill_proto::GUIDED_RECORD)).unwrap();
        let state = state(dir.path(), Some(GuidedStepId::Changed), None).unwrap();
        assert_eq!(state["analysis"]["kind"], "Bulk RNA-seq");
        assert_eq!(state["open_step"], "changed");
        assert_eq!(state["step"]["name"], "Find changed genes");
        assert_eq!(state["step"]["status"], "done");
        assert_eq!(state["step"]["last_run_took"], "48s");
        assert_eq!(
            state["step"]["result"],
            "R1881 vs Vehicle: 742 higher and 542 lower."
        );
        assert_eq!(state["step"]["checks"][0]["outcome"], "pass");
        let choices = state["step"]["choices"].to_string();
        assert!(
            choices.contains(r#"{"choice":"Batch handling","value":"None"}"#),
            "{choices}"
        );
        assert_eq!(
            state["step"]["can_suggest"]["batch_factors"],
            json!(["day"])
        );
        // A step named by the agent, and one the analysis doesn't have.
        let quality = super::state(dir.path(), None, Some(GuidedStepId::Quality)).unwrap();
        assert_eq!(quality["step"]["name"], "Quality check");
        assert_eq!(quality["step"]["can_suggest"], Value::Null);
        assert!(super::state(dir.path(), None, Some(GuidedStepId::Bands)).is_err());
        // Reading changes nothing.
        assert_eq!(
            fs::read(dir.path().join(sandhill_proto::GUIDED_RECORD)).unwrap(),
            record_before
        );
        assert!(!dir.path().join(GUIDE_SUGGESTIONS).exists());
    }

    #[test]
    fn a_suggestion_waits_changes_nothing_and_is_decided_once() {
        let dir = project(Some(QuickDeBatch::None));
        let record_before = fs::read(dir.path().join(sandhill_proto::GUIDED_RECORD)).unwrap();
        let card_before = fs::read(dir.path().join(".sandhill/quick.json")).unwrap();
        let first = suggest(
            dir.path(),
            day(),
            Some("Codex".into()),
            Some("c1".into()),
            10,
        )
        .unwrap();
        assert_eq!(first.id, "s1");
        assert_eq!(first.state, GuideSuggestionState::Waiting);
        assert_eq!(first.agent, "Codex");
        // The same choice again from the same conversation takes its place;
        // another conversation's stands beside it.
        let second = suggest(
            dir.path(),
            day(),
            Some("Codex".into()),
            Some("c1".into()),
            20,
        )
        .unwrap();
        let other = suggest(
            dir.path(),
            day(),
            Some("Claude Code".into()),
            Some("c2".into()),
            30,
        )
        .unwrap();
        let states: Vec<_> = suggestions(dir.path())
            .unwrap()
            .into_iter()
            .map(|s| (s.id, s.state))
            .collect();
        assert_eq!(
            states,
            [
                (other.id.clone(), GuideSuggestionState::Waiting),
                (second.id.clone(), GuideSuggestionState::Waiting),
                (first.id.clone(), GuideSuggestionState::Replaced),
            ]
        );
        let shown = state(dir.path(), None, Some(GuidedStepId::Changed)).unwrap();
        assert_eq!(shown["steps"][2]["suggestions_waiting"], 2);
        // Apply is recorded once; a decided suggestion can't be decided again.
        set_state(dir.path(), &second.id, GuideSuggestionState::Applied).unwrap();
        assert!(set_state(dir.path(), &second.id, GuideSuggestionState::Dismissed).is_err());
        assert!(set_state(dir.path(), &first.id, GuideSuggestionState::Applied).is_err());
        assert!(set_state(dir.path(), &other.id, GuideSuggestionState::Waiting).is_err());
        assert!(set_state(dir.path(), "s99", GuideSuggestionState::Dismissed).is_err());
        // Nothing of the analysis changed.
        assert_eq!(
            fs::read(dir.path().join(sandhill_proto::GUIDED_RECORD)).unwrap(),
            record_before
        );
        assert_eq!(
            fs::read(dir.path().join(".sandhill/quick.json")).unwrap(),
            card_before
        );
    }

    #[test]
    fn long_numbers_are_cut_to_their_short_entries() {
        let rows: Vec<Value> = (0..2000)
            .map(|i| json!({"gene": format!("G{i}"), "p": 0.01}))
            .collect();
        let cut = bounded(&json!({"tested": 17842, "rows": rows, "method": "DESeq2"}));
        assert_eq!(cut["tested"], 17842);
        assert_eq!(cut["method"], "DESeq2");
        assert!(cut.get("rows").is_none());
        assert!(cut.to_string().len() < 400);
    }

    fn any_batch() -> impl Strategy<Value = QuickDeBatch> {
        let name = prop_oneof![
            Just("day".to_string()),
            Just("group".to_string()),
            Just("lane".to_string()),
            "[a-z]{0,6}",
        ];
        prop_oneof![
            Just(QuickDeBatch::None),
            Just(QuickDeBatch::Sva),
            Just(QuickDeBatch::Ruv),
            name.clone()
                .prop_map(|factor| QuickDeBatch::Model { factor }),
            name.clone()
                .prop_map(|factor| QuickDeBatch::Pairs { factor }),
            name.clone()
                .prop_map(|factor| QuickDeBatch::CombatSeq { factor }),
            name.prop_map(|factor| QuickDeBatch::CombatRef { factor }),
        ]
    }

    proptest! {
        /// Whatever is suggested is either refused, or a change the step's
        /// own form can make: a batch factor it offers, and at least one
        /// choice that differs from the last run.
        #[test]
        fn a_suggestion_is_refused_or_one_the_form_can_make(
            kind in prop::sample::select(vec![
                GuidedKind::BulkRnaseq, GuidedKind::BulkAtacseq, GuidedKind::ChipCut,
            ]),
            method in prop::option::of(prop_oneof![
                Just(QuickDeMethod::Deseq2), Just(QuickDeMethod::Edger), Just(QuickDeMethod::Limma)
            ]),
            batch in prop::option::of(any_batch()),
            ran in prop::option::of(any_batch()),
        ) {
            let analysis = analysis(kind, ran.clone());
            let input = Suggested {
                step: GuidedStepId::Changed,
                title: "t".into(),
                reason: "r".into(),
                changes: GuideChanges { method, batch: batch.clone(), cores: None },
            };
            if let Ok(rows) = checked(&analysis, &card(), &input) {
                prop_assert!(!rows.is_empty());
                if let Some(factor) = batch.as_ref().and_then(QuickDeBatch::factor) {
                    prop_assert_eq!(factor, "day");
                }
                for row in &rows {
                    prop_assert_ne!(row.from.as_deref(), Some(row.to.as_str()));
                }
            }
        }

        /// The state never holds more than the record's own short words:
        /// whatever a step's numbers hold, they go whole only when short.
        #[test]
        fn the_states_numbers_stay_short(
            keys in prop::collection::vec("[a-z]{1,8}", 0..40),
            long in prop::collection::vec("[A-Z0-9]{1,12}", 0..3000),
        ) {
            let mut facts = serde_json::Map::new();
            for (index, key) in keys.iter().enumerate() {
                facts.insert(key.clone(), json!(index));
            }
            facts.insert("genes".into(), json!(long));
            let cut = bounded(&Value::Object(facts));
            // 40 short entries and the note at most.
            prop_assert!(cut.to_string().len() <= WHOLE_LIMIT);
        }
    }
}
