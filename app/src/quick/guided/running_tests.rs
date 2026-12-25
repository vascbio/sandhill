//! The Guide while a step runs (Juanjose, 2026-12-07, Q925–Q927,
//! `docs/design/done/running-indicator-plan.md`; still since 2026-12-13,
//! Q1292–Q1294, `docs/design/static-running-mark-plan.md`): the footer's
//! running mark (test id `spinner`), its time from 1 second and "last
//! time", Stop asked in the row, Stopping… and Stopped after, the step
//! list's "Running", and a counted phase's bar; nothing loops, with or
//! without Reduce Motion. Drawn without a window, from a made-up human
//! bulk RNA-seq analysis.

use std::sync::Mutex;
use std::time::Duration;

use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use sandhill_proto::{
    GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep, GuidedStepId,
};

use super::running::{Phase, Stop, Work};
use super::stopped::Halted;
use super::view::{Shown, footer_view, rail_run};
use crate::quick::Quick;
use crate::workbench::{Workbench, now_ms};

const LIMIT: Duration = Duration::from_secs(10);
const SESSION: &str = "guide-r";

fn analysis() -> GuidedAnalysis {
    let kind = GuidedKind::BulkRnaseq;
    GuidedAnalysis {
        figure_colours: None,
        reads: None,
        language: GuidedLanguage::R,
        version: 1,
        kind,
        name: "Lung fibroblasts, TGF-β".into(),
        inputs: Vec::new(),
        imaging: None,
        qpcr: None,
        blots: None,
        geo_symbol_package: None,
        steps: kind
            .steps_in(GuidedLanguage::R)
            .iter()
            .map(|id| GuidedStep {
                status: GuidedStatus::Done,
                last_run_ms: (*id == GuidedStepId::Changed).then_some(112_000),
                ..GuidedStep::new(*id)
            })
            .collect(),
        report_file: None,
        report_sha256: None,
        design: None,
    }
}

fn changed_running(since_ms: i64) -> Quick {
    Quick {
        analysis: Some(analysis()),
        loaded_in: Some(SESSION.into()),
        busy: Some("Finding changed genes…".into()),
        running: Some((SESSION.into(), Some(GuidedStepId::Changed))),
        step_open: Some(GuidedStepId::Changed),
        work: Some(Work {
            step: Some(GuidedStepId::Changed),
            started_ms: now_ms() - since_ms,
            words: "Finding changed genes…".into(),
            session: Some(SESSION.into()),
            kind: sandhill_proto::StepRunKind::Step,
            first: false,
            carried: false,
        }),
        ..Quick::default()
    }
}

/// The case the next app draws, made on the engine's thread.
static CASE: Mutex<Option<fn() -> Quick>> = Mutex::new(None);

#[component]
fn Footer() -> impl IntoElement {
    let make = CASE.lock().unwrap().take().expect("a case");
    drawn(make())
}

/// The footer of `q`'s open step, and the step list's word for its run.
fn drawn(q: Quick) -> View {
    let wb = Workbench::new("local".into());
    let analysis = q.analysis.clone().unwrap();
    let open = q.step_open.unwrap();
    let step = analysis
        .steps
        .iter()
        .find(|s| s.id == open)
        .unwrap()
        .clone();
    let shown = Shown {
        wb: wb.clone(),
        q,
        analysis,
        links: Default::default(),
        sc: Default::default(),
        editor: 1058.0,
    };
    let run = rail_run(&shown, GuidedStepId::Changed);
    view()
        .size_full()
        .child(footer_view(&shown, &step))
        .child(text(format!("rail {run:?}")).test_id("rail-run"))
}

fn draw(make: fn() -> Quick) -> Headless {
    *CASE.lock().unwrap() = Some(make);
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<Footer>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1058.0), px(200.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within("id:guided-footer", LIMIT).unwrap();
    app
}

fn texts(app: &Headless) -> String {
    app.screen().texts().join("|")
}

