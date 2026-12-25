//! The same application-owned run card in the Guide and its conversation.

use std::collections::HashMap;
use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_daemon::quick::approved::STOPPED;
use sandhill_daemon::quick::asked::changed_since;
use sandhill_proto::{
    AppRequest, Call, GuideApproved, GuideAsked, GuideAuthor, GuideChangeRow, GuideChanges,
    GuideHistory, GuideHolds, GuideNotebook, GuideNotebookState, GuideReportFigure, GuideRunCard,
    GuideStepForm, GuideStepPlan, GuidedAnalysis, GuidedKind, GuidedStatus, GuidedStepId,
    guide_words,
};
use serde_json::Value;

use super::{ai, ai_forms, ai_plans, atac_steps, images, view::t};
use crate::look;
use crate::quick::single_cell;
use crate::quick::view::{gp, line};
use crate::welcome::widgets::{self, Kind, Size};
use crate::workbench::{Workbench, now_ms};

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Work {
    /// An agent's card that waits for the analyst. The background program
    /// keeps it, and this next one (`quick::asked`, `quick::approved`).
    waits: Option<Waits>,
    /// The card that the analyst pressed Run on.
    approved: Option<GuideApproved>,
    /// What its steps were approved with.
    settled: Option<Settled>,
    /// Choices made since are on their way to the background program.
    sends: bool,
    /// That, and what the pages of its steps held, as the connection was
    /// lost: they are made again from the record, which has neither.
    before_lost: Option<(Settled, Vec<GuideStepForm>)>,
    takes: Takes,
    halted: Option<Halted>,
    /// How often the background program has told of each.
    heard: (u32, u32),
    notebooks: HashMap<String, GuideNotebookState>,
    figures: Vec<GuideReportFigure>,
    removing: Option<String>,
    notebook_run: Option<(String, Vec<String>, i64)>,
}

/// What the steps left begin with, as the background program has it: from
/// Run, or from the last choice since, here or in another window.
#[derive(Clone, PartialEq)]
struct Settled {
    card: String,
    /// What the Guide held then.
    holds: GuideHolds,
    /// Only where that was here.
    plans: Vec<GuideStepPlan>,
    forms: Vec<GuideStepForm>,
    /// Which of them these are (`GuideApproved::chosen`), once it has said.
    at: u32,
    /// Those that this Sandhill can't read: they don't run.
    unread: Vec<GuidedStepId>,
}

/// A step of an approved card that couldn't begin: the card is over.
#[derive(Clone, PartialEq)]
struct Halted {
    step: GuidedStepId,
    agent: String,
    why: String,
    /// How long the step's History was: it says more once it is longer.
    history: usize,
}

/// The waiting card, as this window shows it.
#[derive(Clone, PartialEq)]
struct Waits {
    asked: GuideAsked,
    /// When the agent asked, on this window's clock.
    since_ms: i64,
    /// What it stood for when Run could first be pressed here.
    shown: Option<Stood>,
    /// Run or Don't Run is on its way.
    answered: bool,
    /// Why that did nothing.
    problem: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Stood {
    holds: GuideHolds,
    /// What the pages of its steps had.
    forms: Vec<GuideStepForm>,
}

/// Where this window is with the approved card's next step. Only one
/// window may start it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Takes {
    #[default]
    Nothing,
    /// It has asked for the step.
    Asks,
    /// The step is this window's to start.
    Starts(GuidedStepId),
    /// Another window's, or it couldn't start: nothing more until the
    /// background program says something new.
    Leaves,
}

impl Work {
    /// An approved card has steps left.
    fn busy(&self) -> bool {
        self.approved.is_some() || self.takes == Takes::Asks
    }

    /// The card that waits, until Run or Don't Run has been pressed.
    fn waiting(&self) -> Option<&Waits> {
        self.waits.as_ref().filter(|waits| !waits.answered)
    }

    /// What the background program says of the waiting card.
    fn hears_asked(&mut self, asked: Option<GuideAsked>) {
        self.heard.0 += 1;
        let before = self.waits.take();
        self.waits = asked.map(|asked| {
            let before = before.filter(|before| before.asked.id == asked.id);
            let ago = i64::try_from(asked.asked_ago_ms).unwrap_or_default();
            Waits {
                since_ms: before.as_ref().map_or(now_ms() - ago, |b| b.since_ms),
                answered: before.as_ref().is_some_and(|before| before.answered),
                shown: before.and_then(|before| before.shown),
                problem: None,
                asked,
            }
        });
    }

    /// What the background program says of the approved card.
    fn hears(&mut self, card: Option<GuideApproved>) {
        self.heard.1 += 1;
        let next = card.as_ref().and_then(GuideApproved::next);
        self.takes = match self.takes {
            // Its answer says more.
            Takes::Asks => Takes::Asks,
            Takes::Starts(step) if next == Some(step) => Takes::Starts(step),
            _ => Takes::Nothing,
        };
        self.approved = card;
    }

    /// The approved step that a window can start, unless this one is at it.
    fn next(&self) -> Option<(String, GuidedStepId)> {
        let card = self
            .approved
            .as_ref()
            .filter(|_| self.takes == Takes::Nothing)?;
        Some((card.id.clone(), card.next()?))
    }

    /// The approved step that is this window's to start.
    fn starts(&self, step: GuidedStepId) -> Option<&GuideApproved> {
        let ours = self.takes == Takes::Starts(step);
        self.approved.as_ref().filter(|_| ours)
    }
}

/// A step as this analysis's Guide names it ("Find changed regions").
pub(super) fn name_in(wb: &Workbench, id: GuidedStepId) -> &'static str {
    wb.with_quick_untracked(|quick| quick.analysis.as_ref().map(|analysis| analysis.kind))
        .flatten()
        .map_or_else(|| id.label(), |kind| id.label_in(kind))
}

pub(crate) fn waiting(wb: &Workbench) -> bool {
    wb.guide.ai_work.with(|work| work.waiting().is_some())
}

pub(crate) fn notification(wb: &Workbench) -> Option<(String, crate::agents::notify::Asked)> {
    wb.guide.ai_work.with_untracked(|work| {
        let waits = work.waiting()?;
        let card = &waits.asked.card;
        // One told while the project was closed is no news as it opens.
        let devices = crate::devices::devices();
        let told = devices.run_memory().cards.told(&wb.host, &waits.asked.id);
        Some((
            card.author.conversation.clone(),
            crate::agents::notify::Asked {
                id: format!("guide-run-{}", waits.asked.id),
                words: format!("Asks to run {}", name_in(wb, card.request.step)),
                at_ms: (!told).then_some(waits.since_ms),
            },
        ))
    })
}

fn answer(wb: &Workbench, id: u64, result: Result<Value, String>) {
    if let Some(daemon) = wb.daemon() {
        let (result, error) = match result {
            Ok(value) => (Some(value), None),
            Err(error) => (None, Some(error)),
        };
        daemon.fire(Call::Answer { id, result, error });
    }
}

/// Why single-cell's step can't run with what its page shows, if it can't
/// (tracked). The other Guides' steps say it as they start.
fn cells_problem(wb: &Workbench, id: GuidedStepId) -> Option<String> {
    let shown = super::view::shown(wb).filter(super::view::Shown::single_cell)?;
    single_cell::agent::problem(&shown, id)
}

pub(crate) fn on_request(wb: &Workbench, request: AppRequest) {
    if wb.project_path().as_deref() != Some(&request.project) {
        return;
    }
    if request.method == "guide_notebook" {
        if let Ok(notebook) = serde_json::from_value::<GuideNotebook>(request.params) {
            wb.open_file(notebook.file);
        }
        return;
    }
    let Ok(card) = serde_json::from_value::<GuideRunCard>(request.params) else {
        return answer(
            wb,
            request.id,
            Err("Sandhill could not read the run request.".into()),
        );
    };
    if wb.guide.ai_work.with_untracked(Work::busy)
        || wb.with_quick_untracked(|quick| quick.running.is_some() || quick.guide_draft.is_some())
            != Some(false)
        || wb.guide.images.with_untracked(|g| g.running.is_some())
    {
        return answer(
            wb,
            request.id,
            Err("The Guide already has a run or a Run card waiting.".into()),
        );
    }
    // What the analyst has open or unfinished on a step's page is said now,
    // rather than run past.
    let problem = window_problem(wb, card.request.step)
        .map(str::to_owned)
        .or_else(|| untracked(|| batches_problem(wb, &card)))
        .or_else(|| steps(&card).find_map(|step| untracked(|| cells_problem(wb, step))));
    answer(wb, request.id, problem.map_or(Ok(Value::Null), Err));
}

/// Every choice that `card` names, from what its page has now, also where
/// that is the same (tracked): Run starts the step with these.
fn named(wb: &Workbench, card: &GuideRunCard) -> Vec<GuideChangeRow> {
    let changes = &card.request.changes;
    wb.with_quick(|quick| ai::named(&quick.de, changes))
        .unwrap_or_default()
}

