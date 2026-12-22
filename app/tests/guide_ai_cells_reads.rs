//! A Python single-cell analysis that starts from FASTQ files
//! (`docs/design/ai-guide-plan.md`, “Single-cell, in R and Python”,
//! Juanjose, 2026-12-22), on nsh's headless driver with the Codex stand-in:
//!
//! - Your reads, Count the reads and Read quality show the page R's have. They were blank
//!   in Python, whose other steps have pages of their own.
//! - The agent suggests the cores of the count and can't start it. Its card
//!   is on Count the reads; Apply takes the cores and starts nothing.
//!
//! The reads are two small libraries of `tests/fixtures`; nothing is counted.
//! Needs what `guide_ai.rs` needs, and skips with a message as it does.

#![cfg(target_os = "macos")]

use std::time::Duration;

use sandhill_proto::{Call, GuideSuggestion, GuideSuggestionState, GuidedStepId};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_peaks::{call, open_step, texts, wait_for};
use support::guide_world::{cell_reads_world, record};
use support::recovery;

#[test]
fn an_agents_cores_wait_on_a_python_analysis_count_page() {
    let Some(mut w) = cell_reads_world("codex") else {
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
    // The page's table of libraries, by the samples' names.
    open_step(
        app,
        &w.project,
        GuidedStepId::Reads,
        "id:guide >> text:Lanes",
    );
    open_step(
        app,
        &w.project,
        GuidedStepId::ReadQuality,
        "id:guide >> text:Read quality shows once the reads are counted.",
    );
    let before = record(&w.project);

    call(app, "guide_run", &json!({"step": "count-reads"}));
    wait_for(app, "text:/Start on a server stays with the analyst/");
    call(
        app,
        "guide_suggest",
        &json!({"step": "count-reads", "title": "Use fewer cores",
                "reason": "Leaves room for other work.", "changes": {"cores": 2}}),
    );
    wait_for(app, "text:/The suggestion is a card in the Guide/");
    open_step(
        app,
        &w.project,
        GuidedStepId::CountReads,
        "id:guide >> text:Use fewer cores",
    );
    // The page first reads what the count needs here.
    app.wait_until("Apply to be on", Duration::from_secs(90), |s| {
        s.enabled("id:guide-suggestion-apply-s1").unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    app.press("id:guide-suggestion-apply-s1").unwrap();
    app.wait_for_gone("text:Use fewer cores", Duration::from_secs(15))
        .unwrap();
    wait_for(app, "id:guide >> text:/On this Mac, with 2 of its/");
    let mut decided = None;
    for _ in 0..100 {
        let kept: Vec<GuideSuggestion> = recovery::call(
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
    assert_eq!(record(&w.project), before);

    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
