//! The run requests of an agent, from the card to the answer, with no
//! window, R or daemon in them (`docs/design/ai-guide-plan.md`, B1), so
//! that the rules can be tested over every order of asks, clicks, stops
//! and closed windows:
//!
//! - a step starts only from Run on the card that lists it;
//! - a request is answered once;
//! - one card or run at a time.

use sandhill_proto::{
    ChipSpikeIn, GuideChangeRow, GuideRunCard, GuidedAnalysis, GuidedInputRole, GuidedStatus,
    GuidedStepId,
};
use serde_json::Value;

/// What the Guide held when a request came. Anything else at Run, and the
/// card says that the Guide changed since.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Revision {
    steps: Vec<(GuidedStepId, GuidedStatus, Option<i64>)>,
    /// The count tables, and single-cell's matrices, by their fingerprints:
    /// peaks found again leave the steps as they were when none had run on
    /// the old ones.
    counts: Vec<(String, String)>,
    /// Find the Peaks Again by Sample Size takes the spike-in away as it
    /// starts, hours before the new counts.
    spike_in: ChipSpikeIn,
    /// RT-qPCR, Western blot and Immunofluorescence count every change of
    /// a well, a band, a line or a field, which leave the steps' states as
    /// they were.
    saves: [Option<u64>; 3],
}

impl Revision {
    pub fn of(analysis: &GuidedAnalysis) -> Self {
        Self {
            steps: analysis
                .steps
                .iter()
                .map(|step| {
                    // A stopped run changed no results of its own.
                    let mut ran = step.history.iter().rev();
                    let ran = ran.find(|entry| entry.stopped_ms.is_none());
                    let ran = ran.map(|entry| entry.at_ms);
                    (step.id, step.status, ran)
                })
                .collect(),
            counts: analysis
                .inputs
                .iter()
                .filter(|input| input.role.is_counts() || input.role == GuidedInputRole::CellRanger)
                .map(|input| (input.file.clone(), input.sha256.clone()))
                .collect(),
            spike_in: analysis
                .chip()
                .map(|chip| chip.spike_in)
                .unwrap_or_default(),
            saves: [
                analysis.qpcr.as_ref().map(|part| part.revision),
                analysis.blots.as_ref().map(|part| part.revision),
                analysis.imaging.as_ref().map(|part| part.revision),
            ],
        }
    }
}

/// A request waiting as a card, with what the Guide held when it came.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Run {
    pub id: u64,
    pub project: String,
    pub card: GuideRunCard,
    pub queued_ms: i64,
    pub rows: Vec<GuideChangeRow>,
    pub revision: Revision,
}

/// An approved request: the step it is at, and what is left of it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Active {
    pub run: Run,
    pub step: GuidedStepId,
    remaining: Vec<GuidedStepId>,
    pub results: Vec<Value>,
}

