//! The AI and the Guide, in the Guide (`docs/design/ai-guide-plan.md`,
//! Juanjose, 2026-12-13, Q1318–Q1330), phase A:
//!
//! - the Guide chip of the message box: which step a message is about;
//! - Ask AI on the open step's title line, under each figure and at the
//!   end of each warning: it fills the box and sends nothing (Q1320), and
//!   shows only while an agent is signed in and the right column is
//!   (Q1321);
//! - the card of a change an agent suggested, at the top of its step:
//!   Apply changes the step's choices as Change… does and runs nothing
//!   (Q1322), Dismiss takes the card away.

use nsh_core::prelude::*;
use sandhill_daemon::quick::step_result;
use sandhill_proto::{
    Call, GUIDE_REF, GuideChangeRow, GuideChanges, GuideSuggestion, GuideSuggestionState,
    GuidedAnalysis, GuidedOutcome, GuidedStatus, GuidedStep, GuidedStepId, QuickDeSettings,
    guide_words,
};
use serde_json::{Value, json};

use super::view::{Shown, bold, t};
use super::{atac_steps, finished, open_step, step};
use crate::icons::{agent as agent_mark, icon};
use crate::layout::{Panel, RightTab};
use crate::look;
use crate::quick::differential::{BatchChoice, DeForm};
use crate::quick::view::{gp, line};
use crate::welcome::widgets::{self, Kind, Size};
use crate::workbench::Workbench;

/// What Ask AI was pressed on.
#[derive(Clone, Debug, PartialEq)]
pub enum About {
    Step,
    Figure {
        file: String,
        label: String,
    },
    Check {
        text: String,
        outcome: GuidedOutcome,
    },
}

/// A step's state as the agent is told it (the daemon's `guide_state`
/// uses the same words).
pub fn status_words(status: GuidedStatus) -> &'static str {
    match status {
        GuidedStatus::NotRun => "not run",
        GuidedStatus::Done => "done",
        GuidedStatus::Warning => "done, with a warning",
        GuidedStatus::OutOfDate => "out of date",
    }
}

/// The Guide chip for `step` of `analysis` (`{kind: "guide", …}`): its
/// name is what the box shows, the rest is the one line the agent gets.
pub fn guide_ref(analysis: &GuidedAnalysis, step: &GuidedStep, about: &About) -> Value {
    let label = step.id.label_in(analysis.kind);
    let mut chip = json!({
        "kind": GUIDE_REF,
        "step": step.id,
        "step_name": label,
        "state": status_words(step.status),
        "analysis": format!("{} analysis {}", analysis.kind.label(), analysis.name),
    });
    chip["name"] = match about {
        About::Step => json!(format!("Guide · {label}")),
        About::Figure {
            file,
            label: figure,
        } => {
            chip["figure"] = json!(figure);
            chip["path"] = json!(file);
            json!(format!("{label} · {figure}"))
        }
        About::Check { text, outcome } => {
            chip["check"] = json!(text);
            json!(format!(
                "{label} · {}",
                if *outcome == GuidedOutcome::Pass {
                    "check"
                } else {
                    "warning"
                }
            ))
        }
    };
    chip
}

/// The question Ask AI leaves in the box, by what was pressed.
pub fn question(step: &GuidedStep, about: &About, stopped: bool) -> &'static str {
    match about {
        About::Figure { .. } => "What does this figure show for my samples?",
        About::Check { outcome, .. } if *outcome == GuidedOutcome::Pass => {
            "What does this check tell me about my samples?"
        }
        About::Check { .. } => "Is this a problem for my analysis, and what can I do about it?",
        About::Step if stopped => "Why did this stop, and how do I fix it?",
        About::Step if finished(step.status) => "Explain this step's result in plain words.",
        About::Step => "What does this step do, and are its choices right for my samples?",
    }
}

