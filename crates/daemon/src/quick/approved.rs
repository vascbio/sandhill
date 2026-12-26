//! The steps of an agent's card once the analyst pressed Run on it, and
//! what the agent is told of them (`docs/design/done/guide-background-plan.md`,
//! section 7). The daemon keeps this on the disk, so it outlives the window
//! that the card was in, the agent's wait and the daemon itself. Nothing
//! here starts a step: a window does, one at a time, or with none there the
//! daemon, where Run settled what the step asks for (`server/approvals.rs`,
//! `server/alone.rs`).

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use sandhill_proto::{
    GuideApproved, GuideAuthor, GuideCardWaits, GuideChangeRow, GuideHolds, GuideNotBegun,
    GuideRunCard, GuideStepForm, GuideStepPlan, GuidedAnalysis, GuidedKind, GuidedStepId,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::asked::Asked;
use super::not_begun::NotBegun;
use super::step_result;
use crate::files::write_atomic;

const VERSION: u32 = 1;
const FILE: &str = "card-";

/// Who says Run on a card.
pub const ANALYST: &str = "the analyst";
/// What the agent is told of a step that was stopped, or whose R or Python
/// ended.
pub const STOPPED: &str = "The analyst stopped the step.";
pub const SESSION_ENDED: &str = "The Guide’s session ended before the step finished.";
/// And of one that a window ran, when that window or the daemon went.
pub(crate) const CLOSED: &str =
    "The analysis was closed before the step ended. guide_state says what came of it.";

/// The projects of the cards in `dir`, approved and waiting.
pub(crate) fn projects(dir: &Path) -> Vec<String> {
    let approved = Approved::read_all(dir).into_iter().map(|card| card.project);
    let asked = Asked::read_all(dir).into_iter().map(|card| card.project);
    approved.chain(asked).collect()
}

/// The files in `dir` of the cards whose names begin with `kind`.
pub(crate) fn files(dir: &Path, kind: &'static str) -> impl Iterator<Item = PathBuf> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    files.map(|entry| entry.path()).filter(move |path| {
        let name = path.file_name().and_then(|name| name.to_str());
        name.is_some_and(|name| name.starts_with(kind) && name.ends_with(".json"))
    })
}

/// What the agent is told of a step that finished.
pub fn finished(analysis: &GuidedAnalysis, id: GuidedStepId) -> Option<Value> {
    let step = step_result::step(analysis, id)?;
    Some(json!({"step": id, "summary": step.sentence, "checks": analysis.checks_of(step)}))
}

/// What the agent is told once its request is over: every step it listed
/// has finished, or `problem` says why the last one didn't.
pub fn over(card: &GuideRunCard, steps: &[Value], problem: Option<&str>) -> Value {
    json!({
        "status": if problem.is_some() { "stopped" } else { "completed" },
        "asked_for": card.request.step, "approved_by": ANALYST,
        "steps": steps, "problem": problem,
    })
}

/// What the steps of a card were approved with: what those ask for that
/// begin without a window too, and what every one's page showed.
#[derive(Default)]
pub(crate) struct Chosen {
    pub plans: Vec<GuideStepPlan>,
    pub forms: Vec<GuideStepForm>,
}

/// An approved card on the disk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Approved {
    version: u32,
    pub id: String,
    pub project: String,
    /// The analysis's own (`super::number`); an older Sandhill's card has
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    kind: GuidedKind,
    card: GuideRunCard,
    changes: Vec<GuideChangeRow>,
    /// The number that the agent's call waits with, until it is told
    /// something.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    request: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    runs: Option<Running>,
    waits: Vec<GuidedStepId>,
    /// What the steps ask for that begin without a window too, made as Run
    /// was pressed (`GuideStepPlan`). Kept as it came: one that this version
    /// can't read waits for a window.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    plans: Vec<Value>,
    /// The choices on their pages then, or as a window said them since, and
    /// how often one has.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    forms: Vec<GuideStepForm>,
    #[serde(default)]
    chosen: u32,
    /// What the Guide held then.
    #[serde(default)]
    holds: GuideHolds,
    /// What the finished steps gave that the agent hasn't been told.
    #[serde(default)]
    results: Vec<Value>,
    /// How often the agent has been told something.
    #[serde(default)]
    told: u32,
    /// What it is to be told, until it has reached it or its conversation.
    #[serde(default)]
    pub tells: Vec<Tell>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Running {
    step: GuidedStepId,
    by: By,
}

