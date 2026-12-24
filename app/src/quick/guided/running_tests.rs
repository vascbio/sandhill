//! The Guide while a step runs (Juanjose, 2026-12-07, Q925–Q927,
//! `docs/design/done/running-indicator-plan.md`; still since 2026-12-13,
//! Q1292–Q1294, `docs/design/static-running-mark-plan.md`): the footer's
//! running mark (test id `spinner`), its time from 1 second and "last
//! time", Stop asked in the row, Stopping… and Stopped after, the step
//! list's "Running", and a counted phase's bar; nothing loops, with or
//! without Reduce Motion. Drawn without a window, from a made-up human
//! bulk RNA-seq analysis.

use std::sync::{Mutex, MutexGuard};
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
/// The case the next app draws, made on the engine's thread; the tests
/// take turns ([`SERIAL`]).
static CASE: Mutex<Option<fn() -> Quick>> = Mutex::new(None);
static SERIAL: Mutex<()> = Mutex::new(());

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

fn draw(make: fn() -> Quick) -> (Headless, MutexGuard<'static, ()>) {
    let turn = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    *CASE.lock().unwrap() = Some(make);
    let mut config = EngineConfig::new(nsh_testing::windowed_root::<Footer>());
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(1058.0), px(200.0));
    let mut app = Headless::start(config).unwrap();
    app.wait_for_within("id:guided-footer", LIMIT).unwrap();
    (app, turn)
}

fn texts(app: &Headless) -> String {
    app.screen().texts().join("|")
}

fn has_id(app: &Headless, id: &str) -> bool {
    app.screen().matches(&format!("id:{id}")).unwrap()
}

/// A step that runs: the spinner, never the warning triangle; its line,
/// the time so far and last time; Stop; the step list says it runs.
#[test]
fn a_running_step_shows_the_spinner_its_time_last_time_and_stop() {
    let (app, _turn) = draw(|| changed_running(72_000));
    let all = texts(&app);
    assert!(all.contains("Finding changed genes…"), "{all}");
    assert!(all.contains(" · 1m 12s so far"), "{all}");
    assert!(all.contains(" · last time 1m 52s"), "{all}");
    assert!(has_id(&app, "spinner"), "{all}");
    assert!(has_id(&app, "guided-stop"), "{all}");
    assert!(!has_id(&app, "guided-continue"), "{all}");
    assert!(all.contains("rail Since("), "{all}");
}