/// Why Find changed genes can't take the batches that `card` names, if it
/// can't with what its page compares now (tracked): it would take others.
fn batches_problem(wb: &Workbench, card: &GuideRunCard) -> Option<String> {
    let factor = card.request.changes.batch.as_ref()?.factor()?;
    let takes = wb.with_quick(|quick| {
        let mut form = quick.de.clone();
        ai::apply(&mut form, &card.request.changes);
        let table = super::counts_table(quick)?;
        let choices = form.choices(&quick.card, table);
        let (first, second) = form.chosen(&choices);
        let takes = form.batch_factor(&choices, first, second);
        Some(takes == Some(factor))
    })?;
    let step = name_in(wb, card.request.step);
    (takes == Some(false)).then(|| {
        format!("With what {step} compares now, {factor} can’t be the factor of the batches.")
    })
}

/// What the Guide holds in this window (tracked).
fn holds(wb: &Workbench) -> Option<(GuideHolds, GuidedKind)> {
    wb.with_quick(|quick| {
        let analysis = quick.analysis.as_ref()?;
        Some((GuideHolds::of(analysis, &quick.card), analysis.kind))
    })
    .flatten()
}

/// The waiting card can be run from here on, the project having opened:
/// what changes in the Guide after this, it doesn't show.
pub(crate) fn shows(wb: &Workbench) {
    let state = wb.guide.ai_work;
    let card = state.with(|work| {
        let waits = work.waits.as_ref().filter(|waits| waits.shown.is_none());
        waits.map(|waits| waits.asked.card.clone())
    });
    let Some(card) = card else {
        return;
    };
    if !ready(wb, card.request.step) {
        return;
    }
    let Some((holds, _)) = holds(wb) else {
        return;
    };
    let forms = pages(wb, &card);
    state.update(|work| {
        if let Some(waits) = &mut work.waits {
            waits.shown = Some(Stood { holds, forms });
        }
    });
}

fn steps(card: &GuideRunCard) -> impl Iterator<Item = GuidedStepId> {
    let request = &card.request;
    std::iter::once(request.step).chain(request.then.iter().copied())
}

/// What the pages of `card`'s steps have now, without what it changes
/// (tracked).
fn pages(wb: &Workbench, card: &GuideRunCard) -> Vec<GuideStepForm> {
    ai_forms::held(wb, &GuideChanges::default(), steps(card))
}

/// What changed since the agent asked, after which its card can't run
/// (tracked).
fn changed(wb: &Workbench, waits: &Waits) -> Option<String> {
    if waits.asked.changed.is_some() {
        return waits.asked.changed.clone();
    }
    let was = waits.shown.as_ref()?;
    let card = &waits.asked.card;
    let (now, kind) = holds(wb)?;
    was.holds.changed(&now, kind).or_else(|| {
        ai_forms::other(&was.forms, &pages(wb, card)).map(|step| {
            let label = step.label_in(kind);
            let of = if label.ends_with('s') { "’" } else { "’s" };
            format!("{label}{of} choices changed")
        })
    })
}

/// Why the first step can't run as the card says, if it can't (tracked).
fn problem(wb: &Workbench, waits: &Waits) -> Option<String> {
    let card = &waits.asked.card;
    cells_problem(wb, card.request.step)
        .or_else(|| batches_problem(wb, card))
        .or_else(|| waits.problem.clone())
}

/// Whether Run on the card starts what it says (tracked).
fn can_run(wb: &Workbench, waits: &Waits) -> bool {
    waits.shown.is_some()
        && ready(wb, waits.asked.card.request.step)
        && changed(wb, waits).is_none()
        && problem(wb, waits).is_none()
}

fn decide(wb: &Workbench, id: &str, run_it: bool) {
    let state = wb.guide.ai_work;
    let waits = state.with_untracked(|work| {
        let waits = work.waiting().filter(|waits| waits.asked.id == id);
        waits.cloned()
    });
    let (Some(waits), Some(daemon), Some(project)) = (waits, wb.daemon(), wb.project_path()) else {
        return;
    };
    let step = waits.asked.card.request.step;
    let asked = waits.asked.id.clone();
    if !run_it {
        answered(wb, id, None);
        let declined = daemon.call_in_order::<Value>(Call::DeclineGuideRun { project, asked });
        let (wb, id) = (wb.clone(), id.to_owned());
        wb.clone().task(async move {
            if let Err(err) = declined.await {
                answered(&wb, &id, Some(crate::quick::plain_error(&err)));
            }
        });
        return;
    }
    let locating = wb.guide.links;
    if !untracked(|| can_run(wb, &waits))
        || locating.with_untracked(|links| links.locating.is_some())
    {
        return;
    }
    let Some((holds, _)) = untracked(|| holds(wb)) else {
        return;
    };
    let card = &waits.asked.card;
    // For the run's line in History.
    let mut rows = untracked(|| named(wb, card));
    rows.retain(GuideChangeRow::changes);
    let plans = ai_plans::plans(wb, card);
    let forms = untracked(|| ai_forms::held(wb, &card.request.changes, steps(card)));
    answered(wb, id, None);
    state.update(|work| {
        work.takes = Takes::Asks;
        work.settled = Some(Settled {
            card: asked.clone(),
            holds,
            plans: plans.clone(),
            forms: forms.clone(),
            at: 0,
            unread: Vec::new(),
        });
    });
    // The background program keeps the card from here on, and tells the
    // agent what came of it (`docs/design/done/guide-background-plan.md`,
    // section 7). This window starts the first step.
    let approved = daemon.call_in_order::<Option<GuideApproved>>(Call::ApproveGuideRun {
        project: project.clone(),
        asked,
        rows,
        plans,
        forms,
    });
    let (wb, id) = (wb.clone(), id.to_owned());
    wb.clone().task(async move {
        let approved = approved.await;
        // Closed meanwhile: the steps wait for the next window.
        if wb.project_path().as_deref() != Some(&project)
            || state.with_untracked(|work| work.takes != Takes::Asks)
        {
            return;
        }
        match approved {
            Ok(Some(card)) => {
                state.update(|work| {
                    work.approved = Some(card);
                    work.takes = Takes::Starts(step);
                });
                start(&wb, step);
            }
            // The card says what changed, or why it couldn't.
            not => {
                state.update(|work| work.takes = Takes::Nothing);
                let why = not.err().map(|err| crate::quick::plain_error(&err));
                answered(&wb, &id, Some(why.unwrap_or_default()));
            }
        }
    });
}

/// Run or Don't Run on the card `id` is on its way, or did nothing, for
/// `why`: then the card is there again, if it still waits.
fn answered(wb: &Workbench, id: &str, why: Option<String>) {
    let mut conversation = None;
    wb.guide.ai_work.update(|work| {
        if let Some(waits) = work.waits.as_mut().filter(|waits| waits.asked.id == id) {
            waits.answered = why.is_none();
            waits.problem = why.filter(|why| !why.is_empty());
            conversation = Some(waits.asked.card.author.conversation.clone());
        }
    });
    if let Some(conversation) = conversation {
        crate::agents::notify::guide_changed(wb, &conversation);
    }
}

/// The background program says which card waits, if any.
pub(crate) fn on_asked(wb: &Workbench, asked: Option<GuideAsked>) {
    let talk = |work: &Work| {
        let waits = work.waits.as_ref()?;
        Some(waits.asked.card.author.conversation.clone())
    };
    let state = wb.guide.ai_work;
    let before = state.with_untracked(talk);
    state.update(|work| work.hears_asked(asked));
    let now = state.with_untracked(talk);
    let other = now.clone().filter(|now| before.as_ref() != Some(now));
    for conversation in before.into_iter().chain(other) {
        crate::agents::notify::guide_changed(wb, &conversation);
    }
}

/// The background program says what is left of the project's approved card.
pub(crate) fn on_approved(wb: &Workbench, card: Option<GuideApproved>) {
    if let Some(card) = &card {
        take_forms(wb, card);
    }
    wb.guide.ai_work.update(|work| work.hears(card));
}

/// The pages show what the steps left begin with, as they do in the window
/// where it was chosen.
fn take_forms(wb: &Workbench, card: &GuideApproved) {
    let state = wb.guide.ai_work;
    let (settled, sends) = state.with_untracked(|work| {
        let settled = work.settled.clone();
        (
            settled.filter(|settled| settled.card == card.id),
            work.sends,
        )
    });
    // Those of this window came later, or its next ones are on their way.
    if settled
        .as_ref()
        .is_some_and(|s| sends || s.at >= card.chosen)
    {
        return;
    }
    let here = |form: &&GuideStepForm| {
        let settled = settled.as_ref();
        // A step that runs has taken its own already.
        let runs = !card.waits.contains(&form.step);
        settled.is_some_and(|settled| runs || settled.forms.contains(form))
    };
    let new: Vec<_> = card.forms.iter().filter(|form| !here(form)).collect();
    if settled.is_some() && new.is_empty() {
        return;
    }
    // A choice made here since Run is the last one.
    let before = state.with_untracked(|work| {
        let before = work.before_lost.clone();
        before.filter(|(settled, _)| settled.card == card.id)
    });
    let mut unread = Vec::new();
    for form in new {
        // A step that has begun meanwhile shows what it runs with.
        let waits = card.waits.contains(&form.step);
        let last = before.as_ref().filter(|_| waits).and_then(|(_, forms)| {
            let mut last = forms.iter();
            last.find(|last| last.step == form.step)
        });
        let form = last.unwrap_or(form);
        if ai_forms::put_back(wb, form).is_none() {
            tracing::warn!("cannot read the choices of {:?} on a card", form.step);
            unread.push(form.step);
        }
    }
    let held = before.map(|(settled, _)| settled.holds);
    let Some(holds) = held.or_else(|| Some(untracked(|| holds(wb))?.0)) else {
        return;
    };
    state.update(|work| {
        work.settled = Some(Settled {
            card: card.id.clone(),
            holds,
            plans: Vec::new(),
            forms: card.forms.clone(),
            at: card.chosen,
            unread,
        });
    });
}

