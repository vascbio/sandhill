//! Each end told once, and what is said of it.

use proptest::prelude::*;
use sandhill_proto::{
    GuideAuthor, GuideCardWaits, GuidedKind, GuidedLanguage, StepRunHow, StepRunLeft,
};

use super::cards::Known;
use super::words::{asks, ended, going, notification, waits};
use super::*;

const PBMC: &str = "/projects/PBMC";

fn news(run: &str) -> StepRunNews {
    StepRunNews {
        project: PBMC.into(),
        run: run.into(),
        session: Some("r1".into()),
        guide: GuidedKind::SingleCell,
        language: Some(GuidedLanguage::R),
        step: Some(GuidedStepId::Quality),
        kind: StepRunKind::Step,
        words: "Checking cell quality…".into(),
        started_ms: 0,
        elapsed_ms: 0,
        end: None,
        gone: false,
    }
}

fn end(how: StepRunHow, left: StepRunLeft) -> StepRunEnded {
    StepRunEnded {
        how,
        took_ms: 130_000,
        ago_ms: 0,
        left: Some(left),
        why: None,
        unwritten: None,
    }
}

fn over(run: &str, took_ms: u64) -> StepRunNews {
    StepRunNews {
        end: Some(StepRunEnded {
            took_ms,
            ..end(StepRunHow::Finished, StepRunLeft::Result)
        }),
        ..news(run)
    }
}

fn tells(memory: &mut Memory, news: &StepRunNews) -> bool {
    memory.tells("local", news, || false).is_some()
}

#[test]
fn a_run_of_a_minute_seen_going_is_told_once() {
    let mut memory = Memory::default();
    assert!(!tells(&mut memory, &news("a")));
    assert!(tells(&mut memory, &over("a", 60_000)));
    // Again once its R is gone, and over the window's own connection.
    assert!(!tells(&mut memory, &over("a", 60_000)));
    // A message that came late.
    assert!(!tells(&mut memory, &news("a")));
    assert!(!tells(&mut memory, &over("a", 60_000)));

    // Under a minute.
    tells(&mut memory, &news("b"));
    assert!(!tells(&mut memory, &over("b", 59_999)));
    // It ended before Sandhill was opened.
    assert!(!tells(&mut memory, &over("c", 600_000)));
    // Its step is on screen; and not told later either.
    tells(&mut memory, &news("d"));
    let on_screen = over("d", 600_000);
    assert!(memory.tells("local", &on_screen, || true).is_none());
    assert!(!tells(&mut memory, &on_screen));
    // The same run id on another device is another run.
    tells(&mut memory, &news("e"));
    let elsewhere = over("e", 600_000);
    assert!(memory.tells("lab", &elsewhere, || false).is_none());
    assert!(tells(&mut memory, &elsewhere));
}

#[test]
fn only_a_steps_own_run_notifies() {
    assert!(notifies(&news("a")));
    for kind in [
        StepRunKind::Cutoffs,
        StepRunKind::Redraw,
        StepRunKind::Figure,
        StepRunKind::Missing,
    ] {
        assert!(!notifies(&StepRunNews { kind, ..news("a") }));
    }
    let samples = Some(GuidedStepId::Samples);
    assert!(!notifies(&StepRunNews {
        step: samples,
        ..news("a")
    }));
}

/// Q1723: a count's notice names its project, not a step. A step's names it.
#[test]
fn a_counts_notification_opens_the_step_that_counts() {
    use GuidedKind::{BulkAtacseq, BulkRnaseq, ChipCut, SingleCell};
    for (kind, counts) in [
        (BulkRnaseq, GuidedStepId::CountReads),
        (SingleCell, GuidedStepId::CountReads),
        (BulkAtacseq, GuidedStepId::FindPeaks),
        (ChipCut, GuidedStepId::FindPeaks),
    ] {
        let analysis = serde_json::from_value(serde_json::json!({
            "version": 1, "kind": kind, "name": "PBMC", "inputs": [], "steps": [],
        }));
        let analysis = analysis.unwrap();
        let opens = |step| {
            let place = Place {
                host: "local".into(),
                project: PBMC.into(),
                step,
            };
            place.step_in(&analysis)
        };
        assert_eq!(opens(None), counts);
        assert_eq!(opens(Some(GuidedStepId::Quality)), GuidedStepId::Quality);
    }
}

/// What one of the app's connections says next.
#[derive(Clone, Debug)]
enum Says {
    Going,
    Ended { unwritten: bool },
    Gone,
}

fn says() -> impl Strategy<Value = (usize, Says, bool)> {
    let says = prop_oneof![
        3 => Just(Says::Going),
        3 => any::<bool>().prop_map(|unwritten| Says::Ended { unwritten }),
        1 => Just(Says::Gone),
    ];
    (0..4_usize, says, any::<bool>())
}