/// What follows a finished step of an approved request.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Next {
    /// The next step the card listed.
    Start(GuidedStepId),
    /// The request is over: its answer goes to the agent.
    Answer(Box<Active>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Requests {
    pending: Option<Run>,
    active: Option<Active>,
}

impl Requests {
    pub fn pending(&self) -> Option<&Run> {
        self.pending.as_ref()
    }

    pub fn active(&self) -> Option<&Active> {
        self.active.as_ref()
    }

    /// A card is up or an approved request is running.
    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.active.is_some()
    }

    /// Puts a request up as the card. `false` while there is another: the
    /// caller refuses this one, and the card that is up stays.
    #[must_use]
    pub fn ask(&mut self, run: Run) -> bool {
        if self.busy() {
            return false;
        }
        self.pending = Some(run);
        true
    }

    fn take(&mut self, id: u64) -> Option<Run> {
        self.pending.take_if(|run| run.id == id)
    }

    /// Don't Run: the card goes, and its request is to be answered.
    pub fn decline(&mut self, id: u64) -> Option<Run> {
        self.take(id)
    }

    /// Run in a Guide whose approved cards the background program keeps:
    /// the card goes there.
    pub fn hand_over(&mut self, id: u64) -> Option<Run> {
        self.take(id)
    }

    /// Run: the card goes, and its first step is to start.
    pub fn accept(&mut self, id: u64) -> Option<GuidedStepId> {
        let run = self.take(id)?;
        let step = run.card.request.step;
        self.active = Some(Active {
            step,
            remaining: run.card.request.then.clone(),
            results: Vec::new(),
            run,
        });
        Some(step)
    }

    /// `step` finished with `result`. `None` when it was the analyst's own
    /// run, not the request's.
    pub fn finished(&mut self, step: GuidedStepId, result: Option<Value>) -> Option<Next> {
        let mut active = self.active.take_if(|active| active.step == step)?;
        active.results.extend(result);
        if active.remaining.is_empty() {
            return Some(Next::Answer(Box::new(active)));
        }
        active.step = active.remaining.remove(0);
        let next = active.step;
        self.active = Some(active);
        Some(Next::Start(next))
    }

    /// The analysis closes: the request that was open, whether it was
    /// approved, and what its finished steps gave.
    pub fn close(self) -> Option<(Run, bool, Vec<Value>)> {
        let approved = self.active.map(|active| (active.run, true, active.results));
        approved.or_else(|| self.pending.map(|run| (run, false, Vec::new())))
    }

    /// `step` failed or was stopped: the rest of the request doesn't run,
    /// and it is to be answered.
    pub fn failed(&mut self, step: GuidedStepId) -> Option<Active> {
        self.active.take_if(|active| active.step == step)
    }
}