/// What the steps left of an approved card begin with as far as this window
/// has said it, and what their pages hold now (tracked).
fn left(wb: &Workbench) -> Option<(GuideApproved, Settled, Vec<GuideStepForm>)> {
    let (approved, settled) = wb.guide.ai_work.with(|work| {
        let card = work.approved.as_ref()?;
        Some((card.clone(), work.settled.clone()?))
    })?;
    if approved.waits.is_empty() {
        return None;
    }
    let steps = approved.waits.iter().copied();
    let changes = &approved.card.request.changes;
    let mut forms = ai_forms::held(wb, changes, steps);
    // A page that couldn't take what was chosen says nothing, nor does one
    // that isn't there yet.
    forms.retain(|form| !settled.unread.contains(&form.step));
    let silent = |form: &&GuideStepForm| {
        let mut said = forms.iter();
        approved.waits.contains(&form.step) && said.all(|said| said.step != form.step)
    };
    let kept: Vec<_> = settled.forms.iter().filter(silent).cloned().collect();
    forms.extend(kept);
    Some((approved, settled, forms))
}

/// A project opens in the window, another or the same one over a new
/// connection.
pub(crate) fn opens(wb: &Workbench) {
    reads_again(wb);
    wb.guide.ai_work.update(|work| {
        *work = Work {
            before_lost: work.before_lost.take(),
            ..Work::default()
        };
    });
}

/// The project's record is about to be read, for the first time or since
/// its connection was lost.
pub(crate) fn reads_again(wb: &Workbench) {
    let before = untracked(|| left(wb)).map(|(_, settled, forms)| (settled, forms));
    wb.guide.ai_work.update(|work| {
        // Lost again before it was read.
        if before.is_some() || work.settled.is_some() {
            work.before_lost = before;
        }
        work.settled = None;
    });
}

/// A choice made on the page of a step that an approved card still has goes
/// to the background program at once: the step begins with the last one,
/// whoever starts it, also when the connection is lost or this window is
/// gone by then. One at a time: what changes meanwhile goes with the next.
pub(crate) fn tells_choices(wb: &Workbench) {
    let state = wb.guide.ai_work;
    let reads = wb.with_quick(|q| q.running.is_none() && q.busy.is_some() || q.sheet.reading());
    if reads != Some(false) || state.with(|work| work.sends) {
        return;
    }
    let (Some((card, sent)), Some(project)) = (send_choices(wb), wb.project_path()) else {
        return;
    };
    state.update(|work| work.sends = true);
    let wb = wb.clone();
    wb.clone().task(async move {
        let number = sent.await.ok().flatten();
        if wb.project_path().as_deref() != Some(&project) {
            return;
        }
        state.update(|work| {
            work.sends = false;
            let settled = work.settled.as_mut().filter(|settled| settled.card == card);
            if let (Some(settled), Some(number)) = (settled, number) {
                settled.at = number;
            }
        });
        // Another window's came after these, and were left aside. With the
        // connection lost instead, the page keeps what it shows.
        let heard = state.with_untracked(|work| work.approved.clone());
        if let Some(heard) = heard.filter(|heard| number.is_some() && heard.id == card) {
            take_forms(&wb, &heard);
        }
    });
}

/// Sends the choices for the steps left if the background program has
/// others (tracked): their card, and which ones they are once it has them.
fn send_choices(wb: &Workbench) -> Option<(String, impl Future<Output = Told> + use<>)> {
    let (approved, settled, forms) = left(wb)?;
    let (daemon, project) = (wb.daemon()?, wb.project_path()?);
    let (now, kind) = holds(wb)?;
    // Checking the images and finding the cells change them by themselves.
    let images = kind == GuidedKind::Immunofluorescence;
    let others = !images && settled.holds.other_choices(&now);
    if !others && forms.iter().all(|form| settled.forms.contains(form)) {
        return None;
    }
    let mut plans = untracked(|| ai_plans::plans(wb, &approved.card));
    plans.retain(|plan| !settled.unread.contains(&plan.step));
    let card = approved.id.clone();
    let sent = daemon.call_in_order(Call::ApprovedChoices {
        project,
        approved: approved.id,
        holds: now.clone(),
        plans: plans.clone(),
        forms: forms.clone(),
    });
    wb.guide.ai_work.update(|work| {
        work.settled = Some(Settled {
            holds: now,
            plans,
            forms,
            ..settled
        });
    });
    Some((card, sent))
}

type Told = anyhow::Result<Option<u32>>;

/// The project closes, or Sandhill quits: what is still to be said is.
pub(crate) fn leaves(wb: &Workbench) {
    let _sent = untracked(|| send_choices(wb));
}

/// Both cards, as the project opens or its connection is back. One that
/// has waited for the project is on its step's page, which opens with it.
pub(crate) fn read_cards(wb: &Workbench) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let state = wb.guide.ai_work;
    // The pages have just been made from the record.
    state.update(|work| work.settled = None);
    let heard = state.with_untracked(|work| work.heard);
    let asked = daemon.call_in_order::<Option<GuideAsked>>(Call::AskedGuideRun {
        project: project.clone(),
    });
    let approved = daemon.call_in_order::<Option<GuideApproved>>(Call::ApprovedGuideRun {
        project: project.clone(),
    });
    let wb = wb.clone();
    wb.clone().task(async move {
        let here = || wb.project_path().as_deref() == Some(&project);
        // Told of one since: that is newer.
        if let Ok(card) = asked.await
            && here()
            && state.with_untracked(|work| work.heard.0) == heard.0
        {
            let new = state.with_untracked(|work| work.waits.is_none());
            let step = card.as_ref().map(|card| card.card.request.step);
            on_asked(&wb, card);
            if let Some(step) = step.filter(|_| new) {
                wb.guided_open(step);
            }
        }
        if let Ok(card) = approved.await
            && here()
        {
            if state.with_untracked(|work| work.heard.1) == heard.1 {
                on_approved(&wb, card);
            }
            state.update(|work| work.before_lost = None);
        }
    });
}

/// How often a step that waits for what the window reads looks again.
const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// The approved card's next step starts as soon as the Guide can run it:
/// the step before it has ended, or the project is open again.
pub(crate) fn go_on(wb: &Workbench) {
    let state = wb.guide.ai_work;
    let Some((card, step)) = state.with(Work::next) else {
        return;
    };
    if !free(wb, step) {
        return;
    }
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    state.update(|work| work.takes = Takes::Asks);
    let taken = daemon.call_in_order::<bool>(Call::TakeApprovedStep {
        project: project.clone(),
        approved: card,
        step,
    });
    let wb = wb.clone();
    wb.clone().task(async move {
        let taken = taken.await.unwrap_or_default();
        if wb.project_path().as_deref() != Some(&project)
            || state.with_untracked(|work| work.takes != Takes::Asks)
        {
            return;
        }
        state.update(|work| {
            work.takes = if taken {
                Takes::Starts(step)
            } else {
                Takes::Leaves
            };
        });
        if !taken {
            return;
        }
        // The window may have begun to read since it asked: the sample
        // sheet, or the tables, which a project opened while a step ran
        // reads as that ends.
        while reads(&wb) {
            timer(LOOK_AGAIN).await;
        }
        if wb.project_path().as_deref() == Some(&project)
            && state.with_untracked(|work| work.takes == Takes::Starts(step))
        {
            start(&wb, step);
        }
    });
}

/// The Guide is at something short that a step can't start in.
fn reads(wb: &Workbench) -> bool {
    let reads = wb
        .with_quick_untracked(|q| q.busy.is_some() || q.sheet.reading() || q.guide_draft.is_some());
    reads == Some(true)
}