proptest! {
    /// Whatever two connections say of four runs, in whatever order: each
    /// is told once at most, only after it was seen going and never while
    /// its step is on screen; and Recent never goes back from an end, nor
    /// brings back a run that is done with.
    #[test]
    fn a_run_is_told_once_at_most(all in prop::collection::vec(says(), 0..40)) {
        let (mut memory, mut runs) = (Memory::default(), Runs::default());
        let (mut went, mut told, mut gone) = ([false; 4], [false; 4], [false; 4]);
        let mut saved = [false; 4];
        for (ix, says, seen) in all {
            let id = ix.to_string();
            // Each began a second after the one before it.
            let elapsed_ms = 1_000_000 - ix as u64 * 1_000;
            let started_ms = ix as i64 * 1_000;
            let news = match says {
                Says::Going => news(&id),
                Says::Ended { unwritten } => {
                    let mut over = over(&id, elapsed_ms);
                    let end = over.end.as_mut().unwrap();
                    end.unwritten = unwritten.then(|| "The disk is full.".into());
                    over
                }
                Says::Gone => StepRunNews { gone: true, ..news(&id) },
            };
            let news = StepRunNews { started_ms, elapsed_ms, ..news };
            let tells = memory.tells("local", &news, || seen).is_some();
            if tells {
                prop_assert!(went[ix] && !told[ix] && !seen);
                prop_assert!(news.end.is_some());
                told[ix] = true;
            }
            went[ix] |= news.end.is_none() && !news.gone;
            gone[ix] |= news.gone;
            memory.takes(&mut runs, "local", news.clone(), 1_000_000);
            let shown = runs.get(&("local".into(), PBMC.into()));
            if let Some(shown) = shown {
                let at: usize = shown.news.run.parse().unwrap();
                prop_assert!(!gone[at]);
                if at == ix && !news.gone {
                    let end = shown.news.end.as_ref();
                    let over = end.is_some_and(|end| end.unwritten.is_none());
                    prop_assert!(over || !saved[at]);
                    saved[at] |= over;
                }
            }
        }
    }
}

#[test]
fn a_projects_newest_run_is_the_one_kept() {
    let (mut memory, mut runs) = (Memory::default(), Runs::default());
    let at = ("local".to_owned(), PBMC.to_owned());
    // The device's clock is not this Mac's.
    let ago = |run: &str, started_ms, elapsed_ms| StepRunNews {
        started_ms,
        elapsed_ms,
        ..news(run)
    };
    assert!(memory.takes(&mut runs, "local", ago("new", 70, 5_000), 100_000));
    assert_eq!(runs[&at].since_ms, 95_000);
    // The answer to an older question.
    let mut old = over("old", 4_000);
    old.end.as_mut().unwrap().ago_ms = 20_000;
    assert!(!memory.takes(&mut runs, "local", old, 100_000));
    // The same again changes nothing, and its start doesn't move.
    assert!(!memory.takes(&mut runs, "local", ago("new", 70, 5_300), 100_310));
    assert_eq!(runs[&at].since_ms, 95_000);
    // A run right after it takes its place, though it is heard of at once
    // and the one before it was heard of late.
    assert!(memory.takes(&mut runs, "local", ago("next", 90, 5_500), 100_400));
    // The older one's last word leaves the newer alone.
    let gone = StepRunNews {
        gone: true,
        ..news("new")
    };
    assert!(!memory.takes(&mut runs, "local", gone, 100_500));
    assert_eq!(runs[&at].news.run, "next");
    // Nor does one replaced come back once the newer is done with.
    let gone = StepRunNews {
        gone: true,
        ..news("next")
    };
    assert!(memory.takes(&mut runs, "local", gone, 100_600));
    assert!(!memory.takes(&mut runs, "local", ago("new", 70, 5_900), 100_700));
    assert!(runs.is_empty());
}

/// What the property above found: a message about a run that has ended,
/// late, after a newer run has come and gone.
#[test]
fn a_run_that_ended_never_goes_on_again() {
    let (mut memory, mut runs) = (Memory::default(), Runs::default());
    let at = |started_ms, news| StepRunNews { started_ms, ..news };
    let gone = StepRunNews {
        gone: true,
        ..news("b")
    };
    for news in [
        at(1, over("a", 60_000)),
        at(2, news("b")),
        at(2, gone),
        at(1, news("a")),
    ] {
        memory.takes(&mut runs, "local", news, 0);
    }
    assert!(runs.is_empty());
}

/// Recent's words, their mark, and the notification's.
fn said(news: &StepRunNews, end: &StepRunEnded) -> [String; 3] {
    let (recent, mark) = ended(news, end);
    let recent = format!("{}{recent}", if mark { "● " } else { "" });
    let (title, body) = notification(news, end, "PBMC", "This Mac", false);
    [recent, title, body]
}