/// The choices Find changed genes' form holds now, in the Guide's words,
/// by the card's row label.
pub(super) fn form_says(form: &DeForm, label: &str) -> Option<String> {
    match label {
        guide_words::METHOD => Some(form.method.label().to_string()),
        guide_words::BATCH => Some(form.batch.labels().0.to_string()),
        guide_words::BATCH_FACTOR => Some(
            form.batch_factor
                .clone()
                .filter(|_| form.batch.named())
                .unwrap_or_else(|| guide_words::NOT_SET.to_string()),
        ),
        _ => None,
    }
}

/// The choices that `changes` names, from what `form` has.
pub(super) fn named(form: &DeForm, changes: &GuideChanges) -> Vec<GuideChangeRow> {
    let mut rows = changes.rows(None);
    for row in &mut rows {
        row.from = form_says(form, &row.label);
    }
    rows
}

/// The step's choices changed since `suggestion` was made: one of the
/// choices it would change no longer is what the suggestion saw.
pub fn stale(form: &DeForm, suggestion: &GuideSuggestion) -> bool {
    suggestion.rows.iter().any(|row| {
        row.from
            .as_ref()
            .is_some_and(|from| form_says(form, &row.label).is_some_and(|now| now != *from))
    })
}

/// Apply: the form takes the suggested choices, as picking them under
/// Change… does. Nothing else of the form changes.
pub fn apply(form: &mut DeForm, changes: &GuideChanges) {
    if let Some(method) = changes.method {
        form.method = method;
    }
    if let Some(batch) = &changes.batch {
        form.batch = BatchChoice::of(batch);
        if let Some(factor) = batch.factor() {
            form.batch_factor = Some(factor.to_string());
        }
        form.effect = None;
    }
}

/// The form shows what the step last ran with: a project opened again
/// started on Sandhill's own choices, whatever the step had run with.
pub fn restore(form: &mut DeForm, ran: &QuickDeSettings, analysis: &GuidedAnalysis) {
    form.method = ran.method;
    if ran.method == sandhill_proto::QuickDeMethod::Deseq2 {
        form.shrink = ran.shrink;
    }
    form.batch = BatchChoice::of(&ran.batch);
    form.batch_factor = ran.batch.factor().map(str::to_string);
    form.custom_low_expression = ran.low_expression.is_some();
    // Only one chosen under Change…: the analysis's own default follows
    // what Your reads says of the spike-in, which can change after a run.
    let own = atac_steps::normalise(None, analysis);
    form.normalise = ran.normalise.filter(|ran| *ran != own);
}

/// What suggestions chose for Find changed genes since it last ran, in
/// their order: applied, and not used by a run yet.
pub fn applied(analysis: &GuidedAnalysis) -> Vec<GuideChanges> {
    // Stop gives the older results back, and the choices they came with.
    let step = step(analysis, GuidedStepId::Changed).filter(|step| !finished(step.status));
    let Some(step) = step else {
        return Vec::new();
    };
    let ran = step
        .history
        .iter()
        .rposition(|line| line.elapsed_ms.is_some());
    let since = &step.history[ran.map_or(0, |ran| ran + 1)..];
    let chosen = since.iter().filter_map(|line| line.applied.clone());
    let chosen = chosen.filter_map(|chosen| serde_json::from_value(chosen).ok());
    chosen.collect()
}

/// The settings Find changed genes last ran with.
pub fn ran_with(analysis: &GuidedAnalysis) -> Option<&QuickDeSettings> {
    step(analysis, GuidedStepId::Changed)?
        .requests
        .iter()
        .find_map(|request| match request {
            sandhill_proto::QuickRequest::Differential { settings, .. } => Some(&**settings),
            _ => None,
        })
}

/// The agent's name on a card, in full, and its kind for its mark.
fn agent_of(name: &str) -> (&'static str, String) {
    if name.starts_with("Claude") {
        ("claude", "Claude Code".into())
    } else if name == "Codex" {
        ("codex", "Codex".into())
    } else {
        ("", name.to_string())
    }
}