fn has_id(app: &Headless, id: &str) -> bool {
    app.screen().matches(&format!("id:{id}")).unwrap()
}

/// A footer, by what is on: the words it says and never says (`rail`, the
/// step list's word for the run, among them), and the ids that are there
/// and aren't.
struct Case {
    when: &'static str,
    quick: fn() -> Quick,
    says: &'static [&'static str],
    never: &'static [&'static str],
    shows: &'static [&'static str],
    hides: &'static [&'static str],
}

fn changed_stopped(before: GuidedStatus) -> Quick {
    let mut q = Quick {
        halted: Some(Halted {
            step: GuidedStepId::Changed,
            after_ms: 72_000,
            together: true,
            tables: false,
        }),
        ..changed_ended(None)
    };
    for step in &mut q.analysis.as_mut().unwrap().steps {
        if step.id == GuidedStepId::Changed {
            step.status = before;
        }
    }
    q
}

/// Its run is over, perhaps with a problem.
fn changed_ended(error: Option<String>) -> Quick {
    Quick {
        busy: None,
        running: None,
        work: None,
        error,
        ..changed_running(0)
    }
}

/// What the client makes of the daemon's own refusal.
fn refused(message: &str) -> String {
    crate::quick::plain_error(&anyhow::Error::from(
        sandhill_proto::client::ClientError::Remote(message.into()),
    ))
}

const BUSY: &str = "the session is busy running code; try again once it is idle";
const FROM_R: &str = "Error in fitNbinomGLMs(object): DESeq2 couldn't fit the model.";

const CASES: &[Case] = &[
    // The spinner, never the warning triangle; its line, the time so far and
    // last time; Stop; the step list says it runs.
    Case {
        when: "a step runs",
        quick: || changed_running(72_000),
        says: &[
            "Finding changed genes…",
            " · 1m 12s so far",
            " · last time 1m 52s",
            "rail Since(",
        ],
        never: &[],
        shows: &["spinner", "guided-stop"],
        hides: &["guided-continue"],
    },
    // The 1-second rule (Q1294): a step just started shows its mark and no
    // time yet; from 1 second the time counts.
    Case {
        when: "a step just started",
        quick: || changed_running(400),
        says: &["Finding changed genes…", " · last time 1m 52s"],
        never: &["so far"],
        shows: &["spinner"],
        hides: &[],
    },
    Case {
        when: "a step runs for more than a second",
        quick: || changed_running(2_500),
        says: &["s so far"],
        never: &[],
        shows: &[],
        hides: &[],
    },
    Case {
        when: "Stop is asked, in the row",
        quick: || Quick {
            stop: Stop::Asked,
            ..changed_running(72_000)
        },
        says: &["Stop finding changed genes? It will need to run again."],
        never: &[],
        shows: &["guided-stop-cancel", "guided-stop-confirm"],
        hides: &["spinner"],
    },
    Case {
        when: "Stop waits for R",
        quick: || Quick {
            stop: Stop::Stopping,
            ..changed_running(72_000)
        },
        says: &["Stopping…"],
        never: &["so far"],
        shows: &["spinner"],
        hides: &["guided-stop"],
    },
    // The spinner stops, the line says so, the step runs again.
    Case {
        when: "a step was stopped",
        quick: || changed_stopped(GuidedStatus::OutOfDate),
        says: &["Stopped after 1m 12s. Run it again to continue.", "rail No"],
        never: &[],
        shows: &[],
        hides: &["spinner"],
    },
    // It stays done (Juanjose, 2026-12-23, Q1807): its page says whose
    // results it shows.
    Case {
        when: "a step that had finished before was stopped",
        quick: || changed_stopped(GuidedStatus::Done),
        says: &["|Continue|", "rail No"],
        never: &["Stopped after"],
        shows: &[],
        hides: &["spinner"],
    },
    // The spinner and its line, no Stop, and no step turns in the list.
    Case {
        when: "work that belongs to no step",
        quick: || Quick {
            busy: Some("Starting R…".into()),
            work: Some(Work {
                step: None,
                started_ms: now_ms() - 12_000,
                words: "Starting R…".into(),
                session: None,
                kind: sandhill_proto::StepRunKind::Step,
                first: false,
                carried: false,
            }),
            ..changed_running(72_000)
        },
        says: &["Starting R…", " · 12s so far", "rail No"],
        never: &[],
        shows: &["spinner"],
        hides: &["guided-stop"],
    },
    // Its name, a thin bar and "9 of 14".
    Case {
        when: "a counted phase",
        quick: || Quick {
            phase: Some(Phase::new("Choosing a resolution", 9, 14)),
            ..changed_running(130_000)
        },
        says: &["Choosing a resolution", "9 of 14", " · 2m 10s so far"],
        never: &[],
        shows: &["progress-bar"],
        hides: &[],
    },
    // The Guide's own reason a run couldn't start is said as it is, not as an
    // error from R.
    Case {
        when: "the Guide's own reason",
        quick: || changed_ended(Some("Choose at least one comparison first.".into())),
        says: &["Choose at least one comparison first."],
        never: &["Find changed genes stopped."],
        shows: &[],
        hides: &[],
    },
    // The daemon's refusal is said as it is, without the client's "daemon
    // error: " (Juanjose, 2026-12-16), as Explore a Table's do.
    Case {
        when: "the daemon refused",
        quick: || changed_ended(Some(refused(BUSY))),
        says: &[BUSY],
        never: &["daemon error"],
        shows: &[],
        hides: &[],
    },
    // An error from R: the footer says only that it stopped, with its
    // triangle, and nothing turns; why is on the page, once, with R's message
    // under a fold (Juanjose, 2026-12-15, part 3).
    Case {
        when: "R failed",
        quick: || changed_ended(Some(refused(FROM_R))),
        says: &["Find changed genes stopped.", "rail No"],
        never: &["fitNbinomGLMs", "daemon error"],
        shows: &[],
        hides: &["spinner"],
    },
];

