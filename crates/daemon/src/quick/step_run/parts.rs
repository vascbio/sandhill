//! Runs that do more than leave a step's one result (phase 4 of
//! `docs/design/done/guide-background-plan.md`): Find changed genes and regions
//! and Pathways put their tables into the project and then the figures
//! drawn from them; new cutoffs put the figures that follow them there and
//! then those that new colours change elsewhere; and figures drawn again,
//! or one from the Signal, change only themselves. The figures that a
//! step's tables lack, because its run ended before they were there, are
//! drawn from these tables later (`step_undrawn`). What goes in place at
//! one time belongs together, so no figure is ever beside tables that it
//! wasn't drawn from.

use anyhow::{Context, Result, ensure};
use sandhill_proto::{
    GuidedAnalysis, GuidedStatus, GuidedStep, GuidedStepId, GuidedUndrawn, QuickRequest,
    QuickResult, StepRunFirst, StepRunHow, StepRunKind, StepRunPhase, StepRunWork,
};
use serde::{Deserialize, Serialize};

use super::{End, RAN_SINCE, RunFile};
use crate::quick::figure_choices::same_request;
use crate::quick::guided::{self, Change};
use crate::quick::number::There;
use crate::quick::staged::Stage;
use crate::quick::{
    answer::in_words, card, folder, run, step_figures, step_kept, step_result, step_undrawn,
};

const DRAWING: &str = "Drawing the plots…";
const DRAWING_AGAIN: &str = "Drawing the figures again";
const DRAWING_MISSING: &str = "Drawing the missing figures";
const ENRICHING: &str = "Finding enriched pathways";
/// Why figures that were drawn again aren't kept: History's words, too.
const CHANGED_SINCE: &str =
    "the step it was drawn for changed before this ended, and its figures stay as they were";

/// The same for figures that were missing.
const TABLES_CHANGED: &str =
    "the tables they were drawn from, or what those were made from, changed before this ended";
const NOT_DRAWABLE: &str = "These figures can't be drawn from the saved tables any more: the \
     tables, or what they were made from, have changed since. Run the step again.";

/// The first of a run's two parts, once all of it is there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct First {
    at_ms: i64,
    /// What is drawn after it, each figure for its step.
    then: Vec<(GuidedStepId, QuickRequest)>,
    /// It is in the project. One that can't come there any more is dropped
    /// (`RunFile::end` says why): nobody hears of it as if it had.
    pub kept: bool,
}

/// How far a run is, as its page says it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Progress {
    pub words: String,
    pub phase: Option<StepRunPhase>,
    /// Its first part is in the project.
    pub first: bool,
}

impl RunFile {
    pub(super) fn work(&self) -> StepRunKind {
        self.start.work.kind()
    }

    /// Whether it goes on to figures once what it was asked for is there.
    pub(super) fn two_parts(&self) -> bool {
        match self.start.work {
            StepRunWork::Step => step_kept::two_parts(self.kind, self.place()),
            StepRunWork::Cutoffs { .. } => true,
            StepRunWork::Redraw { .. } | StepRunWork::Figure | StepRunWork::Missing => false,
        }
    }

    /// Whether a run of this kind can go on without a window.
    pub(super) fn carried(&self, analysis: &GuidedAnalysis) -> Result<()> {
        let start = &self.start;
        let recorded = |id: GuidedStepId, request: &QuickRequest| {
            let step = step_result::step(analysis, id);
            step.is_some_and(|step| step.requests.iter().any(|r| same_request(r, request)))
        };
        let can = match &start.work {
            StepRunWork::Step => {
                super::carries(analysis.kind, start.step)
                    && (start.card.is_some() || !self.two_parts())
            }
            StepRunWork::Cutoffs { then, .. } => {
                start.step == Some(GuidedStepId::Changed)
                    && step_kept::bulk(analysis.kind)
                    && then.iter().all(|(id, request)| recorded(*id, request))
            }
            StepRunWork::Redraw { steps } => {
                steps.len() == start.requests.len()
                    && (steps.iter().zip(&start.requests))
                        .all(|(id, request)| recorded(*id, request))
            }
            StepRunWork::Figure => {
                let plot = matches!(&start.requests[..], [QuickRequest::Plot { .. }]);
                analysis.kind.peaks() && plot
            }
            StepRunWork::Missing => {
                let asked: Vec<_> = start.requests.iter().collect();
                let drawable = start.step.is_some_and(|id| {
                    let lacks = step_result::step(analysis, id).map(step_undrawn::missing);
                    let card = folder::card(self.root());
                    lacks == Some(asked)
                        && card.is_ok_and(|card| {
                            step_undrawn::drawable(self.root(), analysis, &card, id)
                        })
                });
                ensure!(drawable, NOT_DRAWABLE);
                start.author.is_none()
            }
        };
        ensure!(
            can && !start.requests.is_empty(),
            "{} can't run in the background yet.",
            self.name()
        );
        Ok(())
    }

