//! The AI works the Bulk ATAC-seq Guide (`docs/design/ai-guide-plan.md`,
//! “Bulk ATAC-seq”, Juanjose, 2026-12-22), on nsh's headless driver with
//! the Claude Code and Codex stand-ins, which only use the test daemon's
//! own tools, sign in to nothing and contact no provider: the steps after
//! the peaks (`support/guide_peaks.rs` says what is checked), and suggested
//! cores, which wait on Find the peaks until its Start.
//!
//! Needs what `guide_ai.rs` needs, and skips with a message as it does.

#![cfg(target_os = "macos")]

use std::time::Duration;

use sandhill_proto::{Call, GuideSuggestionState, GuidedStatus, GuidedStepId};
use serde_json::Value;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::alone;
use support::guide_peaks::{call, more_cores, open_step, step, texts, wait_for, works};
use support::guide_world::{atac_world, record};
use support::recovery;

#[test]
fn the_ai_works_the_atac_guide() {
    let _alone = alone();
    // Each world puts its own stand-in first on this process's PATH as it
    // opens, so both are made before either opens.
    let (Some(codex), Some(claude)) = (atac_world("codex"), atac_world("claude")) else {
        return;
    };
    works(codex, "Codex");
    works(claude, "Claude Code");
}

/// Before the server's Start, suggested cores are a card on Find the
/// peaks, and Apply starts nothing.
#[test]
fn suggested_cores_wait_for_the_analysts_start() {
    let _alone = alone();
    let Some(mut w) = atac_world("codex") else {
        return;
    };
    let mut planned = record(&w.project);
    planned.inputs.clear();
    planned.reads.as_mut().unwrap().counts = None;
    for step in &mut planned.steps {
        if step.id != GuidedStepId::Reads {
            step.status = GuidedStatus::NotRun;
            step.outputs.clear();
        }
    }
    let _: Value = recovery::call(
        &w.socket,
        Call::GuidedSave {
            project: w.project.clone(),
            analysis: Box::new(planned),
        },
    );
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    wait_for(&mut app, "id:agent-composer");
    call(&mut app, "guide_suggest", &more_cores());
    wait_for(&mut app, "text:/The suggestion is a card in the Guide/");
    open_step(
        &mut app,
        &w.project,
        GuidedStepId::FindPeaks,
        "id:guide >> text:Use more cores",
    );
    let peaks = step(&record(&w.project), GuidedStepId::FindPeaks).clone();
    // The page first reads what the pipeline needs here.
    app.wait_until("Apply to be on", Duration::from_secs(90), |s| {
        s.enabled("id:guide-suggestion-apply-s1").unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    app.press("id:guide-suggestion-apply-s1").unwrap();
    app.wait_for_gone("text:Use more cores", Duration::from_secs(15))
        .unwrap();
    let mut decided = None;
    for _ in 0..100 {
        let kept: Vec<sandhill_proto::GuideSuggestion> = recovery::call(
            &w.socket,
            Call::GuideSuggestions {
                project: w.project.clone(),
            },
        );
        decided = kept.first().map(|suggestion| suggestion.state);
        if decided == Some(GuideSuggestionState::Applied) {
            break;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    assert_eq!(decided, Some(GuideSuggestionState::Applied));
    assert_eq!(step(&record(&w.project), GuidedStepId::FindPeaks), &peaks);

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
