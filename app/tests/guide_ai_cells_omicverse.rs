//! An agent's run in a Python single-cell analysis with a real OmicVerse
//! (`docs/design/ai-guide-plan.md`, “Single-cell, in R and Python”,
//! Juanjose, 2026-12-22), on nsh's headless driver with the Codex stand-in
//! and 600 of PBMC3k's cells: Python's step pages are their own, so the Run
//! card has to be on them as well as in the conversation. Nothing runs until
//! the analyst presses Run on the Guide's page; then Quality check runs once,
//! and its page says who it ran for. That such a run leaves the files a run by
//! hand does is the daemon's `guided_python/agent_runs.rs`.
//!
//! Skips (with a message) unless `SANDHILL_TEST_OMICVERSE_ENV` names an
//! environment called sandhill-omicverse, which is only read, and as
//! `guide_ai_cells_python.rs` does. A file of its own, so its `HOME` is its
//! own process's.

#![cfg(target_os = "macos")]

use std::time::Duration;

use sandhill_proto::{GuidedStatus, GuidedStepId};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_peaks::{call, open_step, step, texts, wait_for, wait_record};
use support::guide_world::{omicverse_world, record};
use support::recovery;

#[test]
fn an_agents_python_step_waits_for_run_on_the_guides_page() {
    let Some(mut w) = omicverse_world("codex") else {
        return;
    };
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    let app = &mut app;
    wait_for(app, "id:guide-header");
    wait_for(app, "id:agent-composer");
    // Your samples reads the matrix by itself in OmicVerse's kernel, and
    // Continue keeps what it read.
    app.wait_until("Your samples to be read", Duration::from_secs(300), |s| {
        s.enabled("id:guided-continue").unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    app.press("id:guided-continue").unwrap();
    wait_record(app, &w, "Your samples", |analysis| {
        step(analysis, GuidedStepId::Samples).status == GuidedStatus::Done
    });
    open_step(app, &w.project, GuidedStepId::Quality, "id:guided-run");
    app.wait_until("Quality check to be ready", Duration::from_secs(120), |s| {
        s.enabled("id:guided-run").unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));

    let before = record(&w.project);
    call(app, "guide_run", &json!({"step": "quality"}));
    wait_for(app, "id:agents-pane >> id:guide-run-card");
    wait_for(app, "id:guide >> id:guide-run-card");
    let run = "id:guide >> id:guide-run-yes";
    app.wait_until("Run to be ready", Duration::from_secs(30), |s| {
        s.enabled(run).unwrap_or(false)
    })
    .unwrap();
    assert_eq!(record(&w.project), before);

    app.press(run).unwrap();
    app.wait_for_gone("id:guide-run-card", Duration::from_secs(15))
        .unwrap();
    wait_record(app, &w, "Quality check for the agent", |analysis| {
        let quality = step(analysis, GuidedStepId::Quality);
        matches!(quality.status, GuidedStatus::Done | GuidedStatus::Warning)
            && quality.history.len() == 1
    });
    let after = record(&w.project);
    let author = step(&after, GuidedStepId::Quality).history[0]
        .author
        .clone();
    assert_eq!(author.unwrap().agent, "Codex");
    wait_for(
        app,
        "id:guide >> id:guide-history >> text:/Run for Codex, approved by you/",
    );

    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
