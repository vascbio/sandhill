//! The AI and the Guide with no agent signed in (`docs/design/ai-guide-plan.md`,
//! Juanjose, 2026-12-13, Q1321): the Guide is as it was, with no Ask AI
//! and no Guide chip, and the AI tab says how to sign in. On nsh's
//! headless driver, against a test-owned sandhilld and a temporary home
//! with IRkernel; a Codex stand-in is installed and never checked, which
//! counts as signed out. It signs in to nothing.
//!
//! Skips (with a message) unless sandhilld is built, R has IRkernel and
//! jsonlite and the test Python is there. A file of its own, so its `HOME`
//! is its own process's.

#![cfg(target_os = "macos")]

use std::time::Duration;

use sandhill_proto::GuidedStepId;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_world::{PCA, WARNING, record, step_index, world};
use support::recovery;

#[test]
fn with_no_agent_signed_in_the_guide_shows_no_ask_ai() {
    let Some(mut w) = world(false) else { return };
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    let wait = Duration::from_secs(120);
    let texts = |app: &nsh_testing::Headless| format!("{:?}", app.screen().texts());
    app.wait_for_within("id:guide-header", wait).unwrap();
    // The AI tab says how to sign in, as before.
    app.wait_for_within("id:agent-sign-in", wait)
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    let quality = step_index(&record(&w.project), GuidedStepId::Quality);
    let rail = format!("id:guided-step-{quality}");
    app.wait_for_within(&rail, wait).unwrap();
    let warning = format!("text:{WARNING}");
    let mut opened = false;
    for _ in 0..40 {
        app.press(&rail).unwrap();
        if app
            .wait_for_within(&warning, Duration::from_secs(3))
            .is_ok()
        {
            opened = true;
            break;
        }
    }
    assert!(opened, "{}", texts(&app));
    // The step with its figure and its warning, and nothing of the AI's.
    app.wait_for_within("text:PCA", wait).unwrap();
    let screen = app.screen();
    for entry in [
        "id:guide-ask-step".to_string(),
        format!("id:guide-ask-figure-{PCA}"),
        "id:guide-ask-check-0".to_string(),
        "id:agent-guide-chip".to_string(),
        "id:agent-provider-notice".to_string(),
    ] {
        assert!(!screen.matches(&entry).unwrap(), "{entry}\n{}", texts(&app));
    }
    assert!(!screen.shows("Ask AI"), "{}", texts(&app));

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