/// Starts a step of an approved request, as its own Run button does.
fn start(wb: &Workbench, step: GuidedStepId) {
    // What the footer would say in place of Run: the request was checked
    // when it came, and the Guide may have changed since.
    let Some(analysis) = wb.guided_analysis() else {
        return couldnt_begin(wb, step, "The Guide was closed.");
    };
    if let Some(problem) = analysis
        .agent_problem(step)
        .or_else(|| window_problem(wb, step))
        .or_else(|| wb.guided_groups_problem(step))
    {
        return couldnt_begin(wb, step, problem);
    }
    let unread = wb.guide.ai_work.with_untracked(|work| {
        let settled = work.settled.as_ref();
        settled.is_some_and(|settled| settled.unread.contains(&step))
    });
    if unread {
        return couldnt_begin(wb, step, UNREAD);
    }
    // The card's choices, which its Run approved: in the form now, whichever
    // window starts the step.
    let chosen = wb.guide.ai_work.with_untracked(|work| {
        let asked = &work.starts(step)?.card.request;
        (asked.step == step).then(|| asked.changes.clone())
    });
    if step == GuidedStepId::Changed
        && let Some(chosen) = chosen
    {
        wb.update_quick(|q| ai::apply(&mut q.de, &chosen));
    }
    let cells = analysis.kind == GuidedKind::SingleCell;
    if cells {
        if let Some(problem) = untracked(|| cells_problem(wb, step)) {
            return couldnt_begin(wb, step, &problem);
        }
        // Right after Compare conditions, its gene sets aren't listed yet:
        // whether they are here decides if Pathways can run.
        if step == GuidedStepId::Pathways
            && let Some(listed) = wb.py_libraries_unlisted()
        {
            let wb = wb.clone();
            wb.clone().task(async move {
                listed.await;
                let waits = wb
                    .guide
                    .ai_work
                    .with_untracked(|work| work.starts(step).is_some());
                if waits {
                    start(&wb, step);
                }
            });
            return;
        }
    }
    match step {
        _ if cells => single_cell::agent::run(wb, step),
        GuidedStepId::CompareGroups => match analysis.kind {
            GuidedKind::Rtqpcr => wb.qpcr_compare(None),
            GuidedKind::WesternBlot => wb.blots_compare(None),
            GuidedKind::Immunofluorescence => wb.images_compare(),
            _ => (),
        },
        GuidedStepId::ImageQuality => wb.images_check(),
        GuidedStepId::FindCells => wb.images_find(false),
        GuidedStepId::Quality => wb.guided_run_quality(),
        GuidedStepId::NearbyGenes => wb.guided_run_nearby(),
        GuidedStepId::Changed => wb.guided_run_changed(),
        GuidedStepId::Motifs => wb.guided_run_motifs(),
        GuidedStepId::Pathways => wb.guided_run_pathways(),
        _ => (),
    }
    if !under_way(wb, step) {
        not_started(wb, step);
    }
}

/// Whether the step runs, or waits for the R that is starting for it
/// (RT-qPCR and Western blot need none before their last steps).
fn under_way(wb: &Workbench, step: GuidedStepId) -> bool {
    images_at_work(wb)
        || wb.with_quick_untracked(|q| {
            q.running.as_ref().is_some_and(|(_, id)| *id == Some(step))
                || bench(q.analysis.as_ref()) && q.rerun.is_some() && q.busy.is_some()
        }) == Some(true)
}

/// A step whose approved choices came from another version.
const UNREAD: &str =
    "This Sandhill can’t read the choices that the step was approved with. Ask for it again.";

/// A step that needs R on a device without it.
pub(crate) const NO_R: &str = "Sandhill found no R to run this step in.";

fn not_started(wb: &Workbench, step: GuidedStepId) {
    let error = wb
        .with_quick_untracked(|q| q.error.clone().or_else(|| q.not_ready.then(|| NO_R.into())))
        .flatten()
        .or_else(|| wb.guide.images.with_untracked(|g| g.error.clone()))
        .unwrap_or_else(|| "This step could not start. Check its choices in the Guide.".into());
    if wb.with_quick_untracked(|q| bench(q.analysis.as_ref())) == Some(true) {
        // Nothing runs later for a request that was answered.
        wb.update_quick(|q| q.rerun = None);
    }
    couldnt_begin(wb, step, &error);
}

/// R is ready, or didn't start, for what waited for it (`stopped`): an
/// approved step that isn't running now is answered, once.
pub(crate) fn r_settled(wb: &Workbench) {
    if wb.with_quick_untracked(|q| bench(q.analysis.as_ref())) != Some(true) {
        return;
    }
    let takes = wb.guide.ai_work.with_untracked(|work| work.takes);
    if let Takes::Starts(step) = takes
        && !under_way(wb, step)
    {
        not_started(wb, step);
    }
}

/// RT-qPCR and Western blot: R starts with the first step that needs it.
fn bench(analysis: Option<&GuidedAnalysis>) -> bool {
    analysis.is_some_and(|a| matches!(a.kind, GuidedKind::Rtqpcr | GuidedKind::WesternBlot))
}

/// An immunofluorescence job runs, or a save or a start is on its way.
fn images_at_work(wb: &Workbench) -> bool {
    wb.guide
        .images
        .with_untracked(|g| g.sending || g.running.is_some())
}

/// What only this window knows and the footer would say in place of Run.
/// Add and Find the Cells installs something, so it stays the analyst's.
fn window_problem(wb: &Workbench, step: GuidedStepId) -> Option<&'static str> {
    let images = wb.with_quick_untracked(|q| q.analysis.as_ref().is_some_and(images::is_images));
    if images != Some(true) {
        return None;
    }
    wb.guide.images.with_untracked(|g| match step {
        GuidedStepId::FindCells => {
            let finder = g.cells.settings.finder;
            let reviewed = matches!(g.cells.review_for(finder), Some(Ok(_)));
            (reviewed && !g.cells.ready(finder)).then_some(
                "The cell finder isn’t installed. The analyst can press Add and Find the Cells in Find the cells.",
            )
        }
        GuidedStepId::CompareGroups => {
            let none = g.cells.measures.as_ref().is_some_and(Vec::is_empty);
            (none && matches!(g.cells.plan, Some(Ok(_))))
                .then_some("Tick at least one measure in Compare groups first.")
        }
        _ => None,
    })
}

/// Whether an approved card's later step can be tried now: the Guide has
/// read its record and is at nothing else. What still keeps the step from
/// running is then the agent's answer.
fn free(wb: &Workbench, step: GuidedStepId) -> bool {
    if wb.with_quick(|q| q.analysis.as_ref().is_some_and(images::is_images)) != Some(true) {
        return ready(wb, step);
    }
    wb.with_quick(|q| q.busy.is_none() && q.guide_draft.is_none()) == Some(true)
        && wb.guide.images.with(|g| {
            g.imaging.is_some()
                && !g.waiting()
                && g.running.is_none()
                && (step != GuidedStepId::FindCells || g.cells.change.is_none())
        })
}

/// Whether Run on the card can start `step` now: nothing is at work, and
/// no choice of the step is open and unsaved, which the run would not use.
fn ready(wb: &Workbench, step: GuidedStepId) -> bool {
    let session = wb.with_quick(|q| {
        // The groups are the sample sheet's, once it is read.
        let idle = q.busy.is_none() && !q.sheet.reading() && q.guide_draft.is_none();
        (
            idle,
            q.loaded_in.is_some(),
            q.analysis.as_ref().map(|a| a.kind),
        )
    });
    let Some((true, loaded, kind)) = session else {
        return false;
    };
    match kind {
        Some(GuidedKind::Rtqpcr) => wb.guide.qpcr.with(|g| !g.sending && g.changing.is_none()),
        Some(GuidedKind::WesternBlot) => {
            wb.guide.blots.with(|g| !g.sending && g.changing.is_none())
        }
        Some(GuidedKind::Immunofluorescence) => wb.guide.images.with(|g| {
            let settled = !g.waiting() && g.running.is_none();
            settled
                && match step {
                    GuidedStepId::FindCells => {
                        g.cells.change.is_none() && g.cells.ready(g.cells.settings.finder)
                    }
                    GuidedStepId::CompareGroups => {
                        !g.cells.compare_change
                            && g.cells.measures.as_ref().is_some_and(|m| !m.is_empty())
                    }
                    _ => true,
                }
        }),
        _ => loaded,
    }
}

pub(super) fn attribution(
    wb: &Workbench,
    step: GuidedStepId,
) -> (Option<GuideAuthor>, Vec<GuideChangeRow>) {
    wb.guide.ai_work.with_untracked(|work| {
        if let Some(GuideApproved { card, changes, .. }) = work.starts(step) {
            let first = card.request.step == step;
            let changes = if first { changes.clone() } else { Vec::new() };
            return (Some(card.author.clone()), changes);
        }
        (None, Vec::new())
    })
}

/// Whether `step`, which this window is about to start, goes on when its
/// project closes first.
pub(super) fn goes_on(wb: &Workbench, step: GuidedStepId) -> bool {
    let work = wb.guide.ai_work;
    work.with_untracked(|work| work.starts(step).is_some_and(|card| card.settled))
}

/// Whether an approved step follows the one that runs, and needs no window.
pub(super) fn goes_on_after(wb: &Workbench) -> bool {
    let kind = wb.with_quick_untracked(|q| q.analysis.as_ref().map(|analysis| analysis.kind));
    let next = wb.guide.ai_work.with_untracked(|work| {
        let card = work.approved.as_ref()?;
        card.waits.first().copied()
    });
    let alone = kind.flatten().zip(next);
    alone.is_some_and(|(kind, next)| kind.goes_on_alone(next))
}

/// Stop Kernels and Close: the approved step that would begin next doesn't
/// begin later. While the one before it runs, that one's stop ends the card;
/// it may have ended by now, which this window hasn't heard.
pub(super) fn stopped_on_leaving(wb: &Workbench) {
    let next = wb.guide.ai_work.with_untracked(|work| {
        let card = work.approved.as_ref()?;
        Some((card.id.clone(), card.waits.first().copied()?))
    });
    if let (Some((approved, step)), Some(daemon), Some(project)) =
        (next, wb.daemon(), wb.project_path())
    {
        let _sent = daemon.call_in_order::<Value>(Call::ApprovedStepEnded {
            project,
            approved,
            step,
            why: Some(STOPPED.into()),
        });
    }
}