#[test]
fn each_way_to_end_is_said_as_it_is() {
    use StepRunHow::{Failed, Finished, KernelEnded, Stopped, Unfinished};
    use StepRunLeft::*;
    let run = news("a");
    assert_eq!(going(&run), "Checking cell quality");
    let changed = StepRunNews {
        guide: GuidedKind::BulkRnaseq,
        step: Some(GuidedStepId::Changed),
        ..news("a")
    };
    let bench = StepRunNews {
        guide: GuidedKind::Rtqpcr,
        step: Some(GuidedStepId::ReferenceGenes),
        ..news("a")
    };
    let why = |left, why: &str| StepRunEnded {
        why: Some(why.into()),
        ..end(Finished, left)
    };
    let all = [
        (&run, end(Finished, Result)),
        (&run, why(Check, "No cell passes the cutoffs")),
        (&run, end(Finished, Stale)),
        (&run, why(Lost, "The project's folder was moved.")),
        (&run, end(KernelEnded, Nothing)),
        (&run, end(KernelEnded, Earlier)),
        (&run, end(KernelEnded, OutOfDate)),
        (&run, end(Unfinished, Nothing)),
        (&run, end(Failed, Nothing)),
        (&run, end(Stopped, Nothing)),
        (&run, end(Stopped, Earlier)),
        (&run, end(Stopped, Mixed)),
        (&changed, end(KernelEnded, Tables)),
        (&changed, end(Stopped, Tables)),
        (&bench, end(Failed, Tables)),
    ];
    let said: Vec<String> = all
        .iter()
        .map(|(news, end)| said(news, end).join("\n"))
        .collect();
    let expected = [
        "Quality check finished\nPBMC: quality check finished\nRan on This Mac in 2m 10s.",
        "● Quality check didn’t finish\nPBMC: quality check didn’t finish\nRan on This Mac in 2m 10s. No cell passes the cutoffs.",
        "● Quality check finished, but is out of date\nPBMC: quality check finished\nRan on This Mac in 2m 10s. Something it was made from changed meanwhile, so it is out of date.",
        "● Quality check wasn’t saved\nPBMC: quality check wasn’t saved\nThe project’s folder was moved.",
        "● Quality check didn’t finish\nPBMC: quality check didn’t finish\nR stopped after 2m 10s. Nothing already saved was changed.",
        "● Quality check didn’t finish\nPBMC: quality check didn’t finish\nR stopped after 2m 10s. Nothing already saved was changed.",
        "● Quality check didn’t finish\nPBMC: quality check didn’t finish\nR stopped after 2m 10s. Its earlier results count as out of date until it runs again.",
        "● Quality check didn’t finish\nPBMC: quality check didn’t finish\nR was interrupted and left no result. Nothing already saved was changed.",
        "● Quality check didn’t finish\nPBMC: quality check didn’t finish\nR ended with an error after 2m 10s. Nothing already saved was changed.",
        "Quality check stopped\nPBMC: quality check stopped\nStopped after 2m 10s. Nothing already saved was changed.",
        "Quality check stopped, earlier results kept\nPBMC: quality check stopped\nStopped after 2m 10s. The results of the run before it are kept.",
        "Quality check stopped\nPBMC: quality check stopped\nStopped after 2m 10s. Some of its files may be new and others not, so run it again before using them.",
        "● Find changed genes: figures still to be drawn\nPBMC: find changed genes didn’t finish\nR stopped after 2m 10s. Its new tables are saved, but not all of its figures were drawn.",
        "● Find changed genes: figures still to be drawn\nPBMC: find changed genes stopped\nStopped after 2m 10s. Its new tables are saved, but not all of its figures were drawn.",
        "● Reference genes: figures still to be drawn\nPBMC: reference genes didn’t finish\nR ended with an error after 2m 10s. Its numbers are saved, but not all of its figures were drawn.",
    ];
    for (said, expected) in said.iter().zip(expected) {
        assert_eq!(said, expected);
    }
}

#[test]
fn a_result_that_waits_to_be_saved_says_so_whatever_ended() {
    let mut full = end(StepRunHow::Finished, StepRunLeft::Result);
    full.unwritten = Some("The disk is full.".into());
    assert_eq!(
        said(&news("a"), &full).join("\n"),
        "● Quality check isn’t saved yet\nPBMC: quality check isn’t saved yet\nRan on This Mac in \
         2m 10s. The disk is full. Sandhill tries again when you open the project."
    );
}

#[test]
fn a_server_is_named_and_an_older_programs_end_claims_nothing() {
    let lost = StepRunEnded {
        left: None,
        ..end(StepRunHow::KernelEnded, StepRunLeft::Nothing)
    };
    let python = StepRunNews {
        language: Some(GuidedLanguage::Python),
        ..news("a")
    };
    let (_, body) = notification(&python, &lost, "PBMC", "Lab", true);
    assert_eq!(body, "Python stopped on Lab after 2m 10s.");
}