/// Codex's request for `step`, for the tests.
#[cfg(test)]
pub(super) fn request(id: u64, step: GuidedStepId, then: Vec<GuidedStepId>) -> Run {
    Run {
        id,
        project: "/analysis".into(),
        card: GuideRunCard {
            request: sandhill_proto::GuideRunRequest {
                step,
                changes: Default::default(),
                then,
            },
            author: sandhill_proto::GuideAuthor {
                agent: "Codex".into(),
                conversation: "one".into(),
                model: None,
            },
        },
        queued_ms: 0,
        rows: Vec::new(),
        revision: Revision::default(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use proptest::prelude::*;
    use sandhill_proto::GuidedKind;

    use super::*;

    #[derive(Clone, Debug)]
    enum Op {
        /// An agent asks for the steps from `from`, `length` more after it.
        Ask { from: usize, length: usize },
        /// Run or Don't Run on the request asked `back` requests ago: also
        /// one already answered, or refused.
        Click { back: usize, run: bool },
        /// A step ends, the request's own or one the analyst ran.
        Ends { step: usize, well: bool },
        /// The analysis closes: its state goes, and what was open is
        /// answered.
        Close,
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            3 => (0..5usize, 0..5usize).prop_map(|(from, length)| Op::Ask { from, length }),
            4 => (0..3usize, any::<bool>()).prop_map(|(back, run)| Op::Click { back, run }),
            6 => (0..5usize, prop::bool::weighted(0.8)).prop_map(|(step, well)| Op::Ends { step, well }),
            1 => Just(Op::Close),
        ]
    }

    /// An analysis of this Guide; a histone mark's has no Motifs, and
    /// single-cell's is in Python with `mark`, with a step more than in R.
    fn analysis(kind: GuidedKind, mark: bool) -> GuidedAnalysis {
        let chip = serde_json::json!({
            "method": "cut-run", "spike_in": "e-coli",
            "target": if mark { "broad-mark" } else { "factor" },
        });
        serde_json::from_value(serde_json::json!({
            "version": 1, "kind": kind, "name": "one", "steps": [],
            "language": if mark && kind == GuidedKind::SingleCell { "python" } else { "r" },
            "inputs": [{"role": "counts", "file": "counts.tsv", "sha256": "a", "source": ""}],
            "reads": {
                "selection": {"organism": "human", "samples": [], "sample_sheet": null},
                "reference": null, "tools": [],
                "atac": {"assignments": [], "chip": (kind == GuidedKind::ChipCut).then_some(chip)},
            },
        }))
        .unwrap()
    }

    /// A card waiting while the peaks are found again: the steps after
    /// them had not run, so only the counts or the spike-in tell.
    #[test]
    fn peaks_found_again_change_the_revision() {
        let old = analysis(GuidedKind::ChipCut, false);
        assert_eq!(Revision::of(&old), Revision::of(&old.clone()));
        let mut by_size = old.clone();
        let atac = by_size.reads.as_mut().unwrap().atac.as_mut().unwrap();
        atac.chip.as_mut().unwrap().spike_in = ChipSpikeIn::None;
        assert_ne!(Revision::of(&old), Revision::of(&by_size));
        let mut counted = old.clone();
        counted.inputs[0].sha256 = "b".into();
        assert_ne!(Revision::of(&old), Revision::of(&counted));
        // Single-cell's matrices, when the cells are counted again.
        let mut cells = analysis(GuidedKind::SingleCell, false);
        cells.inputs[0].role = GuidedInputRole::CellRanger;
        let mut again = cells.clone();
        again.inputs[0].sha256 = "b".into();
        assert_ne!(Revision::of(&cells), Revision::of(&again));
    }

    /// A well left out, a band moved, a line set or a field left out saves
    /// the record and can leave every step as it was: the waiting card must
    /// not run on what it wasn't asked for.
    #[test]
    fn a_change_on_a_plate_a_blot_or_an_image_changes_the_revision() {
        for (part, kind, saved) in [
            (
                "qpcr",
                GuidedKind::Rtqpcr,
                serde_json::json!({"revision": 4, "sources": [], "plates": []}),
            ),
            (
                "blots",
                GuidedKind::WesternBlot,
                serde_json::json!({"revision": 4, "sources": [], "pictures": []}),
            ),
            (
                "imaging",
                GuidedKind::Immunofluorescence,
                serde_json::to_value(sandhill_proto::GuidedImaging {
                    revision: 4,
                    ..Default::default()
                })
                .unwrap(),
            ),
        ] {
            let read = |revision: u64| -> GuidedAnalysis {
                let mut part_saved = saved.clone();
                part_saved["revision"] = revision.into();
                let mut record = serde_json::json!({
                    "version": 1, "kind": kind, "name": "one", "steps": [], "inputs": [],
                });
                record[part] = part_saved;
                serde_json::from_value(record).unwrap()
            };
            assert_eq!(Revision::of(&read(4)), Revision::of(&read(4)));
            assert_ne!(Revision::of(&read(4)), Revision::of(&read(5)), "{part}");
        }
    }

    proptest! {
        /// Over every order of asks, clicks, ended steps and closed
        /// windows, in each Guide an agent can work: nothing starts
        /// without Run on its own card, only the steps the card lists
        /// start and in that order, and every request is answered once.
        #[test]
        fn nothing_runs_without_run_and_everything_is_answered_once(
            kind in prop::sample::select(vec![
                GuidedKind::BulkRnaseq, GuidedKind::BulkAtacseq, GuidedKind::ChipCut,
                GuidedKind::Rtqpcr, GuidedKind::WesternBlot, GuidedKind::Immunofluorescence,
                GuidedKind::SingleCell,
            ]),
            mark in any::<bool>(),
            ops in prop::collection::vec(op(), 0..60),
        ) {
            let steps = analysis(kind, mark).agent_steps();
            let mut requests = Requests::default();
            let mut last = 0_u64;
            let mut listed = BTreeMap::<u64, Vec<GuidedStepId>>::new();
            let mut approved = BTreeSet::new();
            let mut started = BTreeMap::<u64, Vec<GuidedStepId>>::new();
            let mut answered = BTreeSet::new();
            for op in ops {
                let card = requests.pending().map(|run| run.id);
                let running = requests.active().map(|active| (active.run.id, active.step));
                prop_assert!(card.is_none() || running.is_none());
                match op {
                    Op::Ask { from, length } => {
                        last += 1;
                        let from = from % steps.len();
                        let then: Vec<_> =
                            steps[from + 1..].iter().copied().take(length).collect();
                        listed.insert(
                            last,
                            std::iter::once(steps[from]).chain(then.iter().copied()).collect(),
                        );
                        let taken = requests.ask(request(last, steps[from], then));
                        prop_assert_eq!(taken, card.is_none() && running.is_none());
                        if taken {
                            prop_assert_eq!(requests.pending().map(|run| run.id), Some(last));
                        } else {
                            // Refused at once, which is its answer; the
                            // card or run that is there stays.
                            prop_assert!(answered.insert(last));
                            prop_assert_eq!(requests.pending().map(|run| run.id), card);
                        }
                    }
                    Op::Click { back, run } => {
                        let id = last.saturating_sub(back as u64);
                        if run {
                            let start = requests.accept(id);
                            prop_assert_eq!(start.is_some(), card == Some(id) && id > 0);
                            if let Some(step) = start {
                                prop_assert!(approved.insert(id));
                                started.entry(id).or_default().push(step);
                            }
                        } else {
                            let gone = requests.decline(id);
                            prop_assert_eq!(gone.is_some(), card == Some(id) && id > 0);
                            if gone.is_some() {
                                prop_assert!(answered.insert(id));
                            }
                        }
                    }
                    Op::Ends { step, well } => {
                        let step = steps[step % steps.len()];
                        let mine = running.filter(|(_, at)| *at == step);
                        let over = if well {
                            match requests.finished(step, Some(serde_json::json!({"step": step}))) {
                                Some(Next::Start(next)) => {
                                    let (id, _) = mine.expect("only the request's own step goes on");
                                    started.entry(id).or_default().push(next);
                                    None
                                }
                                Some(Next::Answer(active)) => {
                                    let ran = &listed[&active.run.id];
                                    prop_assert_eq!(&started[&active.run.id], ran);
                                    prop_assert_eq!(active.results.len(), ran.len());
                                    Some(*active)
                                }
                                None => {
                                    prop_assert!(mine.is_none());
                                    None
                                }
                            }
                        } else {
                            let stopped = requests.failed(step);
                            prop_assert_eq!(stopped.is_some(), mine.is_some());
                            stopped
                        };
                        if let Some(active) = over {
                            prop_assert_eq!(Some(active.run.id), mine.map(|(id, _)| id));
                            prop_assert!(answered.insert(active.run.id));
                            prop_assert!(requests.active().is_none());
                        }
                    }
                    Op::Close => {
                        let open = std::mem::take(&mut requests).close();
                        let was = card
                            .map(|id| (id, false))
                            .or(running.map(|(id, _)| (id, true)));
                        prop_assert_eq!(open.as_ref().map(|(run, ran, _)| (run.id, *ran)), was);
                        if let Some((run, ..)) = open {
                            prop_assert!(answered.insert(run.id));
                        }
                    }
                }
                for (id, ran) in &started {
                    prop_assert!(approved.contains(id));
                    prop_assert!(listed[id].starts_with(ran));
                }
            }
            if let Some((run, ..)) = requests.close() {
                prop_assert!(answered.insert(run.id));
            }
            prop_assert_eq!(answered.len() as u64, last);
        }
    }

    #[test]
    fn a_later_step_runs_only_after_the_one_before_it_finished() {
        use GuidedStepId::{Changed, Motifs, Pathways};
        let mut requests = Requests::default();
        assert!(requests.ask(request(7, Changed, vec![Motifs, Pathways])));
        assert_eq!(requests.accept(6), None);
        assert_eq!(requests.accept(7), Some(Changed));
        assert_eq!(requests.accept(7), None);
        // The analyst's own Quality check isn't the request's.
        assert_eq!(requests.finished(GuidedStepId::Quality, None), None);
        assert_eq!(requests.finished(Changed, None), Some(Next::Start(Motifs)));
        assert_eq!(requests.failed(Motifs).unwrap().step, Motifs);
        assert_eq!(requests.finished(Motifs, None), None);
        assert!(!requests.busy());
    }
}