#[test]
fn the_footer_says_what_is_on() {
    for message in [BUSY, FROM_R] {
        assert_eq!(refused(message), message);
    }
    for case in CASES {
        let app = draw(case.quick);
        let (all, when) = (texts(&app), case.when);
        for words in case.says {
            assert!(all.contains(words), "{when}: no {words:?} in {all}");
        }
        for words in case.never {
            assert!(!all.contains(words), "{when}: {words:?} in {all}");
        }
        for id in case.shows {
            assert!(has_id(&app, id), "{when}: no {id}: {all}");
        }
        for id in case.hides {
            assert!(!has_id(&app, id), "{when}: {id} is there: {all}");
        }
    }
}

/// The footer is still (Q1292–Q1294): the running mark, nothing that
/// loops, and the same words with Reduce Motion as without.
#[test]
fn the_running_footer_is_still_with_or_without_reduce_motion() {
    let mut said = Vec::new();
    for reduce_motion in [false, true] {
        let (mut app, looped, _turn) =
            crate::look::motion::tests::watched(|| drawn(changed_running(72_000)), reduce_motion);
        app.wait_for_within("id:guided-footer", LIMIT).unwrap();
        app.wait(Duration::from_millis(500)).unwrap();
        let all = texts(&app);
        assert!(all.contains(" · 1m 1"), "{all}");
        assert!(has_id(&app, "spinner"), "{all}");
        assert!(
            !looped.load(std::sync::atomic::Ordering::SeqCst),
            "a loop with Reduce Motion {reduce_motion}"
        );
        // The time may tick between the two: its digits aside.
        said.push(all.replace(|c: char| c.is_ascii_digit(), "#"));
    }
    assert_eq!(said[0], said[1]);
}