/// Whether an approved step that this window starts asks for what Run
/// settled: the background program starts it with that when no window is
/// there. Choices changed since are another matter.
pub(super) fn as_planned(wb: &Workbench, same: impl FnOnce(&[GuideStepPlan]) -> bool) -> bool {
    let Some((now, _)) = untracked(|| holds(wb)) else {
        return true;
    };
    let work = wb.guide.ai_work.get_untracked();
    let Some((settled, card)) = work.settled.zip(work.approved) else {
        return true;
    };
    let changes = &card.card.request.changes;
    let forms = untracked(|| ai_forms::held(wb, changes, steps(&card.card)));
    settled.holds.other_choices(&now)
        || ai_forms::other(&settled.forms, &forms).is_some()
        || same(&settled.plans)
}

pub(super) fn finished(wb: &Workbench, id: GuidedStepId) {
    let notebooks = wb
        .guide
        .ai_work
        .with_untracked(|work| work.notebooks.keys().cloned().collect::<Vec<_>>());
    for file in notebooks {
        notebook_opened(wb, &file);
    }
    ended(wb, id, None);
}

/// An approved step that this window was to start doesn't begin, for `why`:
/// its page says that a request waited for it, and the agent is told.
pub(super) fn couldnt_begin(wb: &Workbench, id: GuidedStepId, why: &str) {
    let history = wb.guided_analysis().and_then(|analysis| {
        let step = super::step(&analysis, id)?;
        Some(step.history.len())
    });
    wb.guide.ai_work.update(|work| {
        if let Some(card) = work.starts(id) {
            work.halted = Some(Halted {
                step: id,
                agent: card.card.author.agent.clone(),
                why: why.into(),
                history: history.unwrap_or_default(),
            });
        }
    });
    failed(wb, id, why);
}

pub(super) fn failed(wb: &Workbench, id: GuidedStepId, error: &str) {
    ended(wb, id, Some(error));
}

/// The approved step that this window started has ended. The background
/// program tells the agent: of one that couldn't start it knows from here,
/// of any other by itself.
fn ended(wb: &Workbench, id: GuidedStepId, why: Option<&str>) {
    let mut started = None;
    wb.guide.ai_work.update(|work| {
        started = work.starts(id).map(|card| card.id.clone());
        if started.is_some() {
            work.takes = Takes::Leaves;
        }
    });
    let (Some(approved), Some(daemon), Some(project)) = (started, wb.daemon(), wb.project_path())
    else {
        return;
    };
    // After the record's own save, which has the step's result.
    let _sent = daemon.call_in_order::<Value>(Call::ApprovedStepEnded {
        project,
        approved,
        step: id,
        why: why.map(Into::into),
    });
}

/// The analysis closes, or the window opens another. The cards stay with the
/// background program, for whichever window opens it next.
pub(crate) fn closing(wb: &Workbench) {
    wb.guide.ai_work.update(|work| {
        work.waits = None;
        work.approved = None;
        work.settled = None;
        work.before_lost = None;
        work.halted = None;
        work.takes = Takes::Nothing;
    });
}

pub(crate) fn notebook_opened(wb: &Workbench, file: &str) {
    if !file.starts_with("notebooks/") || !(file.ends_with(".qmd") || file.ends_with(".ipynb")) {
        return;
    }
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let file = file.to_owned();
    // After the record's save, which a step that just ended has only asked for.
    let read = daemon.call_in_order::<Option<GuideNotebookState>>(Call::GuideNotebookRead {
        project: project.clone(),
        file: file.clone(),
    });
    let wb = wb.clone();
    wb.clone().task(async move {
        let state = read.await.ok().flatten();
        if wb.project_path().as_deref() == Some(&project) {
            wb.guide.ai_work.update(|work| {
                if let Some(state) = state {
                    work.notebooks.insert(file, state);
                } else {
                    work.notebooks.remove(&file);
                }
            });
        }
    });
}

pub(crate) fn notebook_note(wb: &Workbench, file: &str) -> Option<View> {
    let state = wb
        .guide
        .ai_work
        .with(|work| work.notebooks.get(file).cloned())?;
    let p = gp();
    let words = if state.stale.is_empty() {
        "From the Guide".into()
    } else {
        let steps = state
            .stale
            .iter()
            .map(|id| name_in(wb, *id))
            .collect::<Vec<_>>()
            .join(", ");
        format!("From the Guide · {steps} changed. Run All to bring this notebook up to date.")
    };
    Some(
        view()
            .flex_none()
            .px(px(look::PANE_PAD_X))
            .py(px(look::GAP_4))
            .child(line(
                words,
                if state.stale.is_empty() {
                    p.muted
                } else {
                    p.err
                },
            ))
            .test_id("guide-notebook-source"),
    )
}

pub(crate) fn notebook_stale(wb: &Workbench, file: &str) -> bool {
    file.starts_with("notebooks/")
        && wb.guide.ai_work.with(|work| {
            work.notebooks
                .get(file)
                .is_some_and(|state| !state.stale.is_empty())
        })
}

pub(crate) fn notebook_is_open(wb: &Workbench) -> bool {
    wb.open_file.with(|file| {
        file.as_ref().is_some_and(|file| {
            wb.guide
                .ai_work
                .with(|work| work.notebooks.contains_key(file))
        })
    })
}

pub(crate) fn notebook_run_all(wb: &Workbench) {
    let Some(file) = wb.open_file.get_untracked() else {
        return;
    };
    let notebook = wb
        .guide
        .ai_work
        .with_untracked(|work| work.notebooks.get(&file).cloned());
    let Some(notebook) = notebook else { return };
    let Some(document) = wb.notebook.get_untracked() else {
        return;
    };
    let (first, ids): (Option<String>, Vec<String>) = if document.quarto_source() {
        wb.page.chunks.with_untracked(|chunks| {
            let first = chunks
                .first()
                .filter(|chunk| chunk.label.as_deref() == Some("from-the-guide"));
            (
                first.map(|chunk| chunk.code.clone()),
                chunks.iter().map(|chunk| chunk.id.clone()).collect(),
            )
        })
    } else {
        let cells = || {
            document
                .cells
                .iter()
                .filter(|cell| cell.kind == crate::notebook::CellKind::Code)
        };
        let first = cells().next().filter(|cell| cell.id == "from-the-guide");
        (
            first.and_then(|cell| wb.cell_source(&cell.id)),
            cells().map(|cell| cell.id.clone()).collect(),
        )
    };
    if first.is_some_and(|code| {
        notebook.notebook.inputs.iter().all(|input| {
            let named = input.name.as_ref().unwrap_or(&input.file);
            serde_json::to_string(named).is_ok_and(|name| code.contains(&name))
        })
    }) {
        wb.guide
            .ai_work
            .update(|work| work.notebook_run = Some((file, ids, now_ms())));
    }
}

pub(crate) fn notebook_finished(wb: &Workbench, more: bool) {
    if more {
        return;
    }
    let run = wb
        .guide
        .ai_work
        .with_untracked(|work| work.notebook_run.clone());
    let Some((file, ids, started)) = run else {
        return;
    };
    if wb.open_file.get_untracked().as_ref() != Some(&file) {
        return;
    }
    wb.guide.ai_work.update(|work| work.notebook_run = None);
    let completed = wb.cell_runs.with_untracked(|runs| {
        ids.iter().all(|id| {
            runs.get(id).is_some_and(|run| {
                run.finished_ms.is_some_and(|at| at >= started)
                    && run.status.as_deref() == Some("ok")
            })
        })
    });
    if !completed {
        return;
    }
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let refresh = daemon.call::<()>(Call::GuideNotebookRefresh {
        project,
        file: file.clone(),
    });
    let wb = wb.clone();
    wb.clone().task(async move {
        if refresh.await.is_ok() {
            notebook_opened(&wb, &file);
        }
    });
}

pub(crate) fn load_figures(wb: &Workbench) {
    let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
        return;
    };
    let read = daemon.call::<Vec<GuideReportFigure>>(Call::GuideReportFigures {
        project: project.clone(),
    });
    let wb = wb.clone();
    wb.clone().task(async move {
        if let Ok(figures) = read.await
            && wb.project_path().as_deref() == Some(&project)
        {
            wb.guide.ai_work.update(|work| work.figures = figures);
        }
    });
}

