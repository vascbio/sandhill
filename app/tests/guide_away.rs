//! A step still running in the Guide while another project is in front
//! (Juanjose, 2026-12-22), on nsh's headless driver with single-cell's
//! Quality check in real R. Coming back, by the project's capsule in the
//! title bar, the Guide says what is true:
//!
//! - still running, and Stop still stops it;
//! - done while away, with its line in History;
//! - R stopped while away: the step says it didn't finish, and runs again.
//!
//! Each project has a window body and a workbench of its own, kept while
//! it is open, so the run goes on with its own project whatever is in
//! front. That is so for every Guide, and the tests of the others run a step
//! by hand the same way (`guide_peaks::runs_the_same`).
//!
//! Needs what `guide_ai_cells.rs` needs, and skips with a message as it
//! does. R's installed libraries are only read.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{GuidedLanguage, GuidedStatus, GuidedStepId};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_peaks::{
    come_back, go_elsewhere, open_elsewhere, step, texts, wait_for, wait_record,
};
use support::guide_world::{World, cells_world, record};
use support::recovery;

const RUN: &str = "id:guided-run";

/// Signals the test's own R.
fn signal_r(root: &Path, signal: &str) {
    let listed = Command::new("/bin/ps")
        .args(["-ww", "-axo", "pid=,command="])
        .output()
        .unwrap();
    let root = root.to_string_lossy();
    let found: Vec<String> = String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter(|line| line.contains(&*root) && line.contains("IRkernel::main()"))
        .filter_map(|line| line.split_whitespace().next().map(str::to_string))
        .collect();
    assert!(!found.is_empty(), "the test's R is not running");
    let sent = Command::new("/bin/kill")
        .arg(signal)
        .args(&found)
        .status()
        .unwrap();
    assert!(sent.success());
}

/// The step's Run is on: the Guide has read what it needs.
fn wait_run(app: &mut Headless) {
    app.wait_until("the step to be ready", Duration::from_secs(120), |screen| {
        screen.enabled(RUN).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
}

/// Quality check started and R held still in the middle of it, so it is
/// sure to be running when the other project comes to the front.
fn start_and_leave(app: &mut Headless, w: &World, root: &Path) {
    wait_run(app);
    app.press(RUN).unwrap();
    recovery::wait_session(app, &w.socket, &w.project, "running the step", |s| {
        s.pending_runs > 0
            && recovery::latest_run(&w.socket, s)
                .is_some_and(|run| run.finished_ms.is_none() && run.code.contains("sc_quality"))
    });
    signal_r(root, "-STOP");
    wait_for(app, "id:guided-stop");
    go_elsewhere(app);
}

fn quality(w: &World) -> (GuidedStatus, usize) {
    let analysis = record(&w.project);
    let quality = step(&analysis, GuidedStepId::Quality);
    (quality.status, quality.history.len())
}

#[test]
fn a_running_step_is_told_truly_after_another_project_was_in_front() {
    let Some(mut w) = cells_world("codex", GuidedLanguage::R) else {
        return;
    };
    let root = w.dir.path().canonicalize().unwrap();
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    let app = &mut app;
    wait_for(app, "text:Every sample has raw counts.");
    wait_for(app, "text:Ready to continue");
    app.press("id:guided-continue").unwrap();
    wait_run(app);
    open_elsewhere(app, &w);

    // Still running: Stop works, and says how long it ran.
    start_and_leave(app, &w, &root);
    app.wait(Duration::from_secs(2)).unwrap();
    come_back(app, &w);
    wait_for(app, "id:guided-step-running");
    wait_for(app, "id:guided-stop");
    app.press("id:guided-stop").unwrap();
    wait_for(app, "id:guided-stop-confirm");
    app.press("id:guided-stop-confirm").unwrap();
    wait_for(app, "text:Stopping…");
    signal_r(&root, "-CONT");
    wait_for(app, "text:/^Stopped after /");
    assert_eq!(quality(&w), (GuidedStatus::NotRun, 0));

    // Done while away.
    start_and_leave(app, &w, &root);
    signal_r(&root, "-CONT");
    wait_record(app, &w, "Quality check while away", |analysis| {
        step(analysis, GuidedStepId::Quality).history.len() == 1
    });
    assert!(app.screen().layout("id:guide-header").unwrap().is_none());
    come_back(app, &w);
    wait_for(app, "text:Ready to continue");
    let (status, _) = quality(&w);
    assert!(matches!(status, GuidedStatus::Done | GuidedStatus::Warning));

    // R stopped while away: the last results stay, and Run finishes it.
    start_and_leave(app, &w, &root);
    signal_r(&root, "-KILL");
    app.wait(Duration::from_secs(3)).unwrap();
    come_back(app, &w);
    wait_for(app, "text:R stopped, so this step didn't finish.");
    assert_eq!(quality(&w).1, 1);
    wait_run(app);
    app.press(RUN).unwrap();
    wait_record(app, &w, "Quality check after R stopped", |analysis| {
        step(analysis, GuidedStepId::Quality).history.len() == 2
    });

    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