    /// Whether the request it is at draws one of those that change by
    /// themselves, for which there is no answer without a figure.
    pub(super) fn draws_alone(&self) -> bool {
        match self.work() {
            StepRunKind::Step => false,
            StepRunKind::Cutoffs => self.first.is_some(),
            StepRunKind::Redraw | StepRunKind::Figure | StepRunKind::Missing => true,
        }
    }

    /// The steps whose figures it draws again.
    pub(super) fn redrawn(&self) -> Vec<GuidedStepId> {
        match &self.start.work {
            StepRunWork::Redraw { steps } => steps.clone(),
            StepRunWork::Cutoffs { then, .. } => then.iter().map(|(id, _)| *id).collect(),
            StepRunWork::Step | StepRunWork::Figure | StepRunWork::Missing => Vec::new(),
        }
    }

    /// Everything that it asks for, as far as that is known.
    pub(super) fn requests(&self) -> impl Iterator<Item = (Option<GuidedStepId>, &QuickRequest)> {
        let first = self.start.requests.iter().enumerate();
        let first = first.map(|(at, request)| {
            let step = match &self.start.work {
                StepRunWork::Redraw { steps } => steps.get(at).copied(),
                StepRunWork::Figure => Some(GuidedStepId::Changed),
                StepRunWork::Step | StepRunWork::Cutoffs { .. } | StepRunWork::Missing => {
                    self.start.step
                }
            };
            (step, request)
        });
        let then = self.first.iter().flat_map(|first| &first.then);
        first.chain(then.map(|(step, request)| (Some(*step), request)))
    }

    /// Its answers from the `from`th on, each with what it answers.
    fn answered_from(
        &self,
        from: usize,
    ) -> impl Iterator<Item = (Option<GuidedStepId>, &QuickRequest, &QuickResult)> {
        let results = self.answers.iter().map(|answer| &answer.result);
        let all = self.requests().zip(results).skip(from);
        all.map(|((step, request), result)| (step, request, result))
    }

    /// What there is to look at when the present part goes into its place.
    pub(super) fn part(&self) -> impl Iterator<Item = (&QuickRequest, &QuickResult)> {
        let second = self.first.as_ref().is_some_and(|first| first.kept);
        let from = if second { self.start.requests.len() } else { 0 };
        self.answered_from(from)
            .map(|(_, request, result)| (request, result))
    }

    /// The last request of its first part has its answer. What follows is
    /// worked out here, and written down with it.
    pub(super) fn first_done(&mut self, at_ms: i64) -> Result<()> {
        let then = match &self.start.work {
            StepRunWork::Cutoffs { then, .. } => then.clone(),
            _ => self.figures().context("The run's card is gone.")?,
        };
        let undrawn = then.is_empty() && self.work().is_step();
        let undrawn = undrawn && self.place() == GuidedStepId::Changed;
        let none = undrawn
            .then(|| in_words("No figures could be prepared for the comparison.".to_owned()));
        let over = then.is_empty();
        self.first = Some(First {
            at_ms,
            then,
            kept: false,
        });
        if over {
            self.ends(StepRunHow::Finished, none, at_ms);
        }
        Ok(())
    }