pub(crate) fn figure_action(
    wb: &Workbench,
    shown: &crate::notebook::Shown,
    code: impl FnOnce() -> String,
) -> Option<View> {
    let crate::notebook::Shown::Plot { mime, value, .. } = shown else {
        return None;
    };
    if mime != "image/png" {
        return None;
    }
    let file = wb.open_file.get()?;
    let owned = wb
        .guide
        .ai_work
        .with(|work| work.notebooks.contains_key(&file));
    if !owned {
        return None;
    }
    let showing = signal(false);
    let caption = signal(String::new());
    let caption_missing = move || caption.with(|words| words.trim().is_empty());
    let code = code();
    let wb = wb.clone();
    let value = value.clone();
    Some(view().child(dynamic(move || {
        if !showing.get() {
            return widgets::button("Add to Report…", None, Kind::Plain, Size::Row)
                .test_id("guide-report-add")
                .on_press(move || showing.set(true));
        }
        let wb = wb.clone();
        let file = file.clone();
        let value = value.clone();
        let code = code.clone();
        // Keep the caption controls in the figure's row. Quarto draws this
        // result in a block whose measured height may already be in use.
        view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_8))
            .child(
                view().flex_1().min_w(px(0.0)).child(
                    widgets::on_escape(widgets::field(caption, "Figure caption"), move || {
                        showing.set(false);
                    })
                    .h(move || px(look::control_row()))
                    .test_id("guide-report-caption"),
                ),
            )
            .child(
                widgets::button("Cancel", None, Kind::Plain, Size::Row)
                    .on_press(move || showing.set(false)),
            )
            .child(
                widgets::button("Add Figure", None, Kind::Primary, Size::Row)
                    .test_id("guide-report-add-confirm")
                    .disabled(caption_missing)
                    .style_when(caption_missing, |style| style.opacity(0.5))
                    .on_press(move || {
                        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
                            return;
                        };
                        let near = wb.join(&file);
                        let item = crate::plot_window::Item::picture(
                            "",
                            "Notebook figure",
                            "image/png",
                            value.clone(),
                            near.as_deref(),
                        );
                        let file = file.clone();
                        let code = code.clone();
                        let words = caption.get_untracked();
                        let wb = wb.clone();
                        showing.set(false);
                        wb.clone().task(async move {
                            let result = async {
                                let png = crate::plot_window::original(&daemon, &item).await?;
                                daemon
                                    .call::<()>(Call::GuideReportAdd {
                                        project,
                                        notebook: file,
                                        caption: words,
                                        code,
                                        png,
                                    })
                                    .await?;
                                Ok::<_, anyhow::Error>(())
                            }
                            .await;
                            match result {
                                Ok(()) => {
                                    // The words where the figure is: the
                                    // report already written lacks it.
                                    let written = wb.guided_analysis().is_some_and(|analysis| {
                                        super::step(&analysis, GuidedStepId::Report)
                                            .is_some_and(|step| step.status != GuidedStatus::NotRun)
                                    });
                                    wb.notice.notice(if written {
                                        "Figure added. Write the report again to include it."
                                    } else {
                                        "Figure added to the report"
                                    });
                                    wb.guided_report_outdated();
                                    load_figures(&wb);
                                }
                                Err(err) => wb
                                    .notice
                                    .problem(format!("Could not add the figure: {err:#}")),
                            }
                        });
                    }),
            )
    })))
}

pub(crate) fn figures(wb: &Workbench) -> Option<View> {
    let list = wb.guide.ai_work.with(|state| state.figures.clone());
    if list.is_empty() {
        return None;
    }
    let pending = wb.guide.ai_work.with(|state| state.removing.clone());
    let mut body = view()
        .gap(px(look::GAP_6))
        .test_id("guide-report-figures")
        .child(t("Also in the report").font_weight(FontWeight::SEMIBOLD));
    for figure in list {
        let mut row = view()
            .flex_row()
            .items_center()
            .gap(px(look::GAP_6))
            .min_h(move || px(look::row()));
        let p = gp();
        let file = figure.file.clone();
        let state = wb.guide.ai_work;
        if pending.as_deref() == Some(&file) {
            let remove = wb.clone();
            row = row
                .child(t(format!("Remove {}?", figure.caption)).flex_1())
                .child(
                    widgets::button("Cancel", None, Kind::Plain, Size::Row)
                        .on_press(move || state.update(|work| work.removing = None)),
                )
                .child(
                    widgets::button("Remove", None, Kind::Danger, Size::Row).on_press(move || {
                        let (Some(daemon), Some(project)) =
                            (remove.daemon(), remove.project_path())
                        else {
                            return;
                        };
                        let remove = remove.clone();
                        let call = daemon.call::<()>(Call::GuideReportRemove {
                            project,
                            file: file.clone(),
                        });
                        state.update(|work| work.removing = None);
                        remove.clone().task(async move {
                            match call.await {
                                Ok(()) => {
                                    remove.guided_report_outdated();
                                    load_figures(&remove);
                                }
                                Err(err) => remove
                                    .notice
                                    .problem(format!("Could not remove the figure: {err:#}")),
                            }
                        });
                    }),
                );
        } else {
            row = row.child(t(figure.caption).flex_1());
            if !figure.stale.is_empty() {
                row = row.child(line("Out of date", p.muted));
            }
            row = row.child(
                widgets::button("Remove", None, Kind::Plain, Size::Row)
                    .on_press(move || state.update(|work| work.removing = Some(file.clone()))),
            );
        }
        body = body.child(row);
    }
    Some(body)
}

/// The later steps of a card that don't go on with the project closed.
fn needs_window(analysis: &GuidedAnalysis, then: &[GuidedStepId]) -> Option<String> {
    let kind = analysis.kind;
    let waits = then.iter().skip_while(|step| kind.goes_on_alone(**step));
    let waits: Vec<_> = waits.map(|step| step.label_in(kind)).collect();
    let (last, first) = waits.split_last()?;
    Some(if first.is_empty() {
        format!("With the project closed, {last} waits until you open it again.")
    } else {
        let first = first.join(", ");
        format!("With the project closed, {first} and {last} wait until you open it again.")
    })
}

/// "Method  DESeq2 → edgeR", or "Method  edgeR" where the page has it.
fn says(row: &GuideChangeRow) -> String {
    let (label, to) = (&row.label, &row.to);
    match &row.from {
        _ if !row.changes() => format!("{label}  {to}"),
        Some(from) => format!("{label}  {from} → {to}"),
        None => format!("{label}  {} → {to}", guide_words::NOT_SET),
    }
}

/// What an agent's request has to say above a step's page: its card, or
/// that the step begins by itself in its turn, or couldn't.
pub(crate) fn above(wb: &Workbench, step: &sandhill_proto::GuidedStep) -> Option<View> {
    if let Some(card) = card(wb, Some(step.id), None) {
        return Some(card);
    }
    let words = halted(wb, step).or_else(|| turn(wb, step.id))?;
    let words = line(words, gp().muted).max_w(|| px(look::reading_measure()));
    Some(view().test_id("guide-run-turn").child(words))
}

fn turn(wb: &Workbench, id: GuidedStepId) -> Option<String> {
    let kind = wb.with_quick(|q| q.analysis.as_ref().map(|analysis| analysis.kind));
    let kind = kind.flatten()?;
    wb.guide.ai_work.with(|work| {
        let card = work.approved.as_ref()?;
        let at = card.waits.iter().position(|step| *step == id)?;
        let before = at.checked_sub(1).map(|at| card.waits[at]).or(card.runs);
        let after = before.map(|step| format!(" after {}", step.label_in(kind)));
        Some(format!(
            "{} asked for this step too. It begins by itself{}, with the last choices on this \
             page.",
            card.card.author.agent,
            after.unwrap_or_default(),
        ))
    })
}

fn halted(wb: &Workbench, step: &sandhill_proto::GuidedStep) -> Option<String> {
    let halted = wb.guide.ai_work.with(|work| work.halted.clone())?;
    if halted.step != step.id || halted.history != step.history.len() {
        return None;
    }
    // The page says why by itself, where the step's own Run would have.
    let shown = wb.with_quick(|q| {
        let said = q.error.as_ref() == Some(&halted.why) || q.not_ready;
        (q.running.is_some() || q.busy.is_some(), said)
    });
    let (busy, said) = shown?;
    let said = said
        || wb
            .guide
            .images
            .with(|g| g.error.as_ref() == Some(&halted.why));
    let why = if said {
        String::new()
    } else {
        format!(" {}", halted.why)
    };
    (!busy).then(|| {
        format!(
            "This is the step that {}’s request was waiting for. It couldn’t begin, so nothing \
             more of the request runs.{why}",
            halted.agent
        )
    })
}

