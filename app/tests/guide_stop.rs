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
//! stops its steps by the same code. A single-cell step stopped after one of
//! its choices changed has its older results again. Immunofluorescence's steps are jobs of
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
use sandhill_daemon::quick::guided;
use sandhill_proto::{
    ChipChoice, ChipMethod, ChipSpikeIn, ChipTarget, GuidedLanguage, GuidedStatus, GuidedStepId,
    QuickRequest, SC_PYTHON_CLUSTERED, SC_PYTHON_FILTERED, SC_PYTHON_NORMALISED,
    ScPythonClustering, ScPythonCutoffs, ScPythonNormalisation, skips,
};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::{alone, blots_world, qpcr_world};
use support::guide_held::{hold, omicverse_packages, python_stand_in, samples, sessions};
use support::guide_peaks::{call, open_step, step, texts, wait_for, wait_record};
use support::guide_world::{
    World, atac_world, cells_world, chip_world, claude_world, record, world,
};
use support::recovery::{self, signal_r};
use support::wait_outside;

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
    // A Stop that comes before the step has reached R ends it at once.
    app.wait_until(
        "the stop to be on its way",
        Duration::from_secs(90),
        |screen| {
            ["text:Stopping…", STOPPED]
                .iter()
                .any(|said| screen.matches(said).unwrap_or(false))
        },
    )
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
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

fn stop(app: &mut Headless) {
    wait_for(app, "id:guided-stop");
    app.press("id:guided-stop").unwrap();
    wait_for(app, "id:guided-stop-confirm");
    app.press("id:guided-stop-confirm").unwrap();
}

/// `value` in place of what the field has.
fn types(app: &mut Headless, field: &str, value: &str) {
    app.type_text(field, "1").unwrap();
    app.press_key("mod+a").unwrap();
    app.press_key("backspace").unwrap();
    app.type_text(field, value).unwrap();
}

/// What the page says over the results of a stopped step whose choices
/// `unused` its results weren't made with, and its footer.
fn says_whose_results(app: &mut Headless, unused: &str) {
    let words = format!(
        "text:/^You stopped this step’s last run after .+\\. These results are from the settings \
         before it\\. Not used yet: {unused}\\.$/"
    );
    wait_for(app, &words);
    wait_for(
        app,
        "id:guided-footer >> text:Your changes apply when it runs again.",
    );
}

/// A choice changed on a single-cell step's page puts it out of date before
/// Run, with the steps after it. Stop gives their older results back, and
/// the page says whose settings they are from (Juanjose, 2026-12-24, Q1812).
#[test]
fn stop_after_a_changed_choice_shows_the_older_cells_again() {
    use GuidedStatus::{Done, OutOfDate};
    let clusters = GuidedStepId::Clusters;
    let _alone = alone();
    let Some(w) = cells_world("codex", GuidedLanguage::R) else {
        return;
    };
    let mut app = open(&w);
    let shown = &mut app;
    wait_for(shown, "text:Every sample has raw counts.");
    wait_for(shown, "text:Ready to continue");
    shown.press("id:guided-continue").unwrap();
    runs(shown, &w, QUALITY, 1);
    shown.press("id:guided-continue").unwrap();
    runs(shown, &w, clusters, 1);
    let made = record(&w.project);
    open_step(shown, &w.project, QUALITY, "id:guided-change");

    let change = |shown: &mut Headless| {
        shown.press("id:guided-change").unwrap();
        wait_for(shown, "id:sc-cutoffs-apply");
        shown.press("label:Remove doublets").unwrap();
        shown.press("id:sc-cutoffs-apply").unwrap();
    };
    change(shown);
    // Before Run it is as it always was.
    wait_for(shown, "text:Run this step again to continue.");
    wait_record(shown, &w, "the changed cutoff", |_| {
        stands(&w, QUALITY).0 == OutOfDate && stands(&w, clusters).0 == OutOfDate
    });
    run_and_stop(shown, RUN, |signal| signal_r(w.dir.path(), signal));
    says_whose_results(shown, "Remove doublets");
    wait_record(shown, &w, "the stop", |_| stands(&w, QUALITY).1 == 2);
    let now = record(&w.project);
    for id in [QUALITY, clusters] {
        let (now, made) = (step(&now, id), step(&made, id));
        assert_eq!((now.status, &now.facts), (Done, &made.facts), "{id:?}");
        assert_eq!(now.requests, made.requests, "{id:?}");
    }
    // Back to the settings that the results are from: nothing waits.
    change(shown);
    wait_for(
        shown,
        "text:/^You stopped this step’s last run after .+ from the run before it\\.$/",
    );
    assert_eq!(stands(&w, QUALITY), (Done, 2));

    // Also when Stop ends R itself, and it runs with the new settings all
    // the same.
    change(shown);
    run_and_stop(shown, RUN, |signal| {
        let signal = if signal == "-CONT" { "-KILL" } else { signal };
        signal_r(w.dir.path(), signal);
    });
    says_whose_results(shown, "Remove doublets");
    wait_record(shown, &w, "the stop that ended R", |_| {
        stands(&w, QUALITY) == (Done, 3) && stands(&w, clusters) == (Done, 1)
    });
    // Sandhill looks every two seconds whether R is still there. Run pressed
    // before that says that R stopped, and to run the step again.
    wait_for(shown, "text:Kernel stopped");
    runs(shown, &w, QUALITY, 4);
    assert_eq!(stands(&w, clusters), (OutOfDate, 1));
    close(app, w);
}

