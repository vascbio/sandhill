//! The AI works the RT-qPCR and Western blot Guides
//! (`docs/design/ai-guide-plan.md`, “RT-qPCR, Western blot and
//! immunofluorescence”, Juanjose, 2026-12-22), on nsh's headless driver with
//! the Claude Code and Codex stand-ins, which only use the test daemon's own
//! tools, sign in to nothing and contact no provider, and Compare groups in
//! real R (`support/guide_bench.rs` makes the analyses).
//!
//! Needs what `guide_ai.rs` needs, with ggplot2 in R, and skips with a
//! message as it does.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{BLOTS_SAMPLES, Call, GuidedStepId, QPCR_SAMPLES};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::{alone, blots_world, qpcr_world};
use support::guide_peaks::{
    call, open_step, outdated_report, pick_claude, report, runs_the_same, step, texts, wait_for,
    wait_record,
};
use support::guide_world::{World, record, try_call};
use support::recovery;

const COMPARE: GuidedStepId = GuidedStepId::CompareGroups;
const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aPgAAAABJRU5ErkJggg==";

#[test]
fn the_ai_works_the_rtqpcr_guide() {
    let _alone = alone();
    // Each world puts its own stand-in first on this process's PATH as it
    // opens, so both are made before either opens.
    let (Some(codex), Some(claude)) = (qpcr_world("codex"), qpcr_world("claude")) else {
        return;
    };
    after_a_run_by_hand(codex, "Codex", "qpcr-change");
    as_the_first_run(claude, "Claude Code", QPCR_SAMPLES);
}

#[test]
fn the_ai_works_the_western_blot_guide() {
    let _alone = alone();
    let (Some(codex), Some(claude)) = (blots_world("codex"), blots_world("claude")) else {
        return;
    };
    after_a_run_by_hand(claude, "Claude Code", "blots-change");
    as_the_first_run(codex, "Codex", BLOTS_SAMPLES);
}

fn open(w: &World, agent: &str) -> Headless {
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    wait_for(&mut app, "id:agent-composer");
    if agent == "Claude Code" {
        pick_claude(&mut app);
    }
    open_step(&mut app, &w.project, COMPARE, "id:guided-continue");
    app
}

fn no_card(app: &Headless) -> bool {
    app.screen()
        .accessibility(Some("id:guide-run-card"))
        .unwrap()
        .is_none()
}

/// - A step the analyst confirms is refused, with no card.
/// - Compare groups run for the agent leaves the same files, record and
///   `steps.R` as the run by hand before it, plus its line in History, its
///   note and its sentence in the report.
/// - While Change… is open, Run on the card waits; Don't Run leaves the
///   analysis as it was.
fn after_a_run_by_hand(mut w: World, agent: &str, change: &str) {
    let mut app = open(&w, agent);
    let before = record(&w.project);
    call(&mut app, "guide_run", &json!({"step": "samples"}));
    wait_for(
        &mut app,
        "text:/The analyst confirms the other steps in the Guide/",
    );
    assert!(no_card(&app));
    assert_eq!(record(&w.project), before);

    runs_the_same(
        &mut app,
        &w,
        agent,
        (COMPARE, "Compare groups"),
        "id:guided-continue",
        "run asked for by",
    );
    wait_for(&mut app, "id:guide >> id:guide-history");

    let before = record(&w.project);
    app.press(&format!("id:{change}-open")).unwrap();
    wait_for(&mut app, &format!("id:{change}"));
    call(&mut app, "guide_run", &json!({"step": COMPARE}));
    let run = "id:guide >> id:guide-run-yes";
    wait_for(&mut app, run);
    assert!(!app.screen().enabled(run).unwrap());
    app.press(&format!("id:{change}-cancel")).unwrap();
    app.wait_until("Run to be on again", Duration::from_secs(30), |screen| {
        screen.enabled(run).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    app.press("id:guide >> id:guide-run-no").unwrap();
    app.wait_for_gone("id:guide-run-card", Duration::from_secs(15))
        .unwrap();
    assert_eq!(record(&w.project), before);

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// - The first run is the agent's, from the card in the conversation: R
///   starts for it, and nothing ran before Run was pressed.
/// - A notebook loads the step's table, and its figure goes into the report.
fn as_the_first_run(mut w: World, agent: &str, table: &str) {
    let mut app = open(&w, agent);
    let before = record(&w.project);
    assert!(!report(&w).contains("AI assistance contributed"));
    call(&mut app, "guide_run", &json!({"step": COMPARE}));
    let run = "id:agents-pane >> id:guide-run-yes";
    wait_for(&mut app, "id:guide >> id:guide-run-card");
    app.wait_until("Run to be ready", Duration::from_secs(30), |screen| {
        screen.enabled(run).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    let waiting = record(&w.project);
    assert_eq!(step(&waiting, COMPARE), step(&before, COMPARE));
    app.press(run).unwrap();
    wait_record(&mut app, &w, "Compare groups for the agent", |analysis| {
        step(analysis, COMPARE).history.len() == 1
    });
    app.wait_for_gone("id:guide-run-card", Duration::from_secs(15))
        .unwrap();
    let after = record(&w.project);
    let ran = step(&after, COMPARE);
    assert_eq!(ran.history[0].author.as_ref().unwrap().agent, agent);
    assert!(ran.sentence.is_some() && !ran.figures.is_empty(), "{ran:?}");
    let written = report(&w);
    assert!(written.contains(&format!("Compare groups by {agent}")));
    assert!(written.contains("with the analyst’s approval"));

    call(
        &mut app,
        "guide_notebook",
        &json!({"name": "samples", "files": [table]}),
    );
    wait_for(&mut app, "id:guide-notebook-source");
    let source =
        std::fs::read_to_string(Path::new(&w.project).join("notebooks/samples.qmd")).unwrap();
    assert!(
        source.contains(table) && source.contains("read.delim"),
        "{source}"
    );
    try_call(
        &w.socket,
        Call::GuideReportAdd {
            project: w.project.clone(),
            notebook: "notebooks/samples.qmd".into(),
            caption: "Every sample’s value".into(),
            code: "hist(guide_results[[1]][[2]])".into(),
            png: PNG.into(),
        },
    )
    .unwrap();
    outdated_report(&w);
    app.press("id:guide-tab").unwrap();
    open_step(
        &mut app,
        &w.project,
        GuidedStepId::Report,
        "id:guide-report-figures >> text:Every sample’s value",
    );
    assert!(report(&w).contains("Every sample’s value"));

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