#[test]
fn the_shorter_runs_are_said_in_recent() {
    use StepRunHow::{Finished, KernelEnded};
    use StepRunLeft::{Lost, Nothing, Result, Tables};
    let of = |kind, step, how, left| {
        let news = StepRunNews {
            kind,
            step,
            guide: GuidedKind::BulkRnaseq,
            ..news("a")
        };
        let (words, mark) = ended(&news, &end(how, left));
        format!("{}{words}", if mark { "● " } else { "" })
    };
    let changed = Some(GuidedStepId::Changed);
    let samples = Some(GuidedStepId::Samples);
    let said = [
        of(StepRunKind::Cutoffs, changed, Finished, Result),
        of(StepRunKind::Cutoffs, changed, KernelEnded, Tables),
        of(StepRunKind::Cutoffs, changed, KernelEnded, Nothing),
        of(StepRunKind::Redraw, None, Finished, Result),
        of(StepRunKind::Redraw, None, KernelEnded, Nothing),
        of(StepRunKind::Figure, changed, Finished, Result),
        of(StepRunKind::Figure, changed, KernelEnded, Nothing),
        of(StepRunKind::Missing, changed, Finished, Result),
        of(StepRunKind::Missing, changed, KernelEnded, Tables),
        of(StepRunKind::Missing, changed, Finished, Lost),
        of(StepRunKind::Step, samples, Finished, Result),
        of(StepRunKind::Step, samples, KernelEnded, Nothing),
    ];
    let expected = [
        "New cutoffs applied",
        "● New cutoffs applied, not all figures drawn again",
        "● New cutoffs weren’t applied",
        "Figures drawn again",
        "● Figures weren’t all drawn again",
        "Signal figure saved",
        "● Signal figure wasn’t saved",
        "Find changed genes: figures drawn",
        "● Find changed genes: figures still to be drawn",
        "● Find changed genes: figures weren’t saved",
        "Your samples were read",
        "● Your samples weren’t read",
    ];
    assert_eq!(said, expected);
}

fn card(id: usize) -> GuideCardWaits {
    GuideCardWaits {
        id: id.to_string(),
        guide: GuidedKind::SingleCell,
        author: GuideAuthor {
            agent: "Codex".into(),
            conversation: "t".into(),
            model: None,
        },
        step: GuidedStepId::Quality,
        approved: false,
        shown: false,
    }
}

#[test]
fn a_waiting_card_is_said_as_it_is() {
    let asked = card(1);
    assert_eq!(waits(&asked), "Codex asks to run Quality check");
    assert_eq!(
        asks(&asked, "PBMC", "This Mac", false),
        (
            "PBMC: Codex asks to run quality check".into(),
            "Open the project to press Run or Don’t Run.".into()
        )
    );
    let (_, body) = asks(&asked, "PBMC", "lab-server", true);
    assert!(body.starts_with("Open the project on lab-server to press Run"));
    let approved = GuideCardWaits {
        approved: true,
        ..card(1)
    };
    assert_eq!(waits(&approved), "Quality check waits until you open it");
}

proptest! {
    /// Whatever is heard of one project's cards, listed or as it comes: a
    /// card is told once at most, never one that a window showed as it came,
    /// that was there before, or that is approved; and a notification stays
    /// exactly while its card waits for Run.
    #[test]
    fn a_card_is_told_once_at_most(
        all in prop::collection::vec(
            (prop::option::of(0..4_usize), any::<(bool, bool, bool)>()),
            0..40,
        ),
    ) {
        let mut known = Known::default();
        let at = ("local".to_owned(), PBMC.to_owned());
        let (mut heard, mut told) = ([false; 4], [false; 4]);
        let mut shows: Option<String> = None;
        for (id, (approved, shown, listed)) in all {
            let now = id.map(|id| GuideCardWaits { approved, shown, ..card(id) });
            let (gone, tells) = known.takes(&at, now.as_ref(), listed);
            if let Some(gone) = gone {
                prop_assert_eq!(shows.take(), Some(gone));
            }
            let asks = id.filter(|_| !approved);
            if let Some(id) = asks {
                prop_assert_eq!(tells, !heard[id] && !shown && !listed);
                heard[id] = true;
                told[id] |= tells;
                if tells {
                    prop_assert_eq!(shows.replace(id.to_string()), None);
                }
            } else {
                prop_assert!(!tells);
            }
            prop_assert!(shows.is_none() || shows == asks.map(|id| id.to_string()));
            for (id, told) in told.iter().enumerate() {
                prop_assert_eq!(known.told("local", &id.to_string()), *told);
                prop_assert!(!known.told("lab", &id.to_string()));
            }
        }
    }
}