/// What a step runs as.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum By {
    /// A run that the daemon carries (`step_run`).
    Run(String),
    /// A job of its own: Immunofluorescence's.
    Job(Job),
    /// The requests of the window that took it, which it didn't outlive:
    /// what a daemon before phase 4 of the plan wrote down.
    Window,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Job {
    /// `None` until it has started.
    pub terminal: Option<String>,
    #[serde(default)]
    pub log: PathBuf,
    /// How many runs the step's History had before it: a job adds its line
    /// only when it ends well.
    #[serde(default)]
    pub before: usize,
    /// The analyst stopped it.
    #[serde(default)]
    pub stopped: bool,
}

/// One answer for the agent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Tell {
    /// Names it on the disk: kept twice, it is there once.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<u64>,
    pub result: Value,
}

impl Approved {
    /// Of the waiting card `asked`, with Run on it: one Run, one card, so
    /// it keeps the id. `changes` is what it changes on its first step's
    /// page, in the window that Run was pressed in.
    pub fn new(asked: &Asked, changes: Vec<GuideChangeRow>, chosen: Chosen) -> Self {
        let mut waits = vec![asked.card.request.step];
        waits.extend(&asked.card.request.then);
        let mut card = Self {
            version: VERSION,
            id: asked.id.clone(),
            project: asked.project.clone(),
            number: asked.number.clone(),
            kind: asked.kind,
            card: asked.card.clone(),
            changes,
            request: asked.request,
            runs: None,
            plans: Vec::new(),
            forms: Vec::new(),
            chosen: 0,
            holds: GuideHolds::default(),
            waits,
            results: Vec::new(),
            told: 0,
            tells: Vec::new(),
        };
        card.choose(chosen, asked.holds.clone());
        card
    }

    /// The steps left go on with `chosen`, made while the Guide held
    /// `holds`: how often they have been said now.
    pub fn choose(&mut self, chosen: Chosen, holds: GuideHolds) -> u32 {
        let left = |step| self.waits.contains(&step);
        let plans = chosen.plans.iter().filter(|plan| left(plan.step));
        let plans = plans.filter_map(|plan| serde_json::to_value(plan).ok());
        self.plans = plans.collect();
        // The step that runs keeps its own.
        let forms = chosen.forms.into_iter().filter(|form| left(form.step));
        let forms: Vec<_> = forms.collect();
        self.forms.retain(|form| !left(form.step));
        self.forms.extend(forms);
        self.holds = holds;
        self.chosen += 1;
        self.chosen
    }

    /// Those in `dir` that an earlier daemon left. No agent waits with a
    /// call that the earlier one had.
    pub fn read_all(dir: &Path) -> Vec<Self> {
        files(dir, FILE)
            .filter_map(|path| match Self::read(&path) {
                Ok(card) => Some(card),
                Err(err) => {
                    tracing::warn!("cannot go on with {}: {err:#}", path.display());
                    None
                }
            })
            .collect()
    }

    fn read(path: &Path) -> Result<Self> {
        let mut card: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        if card.version != VERSION {
            bail!("it is from another version of Sandhill");
        }
        card.request = None;
        for tell in &mut card.tells {
            tell.request = None;
        }
        Ok(card)
    }

    fn file(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{FILE}{}.json", self.id))
    }

