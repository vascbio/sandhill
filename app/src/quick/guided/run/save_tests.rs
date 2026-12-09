//! A step shows done only after the daemon confirmed it saved that exact
//! record; edits made during a save are saved after it, and no run starts
//! meanwhile (`docs/design/property-tests-plan.md`, section 3.4). A
//! stand-in daemon confirms, fails or is slow (edits arrive while it
//! saves), and the steps `guided_commit` takes in turn go through
//! `edit_record` and `finish_draft`, the functions it uses.

use std::cell::RefCell;
use std::rc::Rc;

use proptest::prelude::*;
use sandhill_proto::{GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep};

use super::{DraftSave, edit_record, finish_draft};
use crate::quick::Quick;
use crate::quick::guided::finished;

/// One save of the step's record: whether the daemon confirms it, and the
/// edits the person makes while it saves.
#[derive(Debug, Clone)]
struct Attempt {
    confirms: bool,
    edits: Vec<(usize, Option<GuidedStatus>, &'static str)>,
}

fn attempt() -> impl Strategy<Value = Attempt> {
    (
        prop::bool::weighted(0.7),
        prop::collection::vec(
            (
                0..5usize,
                prop::option::of(prop::sample::select(vec![
                    GuidedStatus::NotRun,
                    GuidedStatus::Done,
                    GuidedStatus::OutOfDate,
                ])),
                prop::sample::select(vec!["TP53", "GAPDH", "ACTB", "BRCA1"]),
            ),
            0..3,
        ),
    )
        .prop_map(|(confirms, edits)| Attempt { confirms, edits })
}

proptest! {
    #[test]
    fn a_step_shows_done_only_after_its_record_is_confirmed(
        committed in 0..5usize,
        attempts in prop::collection::vec(attempt(), 1..6),
    ) {
        let before = GuidedAnalysis {
figure_colours: None,
            version: 1,
            kind: GuidedKind::BulkRnaseq,
            language: GuidedLanguage::R,
            name: "TP53 expression".into(),
            inputs: Vec::new(),
            reads: None,
            imaging: None,
            qpcr: None,
            blots: None,
            geo_symbol_package: None,
            steps: GuidedKind::BulkRnaseq.steps().iter().copied().map(GuidedStep::new).collect(),
            report_file: None,
            report_sha256: None,
            design: None,
        };
        // The step's run finished: its record goes to the daemon first.
        let mut change = before.clone();
        change.steps[committed].status = GuidedStatus::Done;
        let draft = Rc::new(RefCell::new(change));
        let mut q = Quick {
            analysis: Some(before.clone()),
            guide_draft: Some(draft.clone()),
            ..Quick::default()
        };
        let mut stored = before.clone();
        let mut confirmed_step = false;
        let mut saved_step = false;
        let mut last_words: Vec<Option<String>> = vec![None; 5];
        let mut outcome = DraftSave::Retry;
        // A slow daemon: edits keep coming while it saves; the last saves
        // see none, as the person stops typing.
        let quiet = Attempt { confirms: true, edits: Vec::new() };
        for attempt in attempts.iter().chain(std::iter::repeat_n(&quiet, 3)) {
            let sent = draft.borrow().clone();
            for (at, status, gene) in &attempt.edits {
                let (at, status) = (*at, *status);
                let words = format!("{gene} checked");
                // Edits during a save wait for it: no save starts now.
                let saves_now = edit_record(&mut q, |record| {
                    record.steps[at].sentence = Some(words.clone());
                    if let Some(status) = status.filter(|_| at != committed) {
                        record.steps[at].status = status;
                    }
                });
                prop_assert!(!saves_now);
                last_words[at] = Some(words);
            }
            // No run starts while the step's record is saving.
            prop_assert!(q.guide_draft.is_some());
            let saved = if attempt.confirms {
                stored = sent.clone();
                confirmed_step |= finished(sent.steps[committed].status);
                Ok(())
            } else {
                Err(anyhow::anyhow!("disk full"))
            };
            outcome = finish_draft(&mut q, &draft, sent, saved, saved_step);
            let shown = q.analysis.clone().unwrap();
            if finished(shown.steps[committed].status) {
                prop_assert!(confirmed_step, "the step shows done before the daemon saved it");
            }
            match outcome {
                DraftSave::Retry => saved_step = true,
                _ => break,
            }
        }
        prop_assert!(q.guide_draft.is_none());
        let shown = q.analysis.unwrap();
        match outcome {
            DraftSave::Saved => {
                // That exact record, with every edit made during the saves.
                prop_assert_eq!(&shown, &stored);
                prop_assert_eq!(shown.steps[committed].status, GuidedStatus::Done);
            }
            DraftSave::Failed => prop_assert!(q.error.is_some()),
            other => prop_assert!(false, "the save ended as {}", match other {
                DraftSave::Retry => "a retry",
                _ => "replaced",
            }),
        }
        // No edit is lost, saved or not.
        for (step, words) in shown.steps.iter().zip(&last_words) {
            if let Some(words) = words {
                prop_assert_eq!(step.sentence.as_ref(), Some(words));
            }
        }
    }
}