impl Workbench {
    /// The Guide shows its Ask AI entries and the message box its Guide
    /// chip: a guided analysis, with an agent signed in on its device and
    /// the right column showing (Q1321: none with no agent, and none after
    /// Continue Without AI until the column shows again). Tracked.
    pub fn guide_ai_shown(&self) -> bool {
        self.quick.with(|quick| {
            quick
                .as_ref()
                .is_some_and(|q| q.ai_ready && q.analysis.is_some())
        }) && self.layout.visible(Panel::Right)
    }

    /// The Guide chip for the step open in the Guide, in a guided analysis
    /// with an agent ready. Tracked.
    pub fn guide_chip(&self) -> Option<Value> {
        self.quick.with(|quick| {
            let q = quick.as_ref().filter(|q| q.ai_ready)?;
            let analysis = q.analysis.as_ref()?;
            let open = step(analysis, open_step(analysis, q.step_open)?)?;
            Some(guide_ref(analysis, open, &About::Step))
        })
    }

    /// Ask AI, pressed on a step, one of its figures or one of its checks:
    /// the AI tab comes forward with the chip and a ready question in the
    /// box. Nothing is sent.
    pub fn guide_ask(&self, id: GuidedStepId, about: About) {
        let filled = self
            .with_quick_untracked(|q| {
                let analysis = q.analysis.as_ref()?;
                let asked = step(analysis, id)?;
                let stopped = q.error.is_some()
                    || q.stopped.is_some_and(|stopped| stopped.shows_on(id))
                    || q.halted.is_some_and(|halted| halted.shows_on(id));
                Some((
                    guide_ref(analysis, asked, &about),
                    question(asked, &about, stopped),
                ))
            })
            .flatten();
        let Some((chip, question)) = filled else {
            return;
        };
        self.layout.open(RightTab::Ai);
        self.agents.ask_guide(chip, question);
    }

    /// Reads the analysis's suggestions from the daemon: when the Guide
    /// opens, and when the daemon says one was kept or decided.
    pub fn guide_suggestions_load(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let read = daemon.call::<Vec<GuideSuggestion>>(Call::GuideSuggestions {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            if let Ok(list) = read.await
                && wb.project_path().as_deref() == Some(&project)
                && wb.guide.suggestions.get_untracked() != list
            {
                wb.guide.suggestions.set(list);
            }
        });
    }