    /// The figures drawn from its tables: with the options, the colours,
    /// the groups and the Signal's figures of the moment Run was pressed.
    fn figures(&self) -> Option<Vec<(GuidedStepId, QuickRequest)>> {
        let mut analysis = self.analysis.as_deref()?.clone();
        analysis.steps.clone_from(&self.before);
        let earlier = &self.itself()?.requests;
        let id = self.place();
        let figures = if id == GuidedStepId::Changed {
            let mut card = self.start.card.as_deref()?.clone();
            card::take_first(&mut card, &self.made_first());
            let tables = step_kept::compared_tables(&self.answers.last()?.result);
            step_figures::changed_figures(&analysis, &card, earlier, &tables)
        } else {
            let results: Vec<_> = self.answers.iter().map(|a| a.result.clone()).collect();
            step_figures::pathway_figures(&analysis, earlier, &self.start.requests, &results)
        };
        Some(figures.into_iter().map(|request| (id, request)).collect())
    }

    /// What its first part puts on the card.
    fn made_first(&self) -> StepRunFirst {
        let results = || {
            let results = self.answers.iter().take(self.start.requests.len());
            results.map(|answer| &answer.result)
        };
        let mut gmt = results().filter_map(|result| result.facts["gmt"].as_str());
        let compared = self
            .start
            .requests
            .iter()
            .find_map(|request| match request {
                QuickRequest::Differential { table, .. } => Some(table),
                _ => None,
            });
        let card = self.start.card.as_deref();
        let counts = card.and_then(|card| card.tables.iter().find(|t| Some(&t.name) == compared));
        let ids = counts.and_then(|table| table.gene_ids.as_ref()?.usable().copied());
        StepRunFirst {
            differential: results()
                .flat_map(|r| r.differential.iter().cloned())
                .collect(),
            gene_ids: ids,
            tables: results().flat_map(|r| r.tables.iter().cloned()).collect(),
            gmt: gmt.next_back().map(str::to_owned),
            cutoffs: match self.start.work {
                StepRunWork::Cutoffs { cutoffs, .. } => Some(cutoffs),
                _ => None,
            },
        }
    }

    /// The same for the windows, once it is there.
    pub(super) fn first_kept(&self) -> Option<Box<StepRunFirst>> {
        let kept = self.first.as_ref().is_some_and(|first| first.kept);
        kept.then(|| Box::new(self.made_first()))
    }

    pub(super) fn first_waits(&self) -> bool {
        self.first.as_ref().is_some_and(|first| !first.kept)
    }

    /// The step that the run's place is, as it was at Run.
    pub(super) fn itself(&self) -> Option<&GuidedStep> {
        let place = self.place();
        self.before.iter().find(|step| step.id == place)
    }

    /// The name that its first part is written under.
    fn first_mark(&self) -> String {
        step_result::tables_mark(&self.id)
    }

    /// Whether `now`, the step that the run is for, has another result
    /// than the one it had at Run, or than this run's first part.
    pub(super) fn ran_since(&self, now: &GuidedStep) -> Result<bool> {
        let before = self.itself().context("the run file has no step")?;
        if self.first.as_ref().is_some_and(|first| first.kept) {
            let written = now
                .written
                .as_ref()
                .and_then(|written| written.run.as_ref());
            if written != Some(&self.first_mark()) {
                return Ok(true);
            }
        } else if !self.work().is_step() && now.requests != before.requests {
            return Ok(true);
        }
        Ok(super::runs(now) > super::runs(before) || now.last_run_ms != before.last_run_ms)
    }

    /// Whether what it ran with has changed since Run.
    pub(super) fn outdated(&self, analysis: &GuidedAnalysis) -> bool {
        let place = self.place();
        let second = self.first.as_ref().filter(|first| first.kept);
        let upto = self.before.iter().position(|step| step.id == place);
        self.before
            .iter()
            .take(upto.map_or(0, |at| at + 1))
            .any(|before| {
                let Some(now) = step_result::step(analysis, before.id) else {
                    return false;
                };
                if before.id == place && second.is_some() {
                    // Its requests and facts are this run's own.
                    return before.left_out != now.left_out;
                }
                step_result::changed(before, now)
            })
            || self.reads_changed()
    }