/// A suggestion of the AI that was applied counts like a changed choice
/// (Juanjose, 2026-12-24, Q1812): it puts Find changed genes out of date
/// before Run, and Stop gives its older results back.
#[test]
fn stop_after_an_applied_suggestion_shows_the_older_genes_again() {
    use GuidedStatus::{Done, OutOfDate, Warning};
    let changed = GuidedStepId::Changed;
    let _alone = alone();
    let Some(w) = world(true) else {
        return;
    };
    let mut app = open(&w);
    let shown = &mut app;
    open_step(shown, &w.project, changed, "id:guided-change");
    let made = record(&w.project);
    let (was, lines) = stands(&w, changed);
    assert!(matches!(was, Done | Warning), "{was:?}");
    call(
        shown,
        "guide_suggest",
        &json!({
            "step": "changed", "title": "Use edgeR", "reason": "The groups are small.",
            "changes": {"method": "edger"},
        }),
    );
    wait_for(shown, "id:guide-suggestion-s1");
    shown.press("id:guide-suggestion-apply-s1").unwrap();
    // Before Run it is as it always was.
    wait_for(shown, "text:Run this step again to continue.");
    // Applying has its own line in History.
    wait_record(shown, &w, "the applied suggestion", |_| {
        stands(&w, changed) == (OutOfDate, lines + 1)
    });
    run_and_stop(shown, RUN, |signal| signal_r(w.dir.path(), signal));
    // The study's made-up record has another design than its page.
    says_whose_results(shown, "Method and Design");
    wait_record(shown, &w, "the stop", |_| {
        stands(&w, changed) == (was, lines + 2)
    });
    let now = record(&w.project);
    let (now, made) = (step(&now, changed), step(&made, changed));
    assert_eq!(now.requests, made.requests);
    assert_eq!(now.figures, made.figures);
    assert_eq!(now.outputs, made.outputs);

    // It runs with the suggestion's choice all the same, and a stop after
    // that gives those results back.
    runs(shown, &w, changed, lines + 3);
    let ran = record(&w.project);
    assert_ne!(step(&ran, changed).requests, made.requests);
    run_and_stop(shown, RUN, |signal| signal_r(w.dir.path(), signal));
    wait_for(
        shown,
        "text:/^You stopped this step’s last run after .+ from the run before it\\.$/",
    );
    wait_record(shown, &w, "the second stop", |_| {
        stands(&w, changed).1 == lines + 4
    });
    let now = record(&w.project);
    assert_eq!(step(&now, changed).requests, step(&ran, changed).requests);
    assert!(matches!(step(&now, changed).status, Done | Warning));
    close(app, w);
}