    fn guide_suggestion_decided(&self, id: &str, state: GuideSuggestionState) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        // The card goes at once; the daemon keeps what was chosen.
        self.guide.suggestions.update(|list| {
            if let Some(found) = list.iter_mut().find(|s| s.id == id) {
                found.state = state;
            }
        });
        let set = daemon.call::<Value>(Call::GuideSuggestionSet {
            project,
            id: id.to_string(),
            state,
        });
        let wb = self.clone();
        self.task(async move {
            if let Err(err) = set.await {
                wb.update_quick(|q| {
                    q.error = Some(format!("The suggestion couldn't be recorded: {err:#}"))
                });
            }
            wb.guide_suggestions_load();
        });
    }

    /// Dismiss: the card goes, and nothing changes.
    pub fn guide_suggestion_dismiss(&self, id: &str) {
        self.guide_suggestion_decided(id, GuideSuggestionState::Dismissed);
    }

    /// Apply: the step's choices change as under Change…, which opens to
    /// show them; a step that had run, and the steps after it, are out of
    /// date. Nothing runs: Run Again stays the user's (Q1322).
    pub fn guide_suggestion_apply(&self, id: &str) {
        let Some(suggestion) = self
            .guide
            .suggestions
            .with_untracked(|list| list.iter().find(|s| s.id == id).cloned())
            .filter(|s| s.state == GuideSuggestionState::Waiting)
        else {
            return;
        };
        if matches!(
            suggestion.step,
            GuidedStepId::CountReads | GuidedStepId::FindPeaks
        ) && let Some(cores) = suggestion.changes.cores
        {
            // Find the peaks has the full pipeline only.
            let use_pipeline = suggestion.step == GuidedStepId::FindPeaks
                || self.guide.reads.with_untracked(|reads| {
                    reads.way == Some(super::reads::pipeline::Way::Pipeline)
                });
            if self
                .guide
                .reads
                .with_untracked(|reads| reads.started() || reads.pipeline.started())
            {
                return;
            }
            if use_pipeline {
                self.guide.reads_cores.set(cores.to_string());
                self.pipeline_apply_choices();
            } else {
                self.reads_use_cores(cores);
            }
            self.guide_suggestion_decided(id, GuideSuggestionState::Applied);
            return;
        }
        if suggestion.step != GuidedStepId::Changed
            || self.with_quick_untracked(|q| q.busy.is_some() || stale(&q.de, &suggestion))
                != Some(false)
        {
            return;
        }
        self.update_quick(|q| {
            apply(&mut q.de, &suggestion.changes);
            q.show_differential = true;
            q.step_open = Some(GuidedStepId::Changed);
        });
        self.guided_update(|analysis| {
            // Like a choice changed on a single-cell step's page: Stop
            // gives the older results back (Juanjose, 2026-12-24, Q1812).
            step_result::outdate_choices(analysis, GuidedStepId::Changed);
            if analysis.kind.agent_works()
                && let Some(step) = super::step_mut(analysis, GuidedStepId::Changed)
            {
                step.history.push(sandhill_proto::GuideHistory {
                    at_ms: crate::workbench::now_ms(),
                    elapsed_ms: None,
                    author: Some(sandhill_proto::GuideAuthor {
                        agent: agent_of(&suggestion.agent).1.to_string(),
                        conversation: suggestion.conversation.clone().unwrap_or_default(),
                        model: None,
                    }),
                    changes: suggestion.rows.clone(),
                    made_from: None,
                    stopped_ms: None,
                    unsaved: None,
                    applied: serde_json::to_value(&suggestion.changes).ok(),
                });
            }
        });
        self.guide_suggestion_decided(id, GuideSuggestionState::Applied);
    }
}

/// The open step's Ask AI, at the end of its title line.
pub fn ask_button(wb: &Workbench, id: GuidedStepId) -> View {
    let wb = wb.clone();
    widgets::button("Ask AI", Some("sparkle.ai"), Kind::Plain, Size::Row)
        .test_id("guide-ask-step")
        .on_press(move || wb.guide_ask(id, About::Step))
}

/// Ask AI as the cell toolbar's icon, beside a figure's Options… or at
/// the end of a warning.
pub fn ask_icon(wb: &Workbench, id: GuidedStepId, about: About, test_id: &str) -> View {
    let tip = match &about {
        About::Figure { .. } => "Ask AI About This Figure",
        About::Check { outcome, .. } if *outcome == GuidedOutcome::Pass => {
            "Ask AI About This Check"
        }
        About::Check { .. } => "Ask AI About This Warning",
        About::Step => "Ask AI",
    };
    let wb = wb.clone();
    look::icon_button("sparkle.ai", false, || false)
        .label(tip.to_string())
        .tooltip(look::tip(tip))
        .test_id(test_id)
        .on_press(move || wb.guide_ask(id, about.clone()))
}

/// The suggestions waiting on `id`, newest first.
pub fn waiting(list: &[GuideSuggestion], id: GuidedStepId) -> Vec<&GuideSuggestion> {
    list.iter()
        .filter(|s| s.step == id && s.state == GuideSuggestionState::Waiting)
        .collect()
}

