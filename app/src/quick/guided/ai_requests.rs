//! The run requests of an agent while they wait for the analyst's Run, with
//! no window, R or daemon in them (`docs/design/ai-guide-plan.md`, B1), so
//! that the rules can be tested over every order of asks, clicks and closed
//! windows:
//!
//! - one card at a time;
//! - it goes to the background program only from its own Run;
//! - a request is answered once.
//!
//! What follows Run is the background program's
//! (`crates/daemon/src/quick/approved.rs`).

use sandhill_proto::{
    ChipSpikeIn, GuideChangeRow, GuideRunCard, GuidedAnalysis, GuidedInputRole, GuidedStatus,
    GuidedStepId,
};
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

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Requests {
    pending: Option<Run>,
}

impl Requests {
    pub fn pending(&self) -> Option<&Run> {
        self.pending.as_ref()
    }

    /// Puts a request up as the card. `false` while there is another: the
    /// caller refuses this one, and the card that is up stays.
    #[must_use]
    pub fn ask(&mut self, run: Run) -> bool {
        if self.pending.is_some() {
            return false;
        }
        self.pending = Some(run);
        true
    }

    /// Run or Don't Run on this card: it goes, to the background program or
    /// answered as declined.
    pub fn take(&mut self, id: u64) -> Option<Run> {
        self.pending.take_if(|run| run.id == id)
    }

    /// The analysis closes: the request that was open.
    pub fn close(self) -> Option<Run> {
        self.pending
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
        Click { back: usize },
        /// The analysis closes: its state goes, and what was open is
        /// answered.
        Close,
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            3 => (0..5usize, 0..5usize).prop_map(|(from, length)| Op::Ask { from, length }),
            4 => (0..3usize).prop_map(|back| Op::Click { back }),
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
        /// Over every order of asks, clicks and closed windows, in each
        /// Guide an agent can work: nothing is handed over without Run on
        /// its own card, and every request is answered or handed over once.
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
            let mut over = BTreeSet::new();
            for op in ops {
                let card = requests.pending().map(|run| run.id);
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
                        prop_assert_eq!(taken, card.is_none());
                        if !taken {
                            // Refused at once, which is its answer; the card
                            // that is there stays.
                            prop_assert!(over.insert(last));
                        }
                        let up = if taken { Some(last) } else { card };
                        prop_assert_eq!(requests.pending().map(|run| run.id), up);
                    }
                    Op::Click { back } => {
                        let id = last.saturating_sub(back as u64);
                        let gone = requests.take(id);
                        prop_assert_eq!(gone.is_some(), card == Some(id) && id > 0);
                        if let Some(run) = gone {
                            prop_assert!(over.insert(id));
                            let asked = run.card.request;
                            let steps: Vec<_> =
                                std::iter::once(asked.step).chain(asked.then).collect();
                            prop_assert_eq!(&steps, &listed[&id]);
                        }
                    }
                    Op::Close => {
                        let open = std::mem::take(&mut requests).close().map(|run| run.id);
                        prop_assert_eq!(open, card);
                        prop_assert!(open.is_none_or(|id| over.insert(id)));
                    }
                }
            }
            if let Some(run) = requests.close() {
                prop_assert!(over.insert(run.id));
            }
            prop_assert_eq!(over.len() as u64, last);
        }
    }
}