    /// Writes it down, or takes it away once it is over.
    pub fn save(&self, dir: &Path) -> Result<()> {
        let file = self.file(dir);
        if !self.over() {
            std::fs::create_dir_all(dir)?;
            return write_atomic(&file, &serde_json::to_vec(self)?);
        }
        match std::fs::remove_file(&file) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err.into()),
            _ => Ok(()),
        }
    }

    /// Nothing of it runs or waits.
    pub fn ran_out(&self) -> bool {
        self.runs.is_none() && self.waits.is_empty()
    }

    /// Every step has ended, and the agent knows.
    pub fn over(&self) -> bool {
        self.ran_out() && self.tells.is_empty()
    }

    pub fn state(&self) -> GuideApproved {
        let runs = self.runs.as_ref().map(|running| running.step);
        let left =
            |form: &&GuideStepForm| runs == Some(form.step) || self.waits.contains(&form.step);
        GuideApproved {
            id: self.id.clone(),
            card: self.card.clone(),
            changes: self.changes.clone(),
            runs,
            waits: self.waits.clone(),
            settled: self.plan().is_some(),
            forms: self.forms.iter().filter(left).cloned().collect(),
            chosen: self.chosen,
        }
    }

    /// `step` as the card's Guide names it.
    pub fn name(&self, step: GuidedStepId) -> &'static str {
        step.label_in(self.kind)
    }

    pub fn author(&self) -> &GuideAuthor {
        &self.card.author
    }

    /// The step that a window can start now.
    pub fn next(&self) -> Option<GuidedStepId> {
        self.state().next()
    }

    /// What the next step asks for, when it needs no window.
    pub fn plan(&self) -> Option<GuideStepPlan> {
        let next = (self.waits.first().copied()).filter(|_| self.runs.is_none())?;
        let read = |plan: &Value| serde_json::from_value::<GuideStepPlan>(plan.clone()).ok();
        let mut plans = self.plans.iter().filter_map(read);
        plans.find(|plan| plan.step == next)
    }

    /// What it is outside its project, closed as that is: its next step
    /// waits for a window.
    pub fn waiting_outside(&self) -> Option<GuideCardWaits> {
        let step = self.next().filter(|_| self.plan().is_none())?;
        Some(GuideCardWaits {
            id: self.id.clone(),
            guide: self.kind,
            author: self.author().clone(),
            step,
            approved: true,
            shown: false,
        })
    }

    /// The steps that are left wait for a window, whose form says what they
    /// ask for now.
    pub fn waits_for_a_window(&mut self) {
        self.plans.clear();
    }

    /// Whether the Guide's choices are others in `now` than at Run.
    pub fn other_choices(&self, now: &GuideHolds) -> bool {
        self.holds.other_choices(now)
    }

    /// Whether `step` is what Run on the card started.
    pub fn is_first(&self, step: GuidedStepId) -> bool {
        self.card.request.step == step
    }

    /// The changes that the card said, if they are `step`'s.
    pub fn changes_of(&self, step: GuidedStepId) -> Vec<GuideChangeRow> {
        if self.is_first(step) {
            self.changes.clone()
        } else {
            Vec::new()
        }
    }

    pub fn by(&self) -> Option<&By> {
        self.runs.as_ref().map(|running| &running.by)
    }

    pub fn job(&mut self) -> Option<&mut Job> {
        match &mut self.runs.as_mut()?.by {
            By::Job(job) => Some(job),
            By::Run(_) | By::Window => None,
        }
    }

    /// Its next step begins.
    pub fn begins(&mut self, by: By) {
        if let Some(step) = self.next() {
            self.waits.remove(0);
            self.runs = Some(Running { step, by });
        }
    }

    /// The step didn't begin after all: it waits again.
    pub fn put_back(&mut self) {
        if let Some(running) = self.runs.take() {
            self.waits.insert(0, running.step);
        }
    }

    /// What the page of `step` says once the project is open: that it
    /// couldn't begin, for `why`.
    pub fn not_begun(&self, step: GuidedStepId, why: &str) -> NotBegun {
        let told = GuideNotBegun {
            id: self.id.clone(),
            step,
            agent: self.author().agent.clone(),
            why: why.to_owned(),
            form: self.forms.iter().find(|form| form.step == step).cloned(),
            holds: self.holds.clone(),
        };
        NotBegun::new(self.project.clone(), self.number.clone(), told)
    }

    /// The step that ran, or was to run next, ended: with what it gave, or
    /// with why it didn't finish, and then the steps after it don't run.
    pub fn ended(&mut self, how: std::result::Result<Value, String>) {
        self.runs = None;
        let problem = match how {
            Ok(result) => {
                self.results.push(result);
                if !self.waits.is_empty() {
                    return;
                }
                None
            }
            Err(why) => {
                self.waits.clear();
                Some(why)
            }
        };
        let steps = std::mem::take(&mut self.results);
        self.tell(over(&self.card, &steps, problem.as_deref()));
    }

    /// No window has the project open. Unless its next step needs none,
    /// nothing of it runs next: the agent is told what there is to tell,
    /// once.
    pub fn unattended(&mut self) {
        let waits = self.next().is_some() && self.plan().is_none();
        if !waits || self.told > 0 && self.results.is_empty() {
            return;
        }
        let names: Vec<_> = self.waits.iter().map(|id| self.name(*id)).collect();
        let (last, first) = names.split_last().expect("a step waits");
        let names = match first {
            [] => last.to_string(),
            first => format!("{} and {last}", first.join(", ")),
        };
        let steps = std::mem::take(&mut self.results);
        self.tell(json!({
            "status": "waiting", "asked_for": self.card.request.step, "approved_by": ANALYST,
            "steps": steps, "waiting": self.waits,
            "problem": format!(
                "The analyst closed the project. Still to run: {names}, once it is open again. \
                 Sandhill then sends what came of that with the analyst’s next message."
            ),
        }));
    }

    fn tell(&mut self, result: Value) {
        self.tells.push(Tell {
            name: format!("{:014}-{}-{}", crate::journal::now_ms(), self.id, self.told),
            request: self.request.take(),
            result,
        });
        self.told += 1;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use proptest::prelude::*;
    use sandhill_proto::{GuideRunRequest, GuideStepWork, GuidedStepId::*};

    use super::*;

    const STEPS: [GuidedStepId; 5] = [Quality, Normalise, Clusters, Markers, Compare];

    fn card(from: usize, length: usize) -> GuideRunCard {
        GuideRunCard {
            request: GuideRunRequest {
                step: STEPS[from],
                changes: Default::default(),
                then: STEPS[from + 1..].iter().copied().take(length).collect(),
            },
            author: GuideAuthor {
                agent: "Codex".into(),
                conversation: "one".into(),
                model: None,
            },
        }
    }

    /// A plan for each step that `alone` has.
    fn plans(alone: [bool; STEPS.len()]) -> Vec<GuideStepPlan> {
        let steps = STEPS.into_iter().zip(alone);
        let steps = steps.filter_map(|(step, alone)| alone.then_some(step));
        let plan = |step| GuideStepPlan {
            step,
            work: GuideStepWork::Run {
                kernel: None,
                run: Box::default(),
            },
        };
        steps.map(plan).collect()
    }

    fn approved(from: usize, length: usize) -> Approved {
        planned(from, length, [false; STEPS.len()])
    }

    fn planned(from: usize, length: usize, alone: [bool; STEPS.len()]) -> Approved {
        let mut asked = Asked::new(
            "/data/PBMC".into(),
            None,
            GuidedKind::SingleCell,
            card(from, length),
            Default::default(),
        );
        asked.request = Some(7);
        let chosen = Chosen {
            plans: plans(alone),
            forms: Vec::new(),
        };
        Approved::new(&asked, Vec::new(), chosen)
    }

    #[test]
    fn a_plan_that_a_newer_sandhill_made_waits_for_a_window() {
        let mut card = planned(0, 1, [true; STEPS.len()]);
        // Only of the card's own steps.
        assert_eq!(card.plans.len(), 2);
        assert_eq!(card.plan().map(|plan| plan.step), Some(STEPS[0]));
        card.unattended();
        assert!(card.tells.is_empty(), "it goes on");
        card.plans[0]["work"] = json!({"kind": "telepathy"});
        assert_eq!(card.plan(), None);
        card.unattended();
        assert_eq!(card.tells[0].result["status"], "waiting");
    }

    #[test]
    fn a_step_that_waits_is_told_once_and_then_has_an_answer_of_its_own() {
        let mut card = approved(0, 2);
        card.begins(By::Run("a".into()));
        card.unattended();
        assert!(card.tells.is_empty(), "a step runs");
        card.ended(Ok(json!({"step": "quality"})));
        assert!(card.tells.is_empty(), "a window may go on");
        card.unattended();
        card.unattended();
        let [told] = &card.tells[..] else {
            panic!("told once: {:?}", card.tells)
        };
        assert_eq!(told.request, Some(7));
        assert_eq!(told.result["status"], "waiting");
        assert_eq!(told.result["steps"], json!([{"step": "quality"}]));
        assert_eq!(told.result["waiting"], json!(["normalise", "clusters"]));
        let problem = told.result["problem"].as_str().unwrap();
        assert!(problem.contains(" and "), "{problem}");
        card.tells.clear();
        card.begins(By::Run("b".into()));
        card.ended(Ok(json!({"step": "normalise"})));
        card.begins(By::Run("c".into()));
        card.ended(Err(STOPPED.into()));
        let told = card.tells.remove(0);
        assert_eq!(told.request, None);
        assert_eq!(told.result["status"], "stopped");
        assert_eq!(told.result["asked_for"], "quality");
        assert_eq!(told.result["steps"], json!([{"step": "normalise"}]));
        assert_eq!(told.result["problem"], STOPPED);
        assert!(card.over());
    }

    #[test]
    fn a_new_daemon_goes_on_with_the_card_but_no_agent_waits_with_the_old_number() {
        let dir = tempfile::tempdir().unwrap();
        let mut card = approved(0, 1);
        card.begins(By::Job(Job::default()));
        card.save(dir.path()).unwrap();
        std::fs::write(dir.path().join("card-broken.json"), "{").unwrap();
        std::fs::create_dir(dir.path().join("run")).unwrap();
        let [mut left] = Approved::read_all(dir.path()).try_into().unwrap();
        assert_eq!((left.request, &left.runs), (None, &card.runs));
        left.ended(Err("no".into()));
        left.tells.clear();
        left.save(dir.path()).unwrap();
        assert!(Approved::read_all(dir.path()).is_empty());
        left.save(dir.path()).unwrap();
    }

    #[derive(Clone, Copy, Debug)]
    enum Happens {
        /// A window opens the project, or the last one closes it.
        Opens,
        Closes,
        /// The window that is there starts the next step, and without one
        /// the daemon, if the step has a plan.
        Starts,
        /// The daemon found that it needs a window after all.
        NeedsWindow,
        /// The step doesn't begin after all.
        PutBack,
        Ends(bool),
        /// What is to be told arrives.
        Told,
        /// The daemon ends and another goes on from the disk; `true`: what
        /// was to be told had arrived, but that wasn't written down.
        Restarts(bool),
    }

    fn happens() -> impl Strategy<Value = Happens> {
        prop_oneof![
            2 => Just(Happens::Opens),
            2 => Just(Happens::Closes),
            6 => Just(Happens::Starts),
            1 => Just(Happens::PutBack),
            1 => Just(Happens::NeedsWindow),
            5 => prop::bool::weighted(0.85).prop_map(Happens::Ends),
            3 => Just(Happens::Told),
            1 => any::<bool>().prop_map(Happens::Restarts),
        ]
    }

    proptest! {
        /// Whenever the project closes and opens and wherever the daemon
        /// ends: the steps run in the card's order, what came of each is in
        /// exactly one answer, the agent's call is answered once at most,
        /// and in the end the agent knows of every step. It hears that some
        /// wait only while the next one needs a window.
        #[test]
        fn what_came_of_each_step_is_told_once(
            from in 0..STEPS.len(),
            length in 0..STEPS.len(),
            alone in prop::array::uniform5(any::<bool>()),
            events in prop::collection::vec(happens(), 0..40),
        ) {
            let dir = tempfile::tempdir().unwrap();
            let mut card = planned(from, length, alone);
            let mut alone: Vec<_> = plans(alone).iter().map(|plan| plan.step).collect();
            card.save(dir.path()).unwrap();
            let listed: Vec<_> =
                std::iter::once(card.card.request.step).chain(card.card.request.then.clone()).collect();
            let mut open = true;
            let (mut ran, mut failed) = (Vec::new(), false);
            // By name, as they are kept in the conversation's folder.
            let mut told = std::collections::BTreeMap::<String, Tell>::new();
            // At the end the project is open, and every step ends well.
            let last = [Happens::Opens, Happens::Starts, Happens::Ends(true), Happens::Told];
            for event in events.into_iter().chain(last.into_iter().cycle().take(4 * 6)) {
                match event {
                    Happens::Opens => open = true,
                    Happens::Closes => open = false,
                    Happens::Starts if open => card.begins(By::Run("run".into())),
                    Happens::Starts => {
                        let plan = card.plan().map(|plan| plan.step);
                        prop_assert_eq!(plan, card.next().filter(|next| alone.contains(next)));
                        if plan.is_some() {
                            card.begins(By::Run("run".into()));
                        }
                    }
                    Happens::NeedsWindow => {
                        alone.clear();
                        card.waits_for_a_window();
                    }
                    Happens::PutBack => card.put_back(),
                    Happens::Ends(well) => {
                        if let Some(running) = card.runs.clone() {
                            if well {
                                ran.push(running.step);
                                card.ended(Ok(json!({"step": running.step})));
                            } else {
                                failed = true;
                                card.ended(Err("Error in R".into()));
                            }
                        }
                    }
                    Happens::Told => {
                        for tell in card.tells.drain(..) {
                            told.insert(tell.name.clone(), tell);
                        }
                    }
                    Happens::Restarts(arrived) => {
                        if arrived {
                            for tell in &card.tells {
                                told.insert(tell.name.clone(), tell.clone());
                            }
                        }
                        card = match Approved::read_all(dir.path()).pop() {
                            Some(card) => card,
                            None => break,
                        };
                    }
                }
                if !open {
                    let before = card.tells.len();
                    card.unattended();
                    let next = card.next().filter(|next| !alone.contains(next));
                    prop_assert!(next.is_some() || card.tells.len() == before);
                }
                card.save(dir.path()).unwrap();
                prop_assert!(listed.starts_with(&ran));
            }
            prop_assert!(card.over());
            prop_assert!(Approved::read_all(dir.path()).is_empty());
            prop_assert_eq!(failed || ran.len() == listed.len(), true);
            let said: Vec<GuidedStepId> = told
                .values()
                .flat_map(|tell| tell.result["steps"].as_array().unwrap().clone())
                .map(|step| serde_json::from_value(step["step"].clone()).unwrap())
                .collect();
            let ran: BTreeSet<_> = ran.into_iter().map(|id| id.label()).collect();
            prop_assert_eq!(said.len(), ran.len());
            prop_assert_eq!(said.into_iter().map(|id| id.label()).collect::<BTreeSet<_>>(), ran);
            let ends = |status: &str| told.values().filter(|t| t.result["status"] == status).count();
            prop_assert_eq!(ends("completed") + ends("stopped"), 1);
            prop_assert_eq!(ends("stopped") == 1, failed);
            prop_assert!(told.values().filter(|tell| tell.request.is_some()).count() <= 1);
        }
    }
}