pub(crate) fn card(
    wb: &Workbench,
    step: Option<GuidedStepId>,
    conversation: Option<&str>,
) -> Option<View> {
    let waits = wb.guide.ai_work.with(|work| work.waiting().cloned())?;
    let card = &waits.asked.card;
    if step.is_some_and(|id| id != card.request.step)
        || conversation.is_some_and(|id| id != card.author.conversation)
    {
        return None;
    }
    let req = &card.request;
    let p = gp();
    let name = name_in(wb, req.step);
    let agent = &card.author.agent;
    // In the conversation it is KokonutUI's card, Run in ink (Juanjose,
    // 2026-12-18, Q1469, Q1470); the Guide's keeps its look and accent.
    let in_chat = conversation.is_some();
    let mut body = view()
        .w_full()
        .gap(px(look::GAP_8))
        .child(t(format!("{agent} wants to run {name}")).font_weight(FontWeight::SEMIBOLD));
    for row in named(wb, card) {
        body = body.child(line(says(&row), p.muted));
    }
    if !req.then.is_empty() {
        let then = req
            .then
            .iter()
            .map(|step| name_in(wb, *step))
            .collect::<Vec<_>>()
            .join(", ");
        body = body.child(line(format!("Then runs {then}."), p.muted));
        let begins = if req.then.len() == 1 {
            "It begins by itself, with the last choices on its page."
        } else {
            "They begin by themselves, with the last choices on their pages."
        };
        body = body.child(line(begins, p.muted));
    }
    if let Some(analysis) = wb.guided_analysis() {
        body = body.children(needs_window(&analysis, &req.then).map(|words| line(words, p.muted)));
        // Run allows this download as the step's own button does
        // ("Download and Find Motifs").
        if req.step == GuidedStepId::Motifs || req.then.contains(&GuidedStepId::Motifs) {
            body = body
                .children(atac_steps::motifs_download(&analysis).map(|words| line(words, p.muted)));
        }
        let later: Vec<_> = analysis
            .steps
            .iter()
            // Image quality changes nothing the later steps read.
            .filter(|_| req.step != GuidedStepId::ImageQuality || !req.then.is_empty())
            .skip_while(|s| s.id != req.step)
            .skip(1)
            .filter(|s| super::finished(s.status) && !req.then.contains(&s.id))
            .map(|s| s.id.label_in(analysis.kind))
            .collect();
        if !later.is_empty() {
            body = body.child(line(
                format!("{} will then be out of date.", later.join(", ")),
                p.muted,
            ));
        }
        let device = if wb.host == sandhill_link::LOCAL {
            "On This Mac"
        } else {
            "On this project’s device"
        };
        let place = super::step(&analysis, req.step)
            .and_then(|step| step.last_run_ms)
            .map_or_else(
                || device.to_owned(),
                |ms| format!("{device} · last time {}", crate::units::duration(ms as i64)),
            );
        body = body.child(line(place, p.muted));
    }
    let changed = changed(wb, &waits);
    let problem = problem(wb, &waits).filter(|_| changed.is_none());
    if let Some(changed) = &changed {
        body = body.child(line(changed_since(agent, changed), p.muted));
    } else if let Some(problem) = &problem {
        // A form opened since it asked: Run waits for it, as the step's own.
        body = body.child(line(problem.clone(), p.muted));
    } else {
        let since = waits.since_ms;
        // Its call is over, or the project was closed: then days can pass.
        let over = (!waits.asked.waits).then(|| agent.clone());
        body = body.child(
            text(move || {
                let elapsed = look::motion::second().saturating_sub(since);
                let ago = crate::units::duration(look::motion::seconds_counted(elapsed));
                match &over {
                    Some(agent) => format!(
                        "{agent} asked {ago} ago. It hears what came of it with your next message."
                    ),
                    None if elapsed < 1000 => "Waiting for you".into(),
                    None => format!("Waiting for you · {ago}"),
                }
            })
            .text_color(p.muted)
            .text_size(move || px(look::small())),
        );
    }
    let can_run = can_run(wb, &waits);
    let no = wb.clone();
    let yes = wb.clone();
    let (id, yes_id) = (waits.asked.id.clone(), waits.asked.id.clone());
    let (plain, main, size) = if in_chat {
        (Kind::Ghost, Kind::Ink, Size::Pill)
    } else {
        (Kind::Plain, Kind::Primary, Size::Card)
    };
    let mut actions =
        view()
            .flex_row()
            .flex_wrap()
            .gap(px(if in_chat { look::GAP_4 } else { look::GAP_8 }));
    if in_chat {
        let show = wb.clone();
        let step = req.step;
        actions = actions.child(
            widgets::button("Show in Guide", None, plain, size).on_press(move || {
                show.select_guide();
                show.guided_open(step);
            }),
        );
    }
    let decision = view()
        .flex_row()
        .gap(px(if in_chat { look::GAP_4 } else { look::GAP_8 }))
        .child(
            widgets::button("Don’t Run", None, plain, size)
                .test_id("guide-run-no")
                .on_press(move || decide(&no, &id, false)),
        )
        .child(widgets::enabled(
            widgets::button("Run", None, main, size)
                .test_id("guide-run-yes")
                .on_press(move || decide(&yes, &yes_id, true)),
            can_run,
        ));
    // In the conversation Don't Run and Run stay together at the right,
    // going under Show in Guide together in a narrow pane.
    let decision = if in_chat {
        decision.flex_grow(1.0).justify_end()
    } else {
        decision
    };
    let body = body.child(actions.child(decision));
    Some(if in_chat {
        crate::agents::surfaces::tray_card(body).test_id("guide-run-card")
    } else {
        look::float_surface()
            .w_full()
            .p(px(look::GAP_12))
            .test_id("guide-run-card")
            .child(body)
    })
}

pub(crate) fn history(step: &sandhill_proto::GuidedStep, wb: &Workbench) -> Option<View> {
    step.history.last()?;
    let key = format!("history:{:?}", step.id);
    let expanded = wb.guide.opened.with(|opened| opened.contains(&key));
    let mut list = view().gap(px(look::GAP_4)).test_id("guide-history");
    for entry in step
        .history
        .iter()
        .rev()
        .take(if expanded { step.history.len() } else { 1 })
    {
        list = list.child(history_line(entry));
    }
    if step.history.len() > 1 {
        let opened = wb.guide.opened;
        list = list.child(
            widgets::button(
                if expanded { "Show Latest" } else { "Show All" },
                None,
                Kind::Plain,
                Size::Row,
            )
            .on_press(move || {
                opened.update(|set| {
                    if !set.remove(&key) {
                        set.insert(key.clone());
                    }
                })
            }),
        );
    }
    Some(list)
}

