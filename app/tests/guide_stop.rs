//! Stop pressed right after a step starts (Juanjose, 2026-12-22), on nsh's
//! headless driver with real R, in every Guide whose steps run there. The
//! start is held still, so that Stop is sure to come before it:
//!
//! - R held as Run is pressed: nothing of the step has reached it;
//! - the background program held: it has not even seen the run.
//!
//! Either way the step ends as stopped, with its line in History, nothing
//! of it is in `steps.R`, and it runs again. In RT-qPCR and Western blot,
//! whose R starts with their first run, it is an agent's run that is
//! stopped. `guide_away.rs` stops a step in the middle, and the daemon's
//! `guide_stop.rs` tests R's and Python's kernels; Python's Guide sends and
//! stops its steps by the same code. Immunofluorescence's steps are jobs of
//! the background program with a Cancel of their own.
//!
//! Needs what `guide_ai.rs`, `guide_ai_atac.rs`, `guide_ai_bench.rs` and
//! `guide_ai_cells.rs` need, and skips with a message as they do. R's
//! installed libraries are only read.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{
    ChipChoice, ChipMethod, ChipSpikeIn, ChipTarget, GuidedLanguage, GuidedStatus, GuidedStepId,
};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::{alone, blots_world, qpcr_world};
use support::guide_peaks::{call, open_step, step, texts, wait_for, wait_record};
use support::guide_world::{World, atac_world, cells_world, chip_world, claude_world, record};
use support::recovery::{self, signal_r};

const RUN: &str = "id:guided-run";
const QUALITY: GuidedStepId = GuidedStepId::Quality;
/// What the footer says of a stopped step, or the page of one that had
/// finished before, which stays done (Q1807).
const STOPPED: &str = "text:/^(Stopped after|You stopped this step’s last run after) /";

fn open(w: &World) -> Headless {
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    wait_for(&mut app, "id:agent-composer");
    app
}

fn close(app: Headless, mut w: World) {
    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// `button` pressed once it can be, then Stop at once, while `hold` keeps
/// the step from starting.
fn run_and_stop(app: &mut Headless, button: &str, hold: impl Fn(&str)) {
    app.wait_until("the step to be ready", Duration::from_secs(120), |screen| {
        screen.enabled(button).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    hold("-STOP");
    app.press(button).unwrap();
    wait_for(app, "id:guided-stop");
    app.press("id:guided-stop").unwrap();
    wait_for(app, "id:guided-stop-confirm");
    app.press("id:guided-stop-confirm").unwrap();
    wait_for(app, "text:Stopping…");
    hold("-CONT");
    wait_for(app, STOPPED);
}

/// The step's state and its lines in History.
fn stands(w: &World, id: GuidedStepId) -> (GuidedStatus, usize) {
    let analysis = record(&w.project);
    let step = step(&analysis, id);
    (step.status, step.history.len())
}

/// Run, once the step can: it finishes, as History's line number `lines`.
fn runs(app: &mut Headless, w: &World, id: GuidedStepId, lines: usize) {
    app.wait_until("the step to be ready", Duration::from_secs(120), |screen| {
        screen.enabled(RUN).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    app.press(RUN).unwrap();
    wait_record(app, w, "the run after the stop", |_| {
        stands(w, id).1 == lines
    });
    let status = stands(w, id).0;
    assert!(
        matches!(status, GuidedStatus::Done | GuidedStatus::Warning),
        "{status:?}"
    );
    wait_for(app, "id:guide-history >> text:/Run by you/");
}

#[test]
fn stop_right_after_run_stops_a_single_cell_step() {
    let _alone = alone();
    let Some(w) = cells_world("codex", GuidedLanguage::R) else {
        return;
    };
    let mut app = open(&w);
    let shown = &mut app;
    wait_for(shown, "text:Every sample has raw counts.");
    wait_for(shown, "text:Ready to continue");
    shown.press("id:guided-continue").unwrap();

    run_and_stop(shown, RUN, |signal| signal_r(w.dir.path(), signal));
    wait_for(shown, "id:guide-history >> text:/Stopped by you after /");
    wait_record(shown, &w, "the first stop", |_| {
        stands(&w, QUALITY) == (GuidedStatus::NotRun, 1)
    });

    let daemon = w.serve.id().to_string();
    run_and_stop(shown, RUN, |signal| {
        let sent = Command::new("/bin/kill").args([signal, &daemon]).status();
        assert!(sent.unwrap().success());
    });
    wait_record(shown, &w, "the second stop", |_| {
        stands(&w, QUALITY) == (GuidedStatus::NotRun, 2)
    });
    // Neither run goes on out of sight.
    shown.wait(Duration::from_secs(5)).unwrap();
    assert_eq!(stands(&w, QUALITY), (GuidedStatus::NotRun, 2));
    let steps = std::fs::read_to_string(Path::new(&w.project).join("steps.R"));
    assert!(!steps.unwrap_or_default().contains("Quality"));

    runs(shown, &w, QUALITY, 3);
    close(app, w);
}

#[test]
fn stop_right_after_run_stops_a_step_on_counts_and_peaks() {
    let _alone = alone();
    let chip = ChipChoice {
        method: ChipMethod::CutRun,
        target: ChipTarget::Factor,
        antibody: "AR".into(),
        spike_in: ChipSpikeIn::EColi,
    };
    let worlds = [
        claude_world(),
        atac_world("claude"),
        chip_world("claude", chip),
    ];
    for w in worlds.into_iter().flatten() {
        let mut app = open(&w);
        open_step(&mut app, &w.project, QUALITY, RUN);
        // The record can say that the step ran before, with a line or none:
        // it goes on saying so (Juanjose, 2026-12-23, Q1807).
        let (before, lines) = stands(&w, QUALITY);
        run_and_stop(&mut app, RUN, |signal| signal_r(w.dir.path(), signal));
        wait_record(&mut app, &w, "the stop", |_| {
            stands(&w, QUALITY) == (before, lines + 1)
        });
        runs(&mut app, &w, QUALITY, lines + 2);
        close(app, w);
    }
}

#[test]
fn stop_right_after_run_stops_an_agents_step_on_bench_data() {
    let _alone = alone();
    let compare = GuidedStepId::CompareGroups;
    for w in [qpcr_world("codex"), blots_world("codex")]
        .into_iter()
        .flatten()
    {
        let mut app = open(&w);
        open_step(&mut app, &w.project, compare, "id:guided-continue");
        app.press("id:guided-continue").unwrap();
        wait_record(&mut app, &w, "the run by hand", |_| {
            stands(&w, compare).1 == 1
        });
        // Its notice lies over Send for a moment, which `call` waits out.
        wait_for(&mut app, "text:/ finished in /");
        call(&mut app, "guide_run", &json!({"step": compare}));
        let run = "id:guide >> id:guide-run-yes";
        wait_for(&mut app, run);
        run_and_stop(&mut app, run, |signal| signal_r(w.dir.path(), signal));
        wait_for(
            &mut app,
            "id:guide-history >> text:/Run for Codex, stopped by you after /",
        );
        wait_record(&mut app, &w, "the stop", |_| {
            stands(&w, compare) == (GuidedStatus::OutOfDate, 2)
        });
        wait_for(
            &mut app,
            "id:agents-pane >> text:/The analyst stopped the step/",
        );
        runs(&mut app, &w, compare, 3);
        close(app, w);
    }
}
