//! Something else goes wrong in the window while a step runs for the AI:
//! the step still counts as run (`docs/design/ai-guide-plan.md`, “ChIP-seq
//! and CUT&RUN as built”, Juanjose, 2026-12-22). On nsh's headless driver
//! with the Claude Code stand-in and Quality check in real R.
//!
//! Needs what `guide_ai.rs` needs, and skips with a message as it does.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use sandhill_proto::{GUIDE_SUGGESTIONS, GuidedStepId};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_peaks::{call, open_step, pick_claude, step, texts, wait_for, wait_record};
use support::guide_world::{claude_world, record};
use support::recovery;

const COMPLETED: &str = r"text:/status\W+completed/";
const STOPPED: &str = r"text:/status\W+stopped/";

/// Holds the test's own R still, or lets it go on.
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

#[test]
fn a_step_that_ran_is_in_history_whatever_else_went_wrong() {
    let Some(mut w) = claude_world() else {
        return;
    };
    let root = w.dir.path().canonicalize().unwrap();
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    wait_for(&mut app, "id:agent-composer");
    open_step(&mut app, &w.project, GuidedStepId::Quality, "id:guided-run");
    app.wait_until(
        "the Guide to finish loading its counts",
        Duration::from_secs(90),
        |screen| screen.enabled("id:guided-run").unwrap_or(false),
    )
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    pick_claude(&mut app);
    call(
        &mut app,
        "guide_suggest",
        &json!({"step": "changed", "title": "Use edgeR", "reason": "To compare.",
                "changes": {"method": "edger"}}),
    );
    wait_for(&mut app, "text:/The suggestion is a card in the Guide/");
    call(&mut app, "guide_run", &json!({"step": "quality"}));
    let run = "id:agents-pane >> id:guide-run-yes";
    wait_for(&mut app, run);
    let before = record(&w.project);
    let lines = step(&before, GuidedStepId::Quality).history.len();

    // The step waits on R while Dismiss, on another step's page, can't be
    // recorded: the suggestions' file is gone.
    signal_r(&root, "-STOP");
    app.press(run).unwrap();
    app.wait_for_gone("id:guide-run-card", Duration::from_secs(30))
        .unwrap();
    std::fs::remove_file(Path::new(&w.project).join(GUIDE_SUGGESTIONS)).unwrap();
    let dismiss = "id:guide-suggestion-dismiss-s1";
    open_step(&mut app, &w.project, GuidedStepId::Changed, dismiss);
    app.press(dismiss).unwrap();
    let other = "text:/The suggestion couldn't be recorded/";
    wait_for(&mut app, other);
    assert_eq!(
        step(&record(&w.project), GuidedStepId::Quality).history,
        step(&before, GuidedStepId::Quality).history,
        "the step ended before the other error came"
    );
    signal_r(&root, "-CONT");

    // The agent hears how the run went, not what else went wrong.
    app.wait_until("the agent's answer", Duration::from_secs(90), |screen| {
        [COMPLETED, STOPPED]
            .iter()
            .any(|said| screen.matches(said).unwrap_or(false))
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    assert!(!app.screen().matches(STOPPED).unwrap(), "{}", texts(&app));
    wait_record(&mut app, &w, "Quality check in History", |analysis| {
        step(analysis, GuidedStepId::Quality).history.len() == lines + 1
    });
    let after = record(&w.project);
    let ran = step(&after, GuidedStepId::Quality).history.last().unwrap();
    assert_eq!(ran.author.as_ref().unwrap().agent, "Claude Code");
    assert!(ran.elapsed_ms.is_some());
    // What went wrong is still said.
    assert!(app.screen().matches(other).unwrap(), "{}", texts(&app));

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
