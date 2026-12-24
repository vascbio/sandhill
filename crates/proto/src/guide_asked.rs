//! An agent's card that waits for the analyst's Run. The daemon keeps it,
//! whether a window is there or not (`docs/design/guide-background-plan.md`,
//! section 7): only Run in a window starts what it asks for, and only while
//! the Guide is what it was when the agent asked.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    GuideChangeRow, GuideRunCard, GuidedAnalysis, GuidedInputRole, GuidedKind, GuidedStatus,
    GuidedStepId, Known, QuickCard, QuickFrom,
};

/// The daemon's message to a project's windows that a card came, went or
/// no longer fits: an `Option<GuideAsked>`.
pub const GUIDE_ASKED: &str = "guide_asked";

/// The daemon's question to a window for a card that an agent asks for, a
/// [`GuideRunCard`]: which choices change, as `Vec<GuideChangeRow>`, or why
/// the Guide takes no request now.
pub const GUIDE_CARD_ROWS: &str = "guide_run";

/// A card that waits for Run or Don't Run.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct GuideAsked {
    pub id: String,
    pub card: GuideRunCard,
    pub asked_ago_ms: u64,
    /// The agent's call still waits for the answer. Else it hears it with
    /// the analyst's next message.
    #[serde(default)]
    pub waits: bool,
    /// The choices that change, as the window which was open said them.
    /// `None` when the agent asked with the project closed: whichever
    /// window shows the card works them out from its form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<Vec<GuideChangeRow>>,
    /// What changed in the Guide since: such a card can't run any more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<String>,
}

/// What the Guide held when an agent asked. Anything else when the analyst
/// presses Run, and the card isn't what they would approve.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct GuideHolds {
    /// Each step's state, and when it last ran to its end; none of one that
    /// never ran, which an older analysis may not list.
    steps: Vec<(GuidedStepId, GuidedStatus, Option<i64>)>,
    /// What the steps are asked with, by the words for its change.
    choices: Vec<(String, String)>,
}

impl GuideHolds {
    pub fn of(analysis: &GuidedAnalysis, card: &QuickCard) -> Self {
        let steps = analysis.steps.iter().map(|step| {
            // A stopped run changed no results of its own.
            let ran = step.history.iter().rfind(|run| run.stopped_ms.is_none());
            (step.id, step.status, ran.map(|run| run.at_ms))
        });
        let steps = steps.filter(|step| (step.1, step.2) != (GuidedStatus::NotRun, None));
        let left_out: Vec<_> = analysis
            .steps
            .iter()
            .flat_map(|step| {
                step.left_out
                    .iter()
                    .map(move |left| (step.id, &left.sample))
            })
            .collect();
        // Opening the analysis reads its sample sheet, after a guess from the
        // samples' names: until the analyst says otherwise, the groups are
        // that sheet's.
        let sheets: Vec<_> = analysis
            .inputs
            .iter()
            .filter(|input| input.role == GuidedInputRole::SampleSheet)
            .map(|input| (&input.file, &input.sha256))
            .collect();
        let told = |known: &&Known<_>| known.from == QuickFrom::Told || sheets.is_empty();
        let groups = card.factors.as_ref().filter(told).map(|known| &known.value);
        let sheets = groups.is_none().then_some(sheets);
        // Peaks found again leave the steps as they were when none had run
        // on the old ones, and single-cell's matrices when the cells are
        // counted again.
        let inputs: Vec<_> = analysis
            .inputs
            .iter()
            .filter(|input| input.role.is_counts() || input.role == GuidedInputRole::CellRanger)
            .map(|input| (&input.file, &input.sha256))
            .collect();
        let choices = [
            ("your samples changed", json!([groups, sheets, left_out])),
            (
                "the organism changed",
                json!(card.organism.as_ref().map(|known| &known.value)),
            ),
            ("the cutoffs changed", json!(card.cutoffs)),
            ("Pathways’ choices changed", json!(card.enrichment)),
            ("the counts changed", json!(inputs)),
            // Find the Peaks Again by Sample Size takes it away as it
            // starts, hours before the new counts.
            (
                "the spike-in changed",
                json!(analysis.chip().map(|chip| chip.spike_in)),
            ),
            // These count every change of a well, a band, a line or a
            // field, which leave the steps' states as they were.
            (
                "the plates changed",
                json!(analysis.qpcr.as_ref().map(|part| part.revision)),
            ),
            (
                "the blots changed",
                json!(analysis.blots.as_ref().map(|part| part.revision)),
            ),
            (
                "the images changed",
                json!(analysis.imaging.as_ref().map(|part| part.revision)),
            ),
        ];
        let words = |(words, what): (&str, serde_json::Value)| (words.into(), what.to_string());
        Self {
            steps: steps.collect(),
            choices: choices.map(words).into(),
        }
    }