/// "1 suggestion" under a step's line in the step list.
pub fn rail_line(count: usize) -> Option<View> {
    (count > 0).then(|| {
        let p = gp();
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_4))
            .test_id("guide-suggestions-waiting")
            .child(icon("sparkle.ai", look::icon_small, p.muted))
            .child(t(if count == 1 {
                "1 suggestion".to_string()
            } else {
                format!("{count} suggestions")
            }))
    })
}

/// The cards of the suggestions waiting on `step`, at the top of it.
pub fn cards(s: &Shown, shown: &GuidedStep) -> Option<View> {
    let list = s.wb.guide.suggestions.get();
    let waiting = waiting(&list, shown.id);
    if waiting.is_empty() {
        return None;
    }
    let mut column = view().gap(px(look::GAP_8)).w_full();
    for suggestion in waiting {
        column = column.child(card(s, shown, suggestion));
    }
    Some(column)
}

fn card(s: &Shown, shown: &GuidedStep, suggestion: &GuideSuggestion) -> View {
    let p = gp();
    let (kind, agent) = agent_of(&suggestion.agent);
    let stale = stale(&s.q.de, suggestion);
    let mut head = view().flex_row().items_center().gap(px(look::GAP_6));
    if !kind.is_empty() {
        head = head.child(agent_mark(kind, look::icon, p.text));
    }
    head = head.child(
        text(format!("{agent} suggests"))
            .text_size(move || px(look::label()))
            .font_weight(FontWeight::SEMIBOLD),
    );
    // The changes: the choice, then what the step ran with and what it
    // would become, in the Guide's own words.
    let mut labels = view().gap(px(look::GAP_2)).flex_shrink_0();
    let mut values = view().gap(px(look::GAP_2)).min_w(px(0.0)).flex_1();
    for row in &suggestion.rows {
        labels = labels.child(line(row.label.clone(), p.muted));
        let to = t(row.to.clone());
        values = values.child(match &row.from {
            Some(from) => view()
                .flex_row()
                .items_center()
                .gap(px(look::GAP_6))
                .child(line(from.clone(), p.muted))
                .child(line("→", p.muted))
                .child(to),
            None => view().flex_row().child(to),
        });
    }
    let changes = view()
        .flex_row()
        .gap(px(look::GAP_12))
        .p(px(look::GAP_8))
        .rounded(px(look::CONTROL_RADIUS))
        .bg(p.ink(look::ROW_HOVER))
        .child(labels)
        .child(values);
    // Cores are for the server's review: past its Start, Apply has nothing
    // left to change.
    let started = suggestion.changes.cores.is_some()
        && (finished(shown.status)
            || s.wb
                .guide
                .reads
                .with(|reads| reads.started() || reads.pipeline.started()));
    let cost = if started {
        "This step has already started, so its cores can't change now.".to_string()
    } else if stale {
        "This step's choices changed since this was suggested.".to_string()
    } else if finished(shown.status) {
        let later = later_steps(&s.analysis, shown.id);
        let after = if later.is_empty() {
            "it will then be out of date".to_string()
        } else {
            format!("it, {} will then be out of date", listed_and(&later))
        };
        format!(
            "This step has run. Apply changes its choices; {after}. Nothing runs until you press Run Again."
        )
    } else {
        "Apply changes this step's choices. Nothing runs until you run the step.".to_string()
    };
    let dismiss = {
        let wb = s.wb.clone();
        let id = suggestion.id.clone();
        widgets::button("Dismiss", None, Kind::Plain, Size::Card)
            .test_id(&format!("guide-suggestion-dismiss-{}", suggestion.id))
            .on_press(move || wb.guide_suggestion_dismiss(&id))
    };
    let mut actions = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_8))
        .child(dismiss);
    if !stale && !started {
        let wb = s.wb.clone();
        let id = suggestion.id.clone();
        actions = actions.child(widgets::enabled(
            widgets::button("Apply", None, Kind::Plain, Size::Card)
                .test_id(&format!("guide-suggestion-apply-{}", suggestion.id))
                .on_press(move || wb.guide_suggestion_apply(&id)),
            // Cores need no R, which has no counts to read before Start.
            suggestion.changes.cores.is_some() || !s.busy(),
        ));
    }
    look::float_surface()
        .w_full()
        .max_w(px(super::view::GUIDE_CARD_WIDTH))
        .p(px(look::GAP_12))
        .gap(px(look::GAP_8))
        .test_id(&format!("guide-suggestion-{}", suggestion.id))
        .child(head)
        .child(bold(suggestion.title.clone()))
        .child(line(suggestion.reason.clone(), p.muted))
        .child(changes)
        .child(line(cost, p.muted))
        .child(actions)
}