fn history_line(entry: &GuideHistory) -> View {
    use chrono::TimeZone as _;
    let p = gp();
    let time = chrono::Local
        .timestamp_millis_opt(entry.at_ms)
        .single()
        .map(|at| at.format("%b %-d %H:%M").to_string())
        .unwrap_or_default();
    let stopped = entry.stopped_ms.map(|ms| {
        let after = crate::units::duration(ms as i64);
        if let Some(why) = &entry.unsaved {
            let ran = entry.author.as_ref().map_or_else(
                || "Run by you".to_owned(),
                |author| format!("Run for {}, approved by you", author.agent),
            );
            return format!("{ran} · {after} · result not saved: {why}");
        }
        entry.author.as_ref().map_or_else(
            || format!("Stopped by you after {after}"),
            |author| format!("Run for {}, stopped by you after {after}", author.agent),
        )
    });
    let description = match (&entry.author, entry.elapsed_ms) {
        _ if stopped.is_some() => stopped.unwrap_or_default(),
        // An experiment's analysis made from a run of several.
        _ if entry.made_from.is_some() => {
            format!(
                "Made from {}",
                entry.made_from.as_deref().unwrap_or_default()
            )
        }
        (Some(author), Some(ms)) => format!(
            "Run for {}, approved by you · {}",
            author.agent,
            crate::units::duration(ms as i64)
        ),
        (Some(author), None) => format!("Choices changed on {}’s suggestion", author.agent),
        (None, Some(ms)) => format!("Run by you · {}", crate::units::duration(ms as i64)),
        (None, None) => "Choices changed".into(),
    };
    let mut row = view()
        .gap(px(look::GAP_2))
        .child(line(format!("{time} · {description}"), p.muted));
    for change in &entry.changes {
        row = row.child(line(
            format!(
                "{}  {} → {}",
                change.label,
                change.from.as_deref().unwrap_or("Not set"),
                change.to
            ),
            p.muted,
        ));
    }
    row
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::Mutex;

    use nsh_engine::EngineConfig;
    use proptest::prelude::*;
    use proptest::test_runner::TestRunner;
    use sandhill_proto::{
        GuideStepWork, Known, QuickDeBatch, QuickDeMethod, QuickDeSettings, QuickFactor,
        QuickRequest, guide_words,
    };
    use serde_json::json;

    use super::super::run::changed_asks;
    use super::super::samples_page_tests::wide;
    use super::*;
    use crate::quick::differential::{BatchChoice, DeForm};
    use crate::quick::{Inputs, Quick};

    const QUALITY: GuidedStepId = GuidedStepId::Quality;
    const CLUSTERS: GuidedStepId = GuidedStepId::Clusters;

    fn card() -> GuideRunCard {
        serde_json::from_value(json!({
            "request": {"step": QUALITY, "then": [CLUSTERS]},
            "author": {"agent": "Codex", "conversation": "one"},
        }))
        .unwrap()
    }

    const METHODS: [QuickDeMethod; 3] = [
        QuickDeMethod::Deseq2,
        QuickDeMethod::Edger,
        QuickDeMethod::Limma,
    ];
    /// The samples' factors, the first of which the page compares.
    const FACTORS: [&str; 3] = ["group", "donor", "batch"];

    /// Bulk RNA-seq at Find changed genes, whose factors can all be told
    /// apart.
    fn quick() -> Quick {
        let mut quick = wide();
        quick.inputs = Some(Inputs::new());
        quick.de.by_order = true;
        let table = &mut quick.card.tables[0];
        table.gene = Some(Known::found("gene_id".into()));
        let samples = table.samples.as_ref().unwrap().value.clone();
        let factor = |n: usize| {
            let level = |at: usize| ["a", "b"][(at >> n) % 2].to_owned();
            let pairs = samples.iter().enumerate();
            let pairs = pairs.map(|(at, sample)| (sample.clone(), level(at)));
            QuickFactor::from_pairs(FACTORS[n].into(), pairs.collect())
        };
        quick.card.factors.as_mut().unwrap().value = (0..FACTORS.len()).map(factor).collect();
        quick
    }

    /// One change on the page: which choice, and what it becomes.
    fn changes_page(form: &mut DeForm, (choice, to): (usize, usize)) {
        let factor = |to: usize| FACTORS.get(to % 4).map(|name| (*name).to_owned());
        match choice {
            0 => form.method = METHODS[to % 3],
            1 => (form.batch, form.effect) = (BatchChoice::ALL[to % 7], None),
            2 => form.batch_factor = factor(to),
            3 => form.first = factor(to),
            4 => form.second = factor(to),
            // As the project opened again has it.
            _ => *form = quick().de,
        }
    }

    fn batch(choice: usize, factor: usize) -> QuickDeBatch {
        BatchChoice::ALL[choice]
            .request(Some(FACTORS[factor]))
            .unwrap()
    }

    fn settings(requests: &[QuickRequest]) -> &QuickDeSettings {
        let mut found = requests.iter().filter_map(|request| match request {
            QuickRequest::Differential { settings, .. } => Some(settings),
            _ => None,
        });
        found.next().expect("it finds changed genes")
    }

    type Change = (usize, usize);

    /// The page has `before` as the agent asks for `changes`; then `after`
    /// happens on it, one by one.
    fn card_runs(
        wb: &Workbench,
        before: Vec<Change>,
        changes: &GuideChanges,
        after: Vec<Change>,
        ran: &Cell<usize>,
    ) -> Result<(), TestCaseError> {
        let mut quick = quick();
        for change in before {
            changes_page(&mut quick.de, change);
        }
        let asked_on = quick.de.clone();
        wb.quick.set(Some(quick));
        let mut card = card();
        card.request.step = GuidedStepId::Changed;
        card.request.then.clear();
        card.request.changes = changes.clone();
        let mut work = Work::default();
        work.hears_asked(Some(GuideAsked {
            id: "a".into(),
            card: card.clone(),
            asked_ago_ms: 0,
            waits: true,
            changed: None,
        }));
        wb.guide.ai_work.set(work);
        shows(wb);
        let form = |form: &DeForm| serde_json::to_string(form).unwrap();
        for change in std::iter::once(None).chain(after.into_iter().map(Some)) {
            match change {
                Some((6, _)) => wb.update_quick(|q| q.de = asked_on.clone()),
                Some(change) => wb.update_quick(|q| changes_page(&mut q.de, change)),
                None => (),
            }
            shows(wb);
            let waits = wb.guide.ai_work.with(|work| work.waits.clone()).unwrap();
            let mut quick = wb.with_quick(Quick::clone).unwrap();
            let same = form(&quick.de) == form(&asked_on);
            let fits = batches_problem(wb, &card).is_none();
            prop_assert_eq!(can_run(wb, &waits), same && fits);
            if !(same && fits) {
                continue;
            }
            let said: Vec<String> = named(wb, &card).iter().map(says).collect();
            // As the window starts it.
            ai::apply(&mut quick.de, changes);
            let Ok(asks) = changed_asks(&quick) else {
                continue;
            };
            ran.set(ran.get() + 1);
            let runs = settings(&asks.requests);
            let mut expected = Vec::new();
            if changes.method.is_some() {
                expected.push((guide_words::METHOD, runs.method.label()));
            }
            if changes.batch.is_some() {
                expected.push((guide_words::BATCH, runs.batch.label()));
                let factor = runs.batch.factor();
                expected.extend(factor.map(|factor| (guide_words::BATCH_FACTOR, factor)));
            }
            prop_assert_eq!(said.len(), expected.len(), "{:?}", said);
            for (said, (label, value)) in said.iter().zip(expected) {
                let says = said.starts_with(label) && said.ends_with(value);
                prop_assert!(says, "{said} runs with {value}");
            }
            let plans = ai_plans::plans(wb, &card);
            let [GuideStepPlan { work, .. }] = &plans[..] else {
                panic!("one plan");
            };
            let GuideStepWork::Run { run, .. } = work else {
                panic!("a run");
            };
            prop_assert_eq!(&run.requests, &asks.requests);
        }
        Ok(())
    }

    static RAN: Mutex<Option<Result<(), String>>> = Mutex::new(None);

    #[component]
    fn Cards() -> impl IntoElement {
        let wb = Workbench::new("local".into());
        let page = |choices: usize| (0..choices, 0..84usize);
        let cases = (
            prop::collection::vec(page(6), 0..5),
            prop::option::of(0..METHODS.len()),
            prop::option::of((0..BatchChoice::ALL.len(), 0..FACTORS.len())),
            prop::collection::vec(page(7), 0..6),
        );
        let mut runner = TestRunner::new(ProptestConfig::with_source_file(file!()));
        let cards = Cell::new(0);
        let ran = runner.run(&cases, |(before, method, batches, after)| {
            let changes = GuideChanges {
                method: method.map(|method| METHODS[method]),
                batch: batches.map(|(choice, factor)| batch(choice, factor)),
                cores: None,
            };
            untracked(|| card_runs(&wb, before, &changes, after, &cards))
        });
        assert!(cards.get() > 0, "no card could run");
        *RAN.lock().unwrap() = Some(ran.map_err(|err| err.to_string()));
        t("Every card ran")
    }

    /// Whatever the page has as the agent asks, whatever changes on it while
    /// the card waits, and whenever Run is pressed: the card says each
    /// choice the agent named, and the step is asked for with those, from
    /// the window and without one. Once the page has other choices the card
    /// can't run, and it can when they are back.
    #[test]
    fn what_a_card_says_is_what_runs() {
        let config = EngineConfig::new(nsh_testing::windowed_root::<Cards>());
        let mut app = nsh_testing::Headless::start(config).unwrap();
        app.wait_for_within("text:Every card ran", Duration::from_secs(60))
            .unwrap();
        let ran = RAN.lock().unwrap().take();
        ran.expect("it ran").unwrap_or_else(|err| panic!("{err}"));
    }

    /// The waiting card is the background program's: it goes once this
    /// window has answered it, comes back if that did nothing, and another
    /// one starts anew.
    #[test]
    fn a_waiting_card_shows_until_it_is_answered() {
        let asked = |id: &str, changed: Option<&str>| GuideAsked {
            id: id.into(),
            card: card(),
            asked_ago_ms: 5_000,
            waits: true,
            changed: changed.map(Into::into),
        };
        let mut work = Work::default();
        work.hears_asked(Some(asked("a", None)));
        assert!(!work.busy(), "an agent may ask again");
        let since = work.waiting().unwrap().since_ms;
        let shown = Some(Stood {
            holds: GuideHolds::default(),
            forms: Vec::new(),
        });
        work.waits.as_mut().unwrap().shown = shown.clone();
        work.waits.as_mut().unwrap().answered = true;
        assert!(work.waiting().is_none());
        work.hears_asked(Some(asked("a", Some("the cutoffs changed"))));
        assert!(work.waiting().is_none(), "its answer says more");
        let waits = work.waits.as_mut().unwrap();
        assert_eq!((waits.since_ms, &waits.shown), (since, &shown));
        waits.answered = false;
        assert!(work.waiting().is_some());
        work.waits.as_mut().unwrap().answered = true;
        work.hears_asked(Some(asked("b", None)));
        let next = work.waiting().unwrap();
        assert_eq!(next.shown, None);
        work.hears_asked(None);
        assert!(work.waiting().is_none());
    }

    /// The approved card's next step is asked for once and started once,
    /// whatever comes first, and left alone when it isn't this window's.
    #[test]
    fn an_approved_step_is_taken_once() {
        let (quality, clusters) = (QUALITY, CLUSTERS);
        let card = |runs, waits: &[GuidedStepId]| GuideApproved {
            id: "a".into(),
            card: card(),
            changes: Vec::new(),
            runs,
            waits: waits.to_vec(),
            settled: false,
            forms: Vec::new(),
            chosen: 1,
        };
        let mut work = Work::default();
        work.hears(Some(card(Some(quality), &[clusters])));
        assert!(work.busy() && work.next().is_none(), "a step runs");
        work.hears(Some(card(None, &[clusters])));
        assert_eq!(work.next(), Some(("a".into(), clusters)));
        work.takes = Takes::Asks;
        work.hears(Some(card(None, &[clusters])));
        assert!(work.next().is_none(), "it has asked");
        work.takes = Takes::Starts(clusters);
        work.hears(Some(card(None, &[clusters])));
        assert!(work.starts(clusters).is_some() && work.starts(quality).is_none());
        // It began: a later run of the step by hand isn't the agent's.
        work.hears(Some(card(Some(clusters), &[])));
        assert!(work.starts(clusters).is_none() && work.busy());
        work.hears(Some(card(None, &[GuidedStepId::Markers])));
        assert!(work.starts(clusters).is_none() && work.next().is_some());
        work.takes = Takes::Leaves;
        assert!(work.next().is_none(), "another window's");
        work.hears(Some(card(None, &[clusters])));
        assert!(work.next().is_some(), "that window let it go");
    }
}