/// The same in Python, whose steps are a stand-in here; and a choice of
/// another step, changed after a stop, leaves the stopped one alone.
#[test]
fn stop_after_a_changed_choice_shows_the_older_cells_again_in_python() {
    use GuidedStatus::{Done, OutOfDate, Warning};
    const STEPS: [GuidedStepId; 4] = [
        QUALITY,
        GuidedStepId::Normalise,
        GuidedStepId::Clusters,
        GuidedStepId::Markers,
    ];
    let _alone = alone();
    let Some(w) = cells_world("claude", GuidedLanguage::Python) else {
        return;
    };
    omicverse_packages(&w);
    let mut made = record(&w.project);
    let requests = [
        (
            GuidedStepId::Samples,
            QuickRequest::ScRead {
                samples: samples(&w),
            },
        ),
        (
            QUALITY,
            QuickRequest::ScQualityPython {
                samples: samples(&w),
                cutoffs: ScPythonCutoffs::default(),
                output: SC_PYTHON_FILTERED.into(),
            },
        ),
        (
            GuidedStepId::Normalise,
            QuickRequest::ScNormalisePython {
                input: SC_PYTHON_FILTERED.into(),
                settings: ScPythonNormalisation::default(),
                output: SC_PYTHON_NORMALISED.into(),
            },
        ),
        (
            GuidedStepId::Clusters,
            QuickRequest::ScClusterPython {
                input: SC_PYTHON_NORMALISED.into(),
                settings: ScPythonClustering::Automatic,
                output: SC_PYTHON_CLUSTERED.into(),
            },
        ),
    ];
    for (id, request) in requests {
        let step = made.steps.iter_mut().find(|step| step.id == id).unwrap();
        step.requests = vec![request];
        if id == GuidedStepId::Clusters {
            step.status = Warning;
        }
    }
    guided::save(Path::new(&w.project), made).unwrap();
    for file in [SC_PYTHON_FILTERED, SC_PYTHON_NORMALISED] {
        std::fs::write(Path::new(&w.project).join(file), "no real cells\n").unwrap();
    }

    let mut app = open(&w);
    let shown = &mut app;
    let mut own = None;
    wait_outside(
        shown,
        "the Guide's Python",
        Duration::from_secs(120),
        || {
            own = sessions(&w)
                .into_iter()
                .find(|s| s.guide && s.pending_runs == 0)
                .map(|s| s.id);
            own.is_some()
        },
    );
    shown.wait(Duration::from_secs(2)).unwrap();
    python_stand_in(&w, &own.unwrap());
    let all = |w: &World| STEPS.map(|id| stands(w, id).0);

    open_step(shown, &w.project, QUALITY, "id:guided-change");
    shown.press("id:guided-change").unwrap();
    wait_for(shown, "id:py-cutoffs-apply");
    shown.press("label:Remove doublets").unwrap();
    types(shown, "id:py-mito", "12");
    shown.press("id:py-cutoffs-apply").unwrap();
    wait_for(shown, "text:Run this step again to continue.");
    wait_record(shown, &w, "the changed cutoffs", |_| {
        all(&w) == [OutOfDate; 4]
    });
    shown.press(RUN).unwrap();
    stop(shown);
    says_whose_results(shown, "Most % mitochondrial and Remove doublets");
    wait_record(shown, &w, "the stop", |_| {
        all(&w) == [Done, Done, Warning, Done]
    });

    let normalise = GuidedStepId::Normalise;
    open_step(shown, &w.project, normalise, "id:guided-change");
    shown.press("id:guided-change").unwrap();
    wait_for(shown, "id:py-variable-genes");
    types(shown, "id:py-variable-genes", "3000");
    wait_record(shown, &w, "the changed choice", |_| {
        all(&w) == [Done, OutOfDate, OutOfDate, OutOfDate]
    });
    shown.press(RUN).unwrap();
    stop(shown);
    says_whose_results(shown, "Variable genes");
    wait_record(shown, &w, "the second stop", |_| {
        all(&w) == [Done, Done, Warning, Done]
    });
    open_step(
        shown,
        &w.project,
        GuidedStepId::Clusters,
        "id:guided-change",
    );
    shown.press("id:guided-change").unwrap();
    wait_for(shown, "id:py-resolution-set");
    shown.press("id:py-resolution-set").unwrap();
    wait_record(shown, &w, "the other step's choice", |_| {
        all(&w) == [Done, Done, OutOfDate, OutOfDate]
    });
    std::fs::remove_file(hold(&w)).unwrap();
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
        skips::went_on();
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
        skips::went_on();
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