/// The finished steps after `id`, by name: those Apply puts out of date.
fn later_steps(analysis: &GuidedAnalysis, id: GuidedStepId) -> Vec<&'static str> {
    let Some(at) = analysis.steps.iter().position(|s| s.id == id) else {
        return Vec::new();
    };
    analysis.steps[at + 1..]
        .iter()
        .filter(|later| finished(later.status))
        .map(|later| match later.id {
            GuidedStepId::Report => "the Report",
            other => other.label_in(analysis.kind),
        })
        .collect()
}

/// "Pathways and the Report".
fn listed_and(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use sandhill_proto::{
        GuideChangeRow, GuidedCheck, GuidedKind, GuidedLanguage, QuickDeBatch, QuickDeMethod,
        QuickNormalise,
    };

    fn analysis() -> GuidedAnalysis {
        let steps: Vec<GuidedStep> = GuidedKind::BulkRnaseq
            .steps_in(GuidedLanguage::R)
            .iter()
            .map(|id| GuidedStep::new(*id))
            .collect();
        serde_json::from_value(json!({
            "version": 1, "kind": "bulk-rnaseq", "name": "LNCaP R1881", "inputs": [], "steps": steps,
        }))
        .unwrap()
    }

    fn suggestion(changes: GuideChanges, ran: Option<&QuickDeBatch>) -> GuideSuggestion {
        // The rows as the daemon makes them against the last run.
        let mut rows = Vec::new();
        if let Some(method) = changes.method {
            rows.push(GuideChangeRow {
                label: guide_words::METHOD.into(),
                from: ran.map(|_| "DESeq2".into()),
                to: method.label().into(),
            });
        }
        if let Some(batch) = &changes.batch {
            rows.push(GuideChangeRow {
                label: guide_words::BATCH.into(),
                from: ran.map(|b| b.label().into()),
                to: batch.label().into(),
            });
        }
        GuideSuggestion {
            id: "s1".into(),
            step: GuidedStepId::Changed,
            title: "t".into(),
            reason: "r".into(),
            changes,
            rows,
            agent: "Codex".into(),
            conversation: None,
            at_ms: 0,
            state: GuideSuggestionState::Waiting,
        }
    }

    #[test]
    fn the_chip_names_the_step_and_what_was_pressed() {
        let mut analysis = analysis();
        let quality = analysis
            .steps
            .iter_mut()
            .find(|s| s.id == GuidedStepId::Quality)
            .unwrap();
        quality.status = GuidedStatus::Warning;
        quality.checks = vec![GuidedCheck {
            outcome: GuidedOutcome::Warning,
            text: "R1881_2 sits apart.".into(),
        }];
        let quality = quality.clone();
        let chip = guide_ref(&analysis, &quality, &About::Step);
        assert_eq!(chip["kind"], "guide");
        assert_eq!(chip["name"], "Guide · Quality check");
        assert_eq!(chip["step"], "quality");
        assert_eq!(chip["state"], "done, with a warning");
        assert_eq!(chip["analysis"], "Bulk RNA-seq analysis LNCaP R1881");
        // Nothing of the step itself goes with the chip.
        assert!(chip.get("checks").is_none() && chip.get("figures").is_none());
        let figure = guide_ref(
            &analysis,
            &quality,
            &About::Figure {
                file: "results/figures/quality-check-pca.png".into(),
                label: "PCA".into(),
            },
        );
        assert_eq!(figure["name"], "Quality check · PCA");
        assert_eq!(figure["path"], "results/figures/quality-check-pca.png");
        let check = guide_ref(
            &analysis,
            &quality,
            &About::Check {
                text: "R1881_2 sits apart.".into(),
                outcome: GuidedOutcome::Warning,
            },
        );
        assert_eq!(check["name"], "Quality check · warning");
        assert_eq!(check["check"], "R1881_2 sits apart.");
    }

    #[test]
    fn the_question_follows_what_was_pressed() {
        let mut step = GuidedStep::new(GuidedStepId::Changed);
        assert_eq!(
            question(&step, &About::Step, false),
            "What does this step do, and are its choices right for my samples?"
        );
        assert_eq!(
            question(&step, &About::Step, true),
            "Why did this stop, and how do I fix it?"
        );
        step.status = GuidedStatus::Done;
        assert_eq!(
            question(&step, &About::Step, false),
            "Explain this step's result in plain words."
        );
        let figure = About::Figure {
            file: "f.png".into(),
            label: "Volcano".into(),
        };
        assert_eq!(
            question(&step, &figure, false),
            "What does this figure show for my samples?"
        );
        let warning = About::Check {
            text: "w".into(),
            outcome: GuidedOutcome::Warning,
        };
        assert_eq!(
            question(&step, &warning, false),
            "Is this a problem for my analysis, and what can I do about it?"
        );
    }

    #[test]
    fn apply_changes_only_the_suggested_choices() {
        let mut form = DeForm {
            shrink: true,
            first: Some("group".into()),
            ..DeForm::default()
        };
        let day = QuickDeBatch::Model {
            factor: "day".into(),
        };
        apply(
            &mut form,
            &GuideChanges {
                batch: Some(day.clone()),
                ..GuideChanges::default()
            },
        );
        assert!(form.batch == BatchChoice::Model);
        assert_eq!(form.batch_factor.as_deref(), Some("day"));
        assert!(form.method == QuickDeMethod::Deseq2);
        assert!(form.shrink && form.first.as_deref() == Some("group"));
        // A choice changed by hand after a suggestion was made: it is stale.
        let edger = suggestion(
            GuideChanges {
                method: Some(QuickDeMethod::Edger),
                ..GuideChanges::default()
            },
            Some(&QuickDeBatch::None),
        );
        assert!(!stale(&form, &edger));
        form.method = QuickDeMethod::Limma;
        assert!(stale(&form, &edger));
    }

    #[test]
    fn shrink_is_on_for_new_deseq2_forms_and_keeps_the_recorded_choice() {
        let old: QuickDeSettings = serde_json::from_value(serde_json::json!({
            "method": "deseq2", "design": { "formula": "~ group", "factors": [] },
            "gene": "gene", "samples": [], "outputs": [],
            "normalized": "norm", "directory": "results"
        }))
        .unwrap();
        assert!(!old.shrink);
        let mut form = DeForm::default();
        assert_eq!(form.method, QuickDeMethod::Deseq2);
        assert!(form.shrink);
        let rna = analysis();
        restore(&mut form, &old, &rna);
        assert!(!form.shrink);
        let mut newer = old.clone();
        newer.shrink = true;
        restore(&mut form, &newer, &rna);
        assert!(form.normalise.is_none());
        assert!(form.shrink);
        assert!(!old.shrink);
    }

    fn any_batch() -> impl Strategy<Value = QuickDeBatch> {
        prop_oneof![
            Just(QuickDeBatch::None),
            Just(QuickDeBatch::Sva),
            Just(QuickDeBatch::Ruv),
            "[a-z]{1,6}".prop_map(|factor| QuickDeBatch::Model { factor }),
            "[a-z]{1,6}".prop_map(|factor| QuickDeBatch::Pairs { factor }),
            "[a-z]{1,6}".prop_map(|factor| QuickDeBatch::CombatSeq { factor }),
            "[a-z]{1,6}".prop_map(|factor| QuickDeBatch::CombatRef { factor }),
        ]
    }

    fn any_method() -> impl Strategy<Value = QuickDeMethod> {
        prop_oneof![
            Just(QuickDeMethod::Deseq2),
            Just(QuickDeMethod::Edger),
            Just(QuickDeMethod::Limma),
        ]
    }

    /// A CUT&RUN analysis, *E. coli* DNA named in Your reads or not.
    fn cut_and_run(spike: bool) -> GuidedAnalysis {
        serde_json::from_value(serde_json::json!({
            "version": 1, "kind": "chip-cut", "name": "one", "inputs": [], "steps": [],
            "reads": {
                "selection": {"organism": "human", "samples": [], "sample_sheet": null},
                "reference": null, "tools": [],
                "atac": {"assignments": [], "chip": {
                    "method": "cut-run", "target": "factor",
                    "spike_in": if spike { "e-coli" } else { "none" },
                }},
            },
        }))
        .unwrap()
    }

    proptest! {
        /// A project opened again compares its peaks as Find changed
        /// regions last ran, so running it again, by hand or for an agent,
        /// changes nothing. The spike-in is the one exception: taken away
        /// since (Find the Peaks Again by Sample Size), it can't be used.
        #[test]
        fn a_reopened_form_normalises_as_the_last_run(
            named in any::<bool>(),
            still in any::<bool>(),
            chosen in prop::option::of(prop::sample::select(vec![
                QuickNormalise::Library, QuickNormalise::Regions, QuickNormalise::Spike,
            ])),
        ) {
            let ran = atac_steps::normalise(chosen, &cut_and_run(named));
            let settings: QuickDeSettings = serde_json::from_value(serde_json::json!({
                "method": "deseq2", "design": { "formula": "~ group", "factors": [] },
                "gene": "region_id", "samples": [], "outputs": [],
                "normalized": "norm", "directory": "results", "normalise": ran,
            }))
            .unwrap();
            let now = cut_and_run(named && still);
            let mut form = DeForm::default();
            restore(&mut form, &settings, &now);
            let again = atac_steps::normalise(form.normalise, &now);
            if ran == QuickNormalise::Spike && !still {
                prop_assert_eq!(again, QuickNormalise::Library);
            } else {
                prop_assert_eq!(again, ran);
            }
        }

        /// After Apply the form asks for exactly the suggested choices,
        /// whatever it held: the request it would send carries that batch
        /// and method. And a form restored from a run is never stale
        /// against a suggestion made on that run.
        #[test]
        fn apply_gives_the_suggested_choices_and_a_restored_form_is_never_stale(
            method in prop::option::of(any_method()),
            batch in prop::option::of(any_batch()),
            held_method in any_method(),
            held in any_batch(),
        ) {
            let mut form = DeForm { method: held_method, ..DeForm::default() };
            form.batch = BatchChoice::of(&held);
            form.batch_factor = held.factor().map(str::to_string);
            let changes = GuideChanges { method, batch: batch.clone(), cores: None };
            // Made against a run with what the form holds.
            let made = suggestion(changes.clone(), Some(&held));
            let mut seen = made.clone();
            for row in &mut seen.rows {
                if row.label == guide_words::METHOD {
                    row.from = Some(held_method.label().into());
                }
            }
            prop_assert!(!stale(&form, &seen));
            apply(&mut form, &changes);
            prop_assert!(form.method == method.unwrap_or(held_method));
            let wanted = batch.unwrap_or(held);
            prop_assert!(form.batch == BatchChoice::of(&wanted));
            if let Some(factor) = wanted.factor() {
                prop_assert_eq!(form.batch_factor.as_deref(), Some(factor));
            }
        }
    }
}