    /// Puts its first part into the project: the tables with the step, which
    /// isn't finished before its figures are there, or the new cutoffs with
    /// theirs. Without a result when the step has another one by now.
    pub(super) fn write_first(&mut self) -> Result<()> {
        let first = self.first.clone().context("the run has one part")?;
        let end = End::new(StepRunHow::Finished, first.at_ms);
        let place = self.place();
        let root = self.root().to_owned();
        let written = guided::write_run(&root, |analysis| {
            ensure!(self.there() == There::Same, "Its analysis isn't there.");
            let now = step_result::step(analysis, place).context("The step is gone.")?;
            let written = now.written.as_ref();
            if let Some(written) = written.filter(|w| w.run.as_ref() == Some(&self.first_mark())) {
                return Ok(Change::none(Some(written.number)));
            }
            if self.ran_since(now)? {
                return Ok(self.gone_by(analysis, &end));
            }
            let outdated = self.outdated(analysis);
            let requests = self.start.requests.clone();
            let mut results = self.answers.iter().map(|a| a.result.clone());
            let mut takes = Vec::new();
            match &self.start.work {
                StepRunWork::Cutoffs {
                    cutoffs, colours, ..
                } => {
                    let drawn = step_kept::Drawn::of(place, requests, results.collect());
                    step_kept::keep_recut(analysis, *cutoffs, drawn);
                    if colours.is_some() {
                        analysis.figure_colours.clone_from(colours);
                    }
                }
                _ => {
                    if place == GuidedStepId::Changed {
                        let result = results.next_back().context("This run has no result.")?;
                        let checks = self.start.checks.clone();
                        step_kept::keep_changed(analysis, requests, result, checks);
                    } else {
                        let results: Vec<_> = results.collect();
                        step_kept::keep_enriched(analysis, requests, &results);
                    }
                    let step = step_result::step_mut(analysis, place).context("no step")?;
                    // Those that aren't there say which are missing.
                    step.requests
                        .extend(first.then.iter().map(|(_, request)| request.clone()));
                    step.status = GuidedStatus::OutOfDate;
                    step.untried = None;
                    // Until they are there, whatever ends this run.
                    let undrawn = (!outdated)
                        .then(|| self.lacks_figures(analysis, &end))
                        .flatten();
                    let step = step_result::step_mut(analysis, place).context("no step")?;
                    step.undrawn = undrawn;
                    // Drawn from the tables that these replace.
                    takes = (first.then.iter())
                        .filter_map(|(id, request)| {
                            run::figure_file_of(&root, *id, request).transpose()
                        })
                        .collect::<Result<_>>()?;
                }
            }
            let now_ms = crate::journal::now_ms();
            let mark = self.first_mark();
            let number = step_result::mark_written(analysis, place, Some(&mark), now_ms);
            Ok(Change {
                made: Some(number),
                saves: true,
                files: self.made()?,
                takes,
            })
        })?;
        let Some(number) = written else {
            self.not_kept(end, RAN_SINCE);
            return folder::mirror(&root);
        };
        let made = self.made_first();
        folder::change_card(&root, |mut card| {
            card::take_first(&mut card, &made);
            card.written = card.written.max(Some(number));
            card
        })?;
        folder::mirror(&root)?;
        if let Some(first) = &mut self.first {
            first.kept = true;
        }
        Ok(())
    }

    /// What its step keeps beside the new tables until their figures are
    /// there.
    fn lacks_figures(&self, analysis: &GuidedAnalysis, end: &End) -> Option<Box<GuidedUndrawn>> {
        let card = self.start.card.as_deref()?;
        let stage = self.stage();
        let at = |file: &str| match &stage {
            Some(stage) => stage.file(file),
            None => self.root().join(file),
        };
        let line = self.line(end);
        let made = step_undrawn::Made {
            script: run::steps_length(self.root()),
            took_ms: line.took_ms.max(0) as u64,
            author: line.author,
            changes: line.changes,
        };
        Some(step_undrawn::begin(analysis, self.place(), card, at, made))
    }

    /// Its end is that its result isn't in the project, for the reason `why`.
    fn not_kept(&mut self, end: End, why: &str) {
        self.first = None;
        self.end = Some(End {
            unsaved: Some(why.to_owned()),
            kept: true,
            ..end
        });
        let told = self.told();
        self.end = self.end.take().map(|end| End { told, ..end });
        if let Some(stage) = self.stage() {
            stage.discard();
        }
    }