    /// Whether the steps would be asked for with other choices in `now`.
    pub fn other_choices(&self, now: &Self) -> bool {
        self.choices != now.choices
    }

    /// What is different in `now`, in the Guide's words: "Quality check ran
    /// again, and the cutoffs changed".
    pub fn changed(&self, now: &Self, kind: GuidedKind) -> Option<String> {
        if self == now {
            return None;
        }
        let steps = || {
            let gone = self.steps.iter().filter(|was| {
                let mut now = now.steps.iter();
                now.all(|step| step.0 != was.0)
            });
            let gone = gone.map(|was| (Some(was), (was.0, GuidedStatus::NotRun, was.2)));
            let new = now.steps.iter().filter_map(|step| {
                let was = self.steps.iter().find(|was| was.0 == step.0);
                (was != Some(step)).then_some((was, *step))
            });
            gone.chain(new)
        };
        let mut said: Vec<String> = steps()
            .filter_map(|(was, step)| {
                let name = step.0.label_in(kind);
                let ran = was.and_then(|was| was.2);
                (step.2 != ran).then(|| match ran {
                    Some(_) => format!("{name} ran again"),
                    None => format!("{name} ran"),
                })
            })
            .collect();
        let choices = now
            .choices
            .iter()
            .filter(|choice| !self.choices.contains(choice));
        said.extend(choices.map(|(words, _)| words.clone()));
        if said.is_empty() {
            // Nothing says more than the state itself.
            said.extend(steps().map(|(_, step)| {
                let name = step.0.label_in(kind);
                match step.1 {
                    GuidedStatus::OutOfDate => format!("{name} is out of date"),
                    _ => format!("{name} changed"),
                }
            }));
        }
        let last = said.pop().unwrap_or_else(|| "its steps changed".into());
        Some(if said.is_empty() {
            last
        } else {
            format!("{}, and {last}", said.join(", "))
        })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::{ChipSpikeIn, GuidedImaging, QuickCutoffs, QuickFactor};

    /// An analysis of this Guide with two steps, in the one of its parts
    /// that counts every save.
    fn analysis(kind: GuidedKind) -> GuidedAnalysis {
        let chip = json!({"method": "cut-run", "spike_in": "e-coli", "target": "factor"});
        let mut record = json!({
            "version": 1, "kind": kind, "name": "one",
            "steps": [
                {"id": "quality", "status": "done", "history": [{"at_ms": 7, "elapsed_ms": 5}]},
                {"id": "changed", "status": "not-run"},
            ],
            "inputs": [
                {"role": "counts", "file": "counts.tsv", "sha256": "a", "source": ""},
                {"role": "sample-sheet", "file": "sheet.csv", "sha256": "a", "source": ""},
            ],
            "reads": {
                "selection": {"organism": "human", "samples": [], "sample_sheet": null},
                "reference": null, "tools": [],
                "atac": {"assignments": [], "chip": (kind == GuidedKind::ChipCut).then_some(chip)},
            },
        });
        match kind {
            GuidedKind::Rtqpcr => {
                record["qpcr"] = json!({"revision": 4, "sources": [], "plates": []});
            }
            GuidedKind::WesternBlot => {
                record["blots"] = json!({"revision": 4, "sources": [], "pictures": []});
            }
            GuidedKind::Immunofluorescence => {
                let imaging = GuidedImaging {
                    revision: 4,
                    ..Default::default()
                };
                record["imaging"] = serde_json::to_value(imaging).unwrap();
            }
            _ => (),
        }
        serde_json::from_value(record).unwrap()
    }

    fn card() -> QuickCard {
        let pairs = [("a", "ctrl"), ("b", "drug")];
        let pairs = pairs.map(|(sample, group)| (sample.into(), group.into()));
        QuickCard {
            factors: Some(Known::told(vec![QuickFactor::from_pairs(
                "group".into(),
                pairs.to_vec(),
            )])),
            organism: Some(Known::found("human".into())),
            ..Default::default()
        }
    }

    type Change = fn(&mut GuidedAnalysis, &mut QuickCard);

    /// What can change while a card waits, the Guide it is in, and what the
    /// card then says.
    const CHANGES: [(GuidedKind, Change, &str); 13] = [
        (
            GuidedKind::BulkRnaseq,
            |a, _| {
                let mut again = a.steps[0].history[0].clone();
                again.at_ms = 9;
                a.steps[0].history.push(again);
            },
            "Quality check ran again",
        ),
        (
            GuidedKind::BulkAtacseq,
            |a, _| {
                a.steps[1].history = a.steps[0].history.clone();
                a.steps[1].status = GuidedStatus::Done;
            },
            "Find changed regions ran",
        ),
        (
            GuidedKind::BulkRnaseq,
            |a, _| a.steps[0].status = GuidedStatus::OutOfDate,
            "Quality check is out of date",
        ),
        (
            GuidedKind::SingleCell,
            |a, _| {
                a.steps[0].status = GuidedStatus::NotRun;
                a.steps[0].history.clear();
            },
            "Quality check changed",
        ),
        (
            GuidedKind::BulkRnaseq,
            |_, card| card.factors.as_mut().unwrap().value[0].assignments[0].1 = "drug".into(),
            "your samples changed",
        ),
        (
            GuidedKind::BulkRnaseq,
            |a, _| {
                let (sample, reason) = ("b".into(), "failed".into());
                a.steps[0]
                    .left_out
                    .push(crate::GuidedLeftOut { sample, reason });
            },
            "your samples changed",
        ),
        (
            GuidedKind::BulkRnaseq,
            |_, card| {
                card.cutoffs = QuickCutoffs {
                    padj: 0.01,
                    lfc: 2.0,
                }
            },
            "the cutoffs changed",
        ),
        (
            GuidedKind::BulkRnaseq,
            |_, card| card.organism = Some(Known::found("mouse".into())),
            "the organism changed",
        ),
        // The steps after the peaks had not run, so only these tell.
        (
            GuidedKind::ChipCut,
            |a, _| a.inputs[0].sha256 = "b".into(),
            "the counts changed",
        ),
        (
            GuidedKind::ChipCut,
            |a, _| {
                let atac = a.reads.as_mut().unwrap().atac.as_mut().unwrap();
                atac.chip.as_mut().unwrap().spike_in = ChipSpikeIn::None;
            },
            "the spike-in changed",
        ),
        (
            GuidedKind::Rtqpcr,
            |a, _| a.qpcr.as_mut().unwrap().revision += 1,
            "the plates changed",
        ),
        (
            GuidedKind::WesternBlot,
            |a, _| a.blots.as_mut().unwrap().revision += 1,
            "the blots changed",
        ),
        (
            GuidedKind::Immunofluorescence,
            |a, _| a.imaging.as_mut().unwrap().revision += 1,
            "the images changed",
        ),
    ];

    /// What a window writes as it opens a project, or R as it stops,
    /// changes nothing that a card asks for.
    #[test]
    fn what_changes_no_choice_leaves_the_card_as_it_was() {
        let kind = GuidedKind::BulkRnaseq;
        let (mut a, mut c) = (analysis(kind), card());
        let was = GuideHolds::of(&a, &c);
        c.sources.push("/data/counts.tsv".into());
        c.written = Some(8);
        a.report_file = Some("report.qmd".into());
        // Groups that the analyst set need no sheet.
        a.inputs[1].sha256 = "b".into();
        let mut stopped = a.steps[0].history[0].clone();
        (stopped.at_ms, stopped.elapsed_ms, stopped.stopped_ms) = (9, None, Some(3));
        a.steps[0].history.push(stopped);
        // An older analysis gets the steps that came since.
        let mut added = a.steps[1].clone();
        added.id = GuidedStepId::Report;
        a.steps.push(added);
        assert_eq!(was.changed(&GuideHolds::of(&a, &c), kind), None);
    }

    /// A guess from the samples' names, and then what their sheet says: the
    /// analyst has changed nothing. Another sheet, and groups of their own,
    /// are a change; without a sheet the guess is what they see.
    #[test]
    fn reading_the_sample_sheet_changes_nothing() {
        let kind = GuidedKind::BulkRnaseq;
        let (mut a, told) = (analysis(kind), card());
        let found = |group: &str| {
            let mut card = told.clone();
            let factors = card.factors.as_mut().unwrap();
            factors.from = QuickFrom::Found;
            factors.value[0].assignments[0].1 = group.into();
            card
        };
        let was = GuideHolds::of(&a, &found("guess"));
        let unread = QuickCard {
            factors: None,
            ..told.clone()
        };
        for card in [&found("sheet"), &unread] {
            assert_eq!(was.changed(&GuideHolds::of(&a, card), kind), None);
        }
        let samples = Some("your samples changed".to_owned());
        assert_eq!(was.changed(&GuideHolds::of(&a, &told), kind), samples);
        a.inputs[1].sha256 = "b".into();
        let other = GuideHolds::of(&a, &found("sheet"));
        assert_eq!(was.changed(&other, kind), samples);
        a.inputs.remove(1);
        let (was, now) = (found("guess"), found("another"));
        let was = GuideHolds::of(&a, &was);
        assert_eq!(was.changed(&GuideHolds::of(&a, &now), kind), samples);
    }

    proptest! {
        /// Whatever changed, and however many things did: the card says each
        /// of them once, and nothing that is as it was. Read back from the
        /// disk it says the same.
        #[test]
        fn a_card_says_what_changed_and_nothing_else(
            kind in prop::sample::select(vec![
                GuidedKind::BulkRnaseq, GuidedKind::BulkAtacseq, GuidedKind::ChipCut,
                GuidedKind::Rtqpcr, GuidedKind::WesternBlot, GuidedKind::Immunofluorescence,
                GuidedKind::SingleCell,
            ]),
            picked in prop::collection::vec(any::<bool>(), CHANGES.len()),
        ) {
            let (mut a, mut c) = (analysis(kind), card());
            let was = GuideHolds::of(&a, &c);
            let kept = serde_json::to_string(&was).unwrap();
            let was: GuideHolds = serde_json::from_str(&kept).unwrap();
            let mut said = Vec::new();
            for ((of, change, words), picked) in CHANGES.iter().zip(picked) {
                if picked && *of == kind {
                    change(&mut a, &mut c);
                    said.push(*words);
                }
            }
            let now = GuideHolds::of(&a, &c);
            let changed = was.changed(&now, kind);
            prop_assert_eq!(changed.is_some(), !said.is_empty());
            let changed = changed.unwrap_or_default();
            // A state that follows from a run or a choice isn't said.
            let more = said.iter().any(|words| !words.contains("out of date"));
            for (_, _, words) in CHANGES.iter().filter(|(of, ..)| *of == kind) {
                let told = said.contains(words) && !(more && words.contains("out of date"));
                prop_assert_eq!(changed.matches(words).count(), usize::from(told), "{}", changed);
            }
            prop_assert_eq!(now.changed(&now.clone(), kind), None);
        }
    }
}