/// The 1-second rule (Q1294): a step just started shows its mark and no
/// time yet; from 1 second the time counts.
#[test]
fn the_time_waits_one_second() {
    let (app, _turn) = draw(|| changed_running(400));
    let all = texts(&app);
    assert!(all.contains("Finding changed genes…"), "{all}");
    assert!(!all.contains("so far"), "{all}");
    assert!(all.contains(" · last time 1m 52s"), "{all}");
    assert!(has_id(&app, "spinner"), "{all}");
    drop((app, _turn));
    let (app, _turn) = draw(|| changed_running(2_500));
    let all = texts(&app);
    assert!(all.contains("s so far"), "{all}");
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

#[test]
fn stop_is_asked_in_the_row() {
    let (app, _turn) = draw(|| Quick {
        stop: Stop::Asked,
        ..changed_running(72_000)
    });
    let all = texts(&app);
    assert!(
        all.contains("Stop finding changed genes? It will need to run again."),
        "{all}"
    );
    assert!(has_id(&app, "guided-stop-cancel"));
    assert!(has_id(&app, "guided-stop-confirm"));
    assert!(!has_id(&app, "spinner"));
}

#[test]
fn stopping_waits_for_r_without_stop() {
    let (app, _turn) = draw(|| Quick {
        stop: Stop::Stopping,
        ..changed_running(72_000)
    });
    let all = texts(&app);
    assert!(all.contains("Stopping…"), "{all}");
    assert!(!all.contains("so far"), "{all}");
    assert!(has_id(&app, "spinner"));
    assert!(!has_id(&app, "guided-stop"));
}

fn changed_stopped(before: GuidedStatus) -> Quick {
    let mut q = Quick {
        busy: None,
        running: None,
        work: None,
        halted: Some(Halted {
            step: GuidedStepId::Changed,
            after_ms: 72_000,
            together: true,
            tables: false,
        }),
        ..changed_running(0)
    };
    for step in &mut q.analysis.as_mut().unwrap().steps {
        if step.id == GuidedStepId::Changed {
            step.status = before;
        }
    }
    q
}

/// Stopped: the spinner stops, the line says so, the step runs again.
#[test]
fn a_stopped_step_says_after_how_long() {
    let (app, _turn) = draw(|| changed_stopped(GuidedStatus::OutOfDate));
    let all = texts(&app);
    assert!(
        all.contains("Stopped after 1m 12s. Run it again to continue."),
        "{all}"
    );
    assert!(!has_id(&app, "spinner"), "{all}");
    assert!(all.contains("rail No"), "{all}");
}

/// One that had finished before stays done (Juanjose, 2026-12-23, Q1807):
/// its page says whose results it shows.
#[test]
fn a_finished_step_stays_ready_after_stop() {
    let (app, _turn) = draw(|| changed_stopped(GuidedStatus::Done));
    let all = texts(&app);
    assert!(!all.contains("Stopped after"), "{all}");
    assert!(all.contains("|Continue|"), "{all}");
    assert!(!has_id(&app, "spinner"), "{all}");
    assert!(all.contains("rail No"), "{all}");
}

/// Work that belongs to no step: the spinner and its line, no Stop, and
/// no step turns in the list.
#[test]
fn work_of_no_step_has_no_stop() {
    let (app, _turn) = draw(|| Quick {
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
    });
    let all = texts(&app);
    assert!(all.contains("Starting R…"), "{all}");
    assert!(all.contains(" · 12s so far"), "{all}");
    assert!(has_id(&app, "spinner"));
    assert!(!has_id(&app, "guided-stop"));
    assert!(all.contains("rail No"), "{all}");
}

/// A counted phase: its name, a thin bar and "9 of 14".
#[test]
fn a_counted_phase_has_a_thin_bar() {
    let (app, _turn) = draw(|| Quick {
        phase: Some(Phase::new("Choosing a resolution", 9, 14)),
        ..changed_running(130_000)
    });
    let all = texts(&app);
    assert!(all.contains("Choosing a resolution"), "{all}");
    assert!(all.contains("9 of 14"), "{all}");
    assert!(all.contains(" · 2m 10s so far"), "{all}");
    assert!(has_id(&app, "progress-bar"), "{all}");
}

/// The Guide's own reason a run couldn't start is said as it is, not as
/// an error from R.
#[test]
fn the_guides_own_reason_is_said_as_it_is() {
    let (app, _turn) = draw(|| Quick {
        busy: None,
        running: None,
        work: None,
        error: Some("Choose at least one comparison first.".into()),
        ..changed_running(0)
    });
    let all = texts(&app);
    assert!(
        all.contains("Choose at least one comparison first."),
        "{all}"
    );
    assert!(!all.contains("Find changed genes stopped."), "{all}");
}

/// The Guide's stops say what the daemon or R said, without the client's
/// "daemon error: " (Juanjose, 2026-12-16), as Explore a Table's do: the
/// daemon's own refusal as it is, and R's failure still read as R's.
#[test]
fn a_stop_says_what_the_daemon_said_without_its_prefix() {
    fn refused(message: &str) -> String {
        crate::quick::plain_error(&anyhow::Error::from(
            sandhill_proto::client::ClientError::Remote(message.into()),
        ))
    }
    const BUSY: &str = "the session is busy running code; try again once it is idle";
    assert_eq!(refused(BUSY), BUSY);
    let (app, turn) = draw(|| Quick {
        busy: None,
        running: None,
        work: None,
        error: Some(refused(BUSY)),
        ..changed_running(0)
    });
    let all = texts(&app);
    assert!(all.contains(BUSY), "{all}");
    assert!(!all.contains("daemon error"), "{all}");
    drop((app, turn));
    let (app, _turn) = draw(|| Quick {
        busy: None,
        running: None,
        work: None,
        error: Some(refused(
            "Error in fitNbinomGLMs(object): DESeq2 couldn't fit the model.",
        )),
        ..changed_running(0)
    });
    let all = texts(&app);
    assert!(all.contains("Find changed genes stopped."), "{all}");
    assert!(!all.contains("daemon error"), "{all}");
}

/// A run that failed: the problem keeps its triangle, nothing turns.
#[test]
fn a_failed_run_stops_the_spinner() {
    let (app, _turn) = draw(|| Quick {
        busy: None,
        running: None,
        work: None,
        error: Some("Error in fitNbinomGLMs(object): DESeq2 couldn't fit the model.".into()),
        ..changed_running(0)
    });
    let all = texts(&app);
    // An error from R: the footer says only that it stopped; why is on the
    // page, once, with R's message under a fold (Juanjose, 2026-12-15,
    // part 3).
    assert!(all.contains("Find changed genes stopped."), "{all}");
    assert!(!all.contains("fitNbinomGLMs"), "{all}");
    assert!(!has_id(&app, "spinner"), "{all}");
    assert!(all.contains("rail No"), "{all}");
}