    /// Puts the figures that it drew again into their places, each with its
    /// own request, however the run ended. Why some are not, if so.
    pub(super) fn write_drawn(&self) -> Result<Option<&'static str>> {
        let drawn = self.drawn();
        let Some(place) = self.before.iter().map(|step| step.id).find(|id| {
            let mut steps = drawn.iter().map(|(step, ..)| step);
            steps.any(|step| step == id)
        }) else {
            return Ok(None);
        };
        guided::write_run(self.root(), |analysis| {
            ensure!(self.there() == There::Same, "Its analysis isn't there.");
            let step = step_result::step(analysis, place).context("The step is gone.")?;
            if (step.written.as_ref()).is_some_and(|w| w.run.as_ref() == Some(&self.id)) {
                return Ok(Change::none(None));
            }
            let stage = self.stage();
            let changed: Vec<GuidedStepId> = (self.before.iter())
                .filter(|before| {
                    let now = step_result::step(analysis, before.id);
                    now.is_none_or(|now| now.requests != before.requests)
                })
                .map(|before| before.id)
                .collect();
            let (gone, stay): (Vec<_>, Vec<_>) =
                (drawn.iter()).partition(|(id, ..)| changed.contains(id));
            let left = (!gone.is_empty()).then_some(CHANGED_SINCE);
            if let Some(stage) = &stage {
                // Also what there is of the one that R was at when it ended.
                let files = stay.iter().flat_map(|(_, _, result)| &result.figures);
                stage.keep_only(&files.map(|figure| &*figure.file).collect::<Vec<_>>());
            }
            if !stay.is_empty() {
                step_kept::report_out_of_date(analysis);
            }
            for (id, request, result) in stay {
                if let Some(stage) = &stage {
                    stage.check(request, result)?;
                }
                let now = step_result::step_mut(analysis, id).context("The step is gone.")?;
                for recorded in &mut now.requests {
                    if same_request(recorded, request) {
                        *recorded = (*request).clone();
                    }
                }
            }
            let now_ms = crate::journal::now_ms();
            step_result::mark_written(analysis, place, Some(&self.id), now_ms);
            Ok(Change {
                made: left,
                saves: true,
                files: stage.filter(Stage::begun),
                takes: Vec::new(),
            })
        })
    }

    /// Puts the figures that its step's tables lacked beside them, however
    /// the run ended. With the last one the step is done, and has the line
    /// in History that the run which made the tables didn't come to. Why
    /// they aren't there, if so.
    pub(super) fn write_missing(&self, end: &End) -> Result<Option<&'static str>> {
        let drawn = self.drawn();
        if drawn.is_empty() {
            return Ok(None);
        }
        let place = self.place();
        let root = self.root();
        guided::write_run(root, |analysis| {
            ensure!(self.there() == There::Same, "Its analysis isn't there.");
            let now = step_result::step(analysis, place).context("The step is gone.")?;
            if (now.written.as_ref()).is_some_and(|w| w.run.as_ref() == Some(&self.id)) {
                return Ok(Change::none(None));
            }
            let before = self.itself().context("the run file has no step")?;
            let same = now.undrawn == before.undrawn && now.requests == before.requests;
            if !same || !step_undrawn::drawable(root, analysis, &folder::card(root)?, place) {
                return Ok(Change::none(Some(TABLES_CHANGED)));
            }
            let stage = self.stage();
            if let Some(stage) = &stage {
                // Also what there is of the one that R was at when it ended.
                let files = drawn.iter().flat_map(|(_, _, result)| &result.figures);
                stage.keep_only(&files.map(|figure| &*figure.file).collect::<Vec<_>>());
                for (_, request, result) in &drawn {
                    stage.check(request, result)?;
                }
            }
            let step = step_result::step_mut(analysis, place).context("The step is gone.")?;
            let answers = drawn.iter().map(|(_, request, result)| (*request, *result));
            step_kept::add_missing(step, &answers.collect::<Vec<_>>());
            let took_ms = self.took_ms(end).max(0) as u64;
            if let Some(made) = &mut step.undrawn {
                made.took_ms += took_ms;
            }
            if step_undrawn::missing(step).is_empty()
                && let Some(made) = step.undrawn.take()
            {
                step.status = GuidedStatus::Done;
                step_kept::report_out_of_date(analysis);
                let line = step_result::Line {
                    at_ms: end.at_ms,
                    took_ms: made.took_ms as i64,
                    author: made.author,
                    changes: made.changes,
                };
                step_result::ran(analysis, place, line);
            }
            let now_ms = crate::journal::now_ms();
            step_result::mark_written(analysis, place, Some(&self.id), now_ms);
            Ok(Change {
                made: None,
                saves: true,
                files: stage.filter(Stage::begun),
                takes: Vec::new(),
            })
        })
    }

    /// The figures drawn again, or that were missing, that are there.
    pub(super) fn drawn(&self) -> Vec<(GuidedStepId, &QuickRequest, &QuickResult)> {
        let from = match self.work() {
            StepRunKind::Redraw | StepRunKind::Missing => 0,
            StepRunKind::Cutoffs if self.first.is_some() => self.start.requests.len(),
            _ => return Vec::new(),
        };
        self.answered_from(from)
            .filter(|(_, _, result)| result.problem.is_none() && !result.figures.is_empty())
            .filter_map(|(step, request, result)| Some((step?, request, result)))
            .collect()
    }

    /// Adds the figure from the Signal to Find changed regions.
    pub(super) fn write_figure(&self) -> Result<Option<&'static str>> {
        let place = self.place();
        guided::write_run(self.root(), |analysis| {
            ensure!(self.there() == There::Same, "Its analysis isn't there.");
            let now = step_result::step(analysis, place).context("The step is gone.")?;
            if (now.written.as_ref()).is_some_and(|w| w.run.as_ref() == Some(&self.id)) {
                return Ok(Change::none(None));
            }
            if self.ran_since(now)? {
                return Ok(Change::none(Some(CHANGED_SINCE)));
            }
            let (request, result) = self.part().next().context("no figure")?;
            let figure = result.figures.first().context("no figure")?;
            step_kept::add_figure(analysis, request.clone(), figure.clone());
            let now_ms = crate::journal::now_ms();
            step_result::mark_written(analysis, place, Some(&self.id), now_ms);
            Ok(Change {
                made: None,
                saves: true,
                files: self.made()?,
                takes: Vec::new(),
            })
        })
    }

    /// The figures that it put into the project beside a step's own Run.
    pub(super) fn drew(&self) -> Vec<(GuidedStepId, String)> {
        let drawn = if self.work() == StepRunKind::Figure {
            let all = self.answered_from(0);
            all.filter_map(|(step, request, result)| Some((step?, request, result)))
                .collect()
        } else {
            self.drawn()
        };
        let files = drawn.into_iter().flat_map(|(step, _, result)| {
            let figures = result.figures.iter();
            figures.map(move |figure| (step, figure.file.clone()))
        });
        files.collect()
    }

    /// What its page says that it is at.
    pub fn progress(&self) -> Progress {
        let asked = self.start.requests.len();
        let done = self.answers.len();
        let again = match (self.work(), &self.first) {
            (StepRunKind::Redraw, _) => Some((DRAWING_AGAIN, done, asked)),
            (StepRunKind::Missing, _) => Some((DRAWING_MISSING, done, asked)),
            (StepRunKind::Cutoffs, Some(first)) => {
                Some((DRAWING_AGAIN, done - asked, first.then.len()))
            }
            _ => None,
        };
        let again = again.filter(|(_, _, total)| *total > 0);
        let again =
            again.map(|(name, done, total)| (name, done.min(total - 1) as u64, total as u64));
        let phase = |name: &str, done, total| StepRunPhase {
            name: name.to_owned(),
            done,
            total,
        };
        let words = match again {
            Some((name, done, total)) => format!("{name}: {} of {total}…", done + 1),
            None if self.first.is_some() && self.work().is_step() => DRAWING.to_owned(),
            None => self.start.words.clone(),
        };
        let phase = match again {
            Some((name, done, total)) => Some(phase(name, done, total)),
            None if self.first.is_some() => None,
            None => self.comparisons(),
        };
        Progress {
            words,
            phase: phase.filter(|phase| phase.total > 1),
            first: self.first.as_ref().is_some_and(|first| first.kept),
        }
    }

    /// Pathways by the comparisons enriched: a load and an enrichment each.
    fn comparisons(&self) -> Option<StepRunPhase> {
        let enrich = |r: &&QuickRequest| matches!(r, QuickRequest::Enrich { .. });
        let requests = &self.start.requests;
        let count = |upto| requests.iter().take(upto).filter(enrich).count() as u64;
        (self.place() == GuidedStepId::Pathways).then(|| StepRunPhase {
            name: ENRICHING.to_owned(),
            done: count(self.answers.len()),
            total: count(requests.len()),
        })
    }
}
