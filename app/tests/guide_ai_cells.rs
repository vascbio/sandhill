//! The AI works the single-cell Guide in R (`docs/design/ai-guide-plan.md`,
//! “Single-cell, in R and Python”, Juanjose, 2026-12-22), on nsh's headless
//! driver, with the Codex stand-in and 600 of PBMC3k's cells in real R:
//!
//! - What its pages would not run is refused with why, and shows no card:
//!   Name the clusters, a request that passes over it, a step before the
//!   ones it reads from, changes, and a step whose choices are open.
//! - Choices opened after the agent asked keep the card's Run off, and say
//!   what to finish.
//! - Quality check run for the agent leaves what the run by hand before it
//!   left, plus its line in History and its note in `steps.R`.
//! - One Run runs Quality check to Markers, and History says the choice
//!   that changed. The names are the analyst's; one condition is refused.
//! - A notebook loads the markers and the saved cells, says when they
//!   changed, and Run All brings it up to date. Its figure is listed in the
//!   Report step.
//!
//! Needs what `guide_ai.rs` needs, the single-cell packages and the local
//! PBMC3k matrix, and skips with a message as it does. R's installed
//! libraries are only read.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{Call, GuidedLanguage, GuidedStatus, GuidedStepId};
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_peaks::{
    PNG, call, open_step, report, runs_the_same, step, texts, wait_for, wait_record,
};
use support::guide_world::{World, cells_world, record, try_call};
use support::recovery;

fn no_card(app: &Headless) {
    let card = app.screen().accessibility(Some("id:guide-run-card"));
    assert!(card.unwrap().is_none(), "{}", texts(app));
}

/// The step's Run is on: the Guide has read what it needs.
fn wait_run(app: &mut Headless) {
    app.wait_until("the step to be ready", Duration::from_secs(120), |screen| {
        screen.enabled("id:guided-run").unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
}

/// The step open on the page has run `times` times and its page is free.
fn wait_ran(app: &mut Headless, w: &World, id: GuidedStepId, times: usize) {
    wait_record(app, w, &format!("{id:?} {times} times"), |analysis| {
        let step = step(analysis, id);
        step.history.len() == times
            && matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning)
    });
}

#[test]
fn the_ai_works_the_single_cell_guide_in_r() {
    let Some(mut w) = cells_world("codex", GuidedLanguage::R) else {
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
    wait_for(app, "text:Every sample has raw counts.");
    wait_for(app, "text:Ready to continue");
    app.press("id:guided-continue").unwrap();
    wait_for(app, "id:guided-run >> text:Run the Quality Check");
    wait_run(app);

    // Refused as the pages would, with no card and nothing changed.
    let before = record(&w.project);
    let refused = |app: &mut Headless, arguments: Value, said: &str| {
        call(app, "guide_run", &arguments);
        wait_for(app, said);
        no_card(app);
    };
    refused(
        app,
        json!({"step": "names"}),
        "text:/The analyst names the clusters and confirms every name/",
    );
    refused(
        app,
        json!({"step": "quality", "then": ["clusters", "markers", "compare"]}),
        "text:/Name the clusters comes before Compare conditions/",
    );
    refused(
        app,
        json!({"step": "markers"}),
        "text:/Finish the earlier steps first/",
    );
    app.press("id:guided-change").unwrap();
    wait_for(app, "id:sc-cutoffs-apply");
    refused(
        app,
        json!({"step": "quality"}),
        "text:/Quality check has its choices open in the Guide/",
    );
    app.press("id:guided-change").unwrap();
    app.wait_for_gone("id:sc-cutoffs-apply", Duration::from_secs(15))
        .unwrap();
    assert_eq!(record(&w.project), before);

    // Choices opened after it asked: Run waits for them.
    call(
        app,
        "guide_run",
        &json!({"step": "quality", "then": ["clusters", "markers"]}),
    );
    wait_for(
        app,
        "id:agents-pane >> text:Codex wants to run Quality check",
    );
    wait_for(
        app,
        "id:agents-pane >> text:Then runs Clusters, Marker genes.",
    );
    let run = "id:agents-pane >> id:guide-run-yes";
    app.wait_until("Run to be ready", Duration::from_secs(30), |screen| {
        screen.enabled(run).unwrap_or(false)
    })
    .unwrap();
    app.press("id:guided-change").unwrap();
    wait_for(
        app,
        "id:agents-pane >> text:/Apply or cancel them there first/",
    );
    assert!(!app.screen().enabled(run).unwrap());
    app.press("id:guided-change").unwrap();
    app.wait_until("Run to be back", Duration::from_secs(30), |screen| {
        screen.enabled(run).unwrap_or(false)
    })
    .unwrap();
    app.press("id:agents-pane >> id:guide-run-no").unwrap();
    app.wait_for_gone("id:guide-run-card", Duration::from_secs(15))
        .unwrap();
    assert_eq!(record(&w.project), before);

    runs_the_same(
        app,
        &w,
        "Codex",
        (GuidedStepId::Quality, "Quality check"),
        "id:guided-run",
        "run asked for by",
    );

    // One card to Markers, on a choice the analyst changed since.
    app.press("id:guided-change").unwrap();
    app.press("label:Remove doublets").unwrap();
    app.press("id:sc-cutoffs-apply").unwrap();
    app.wait_for_gone("id:sc-cutoffs-apply", Duration::from_secs(15))
        .unwrap();
    call(
        app,
        "guide_run",
        &json!({"step": "quality", "then": ["clusters", "markers"]}),
    );
    wait_for(app, run);
    app.wait_until("Run to be ready", Duration::from_secs(30), |screen| {
        screen.enabled(run).unwrap_or(false)
    })
    .unwrap();
    app.press(run).unwrap();
    wait_ran(app, &w, GuidedStepId::Markers, 1);
    let ran = record(&w.project);
    for id in [
        GuidedStepId::Quality,
        GuidedStepId::Clusters,
        GuidedStepId::Markers,
    ] {
        let last = step(&ran, id).history.last().unwrap();
        assert_eq!(last.author.as_ref().unwrap().agent, "Codex", "{id:?}");
        assert!(last.elapsed_ms.is_some(), "{id:?}");
    }
    let changes = &step(&ran, GuidedStepId::Quality).history[2].changes;
    let [change] = changes.as_slice() else {
        panic!("one choice changed: {changes:?}");
    };
    assert_eq!(
        (
            change.label.as_str(),
            change.from.as_deref(),
            change.to.as_str()
        ),
        ("Remove doublets", Some("On"), "Off")
    );

    // The analyst's names, typed in the Guide; then one condition is too
    // few to compare, as its page says.
    open_step(app, &w.project, GuidedStepId::Names, "id:sc-name-1");
    app.type_text("id:sc-name-1", "T cell").unwrap();
    wait_run(app);
    app.press("id:guided-run").unwrap();
    wait_ran(app, &w, GuidedStepId::Names, 1);
    let named = record(&w.project);
    let by_hand = &step(&named, GuidedStepId::Names).history[0];
    assert!(by_hand.author.is_none());
    refused(app, json!({"step": "compare"}), "text:/one condition/");
    assert_eq!(record(&w.project), named);

    // A notebook on the markers and the cells.
    call(
        app,
        "guide_notebook",
        &json!({"name": "markers", "files": ["results/sc_markers.csv", "results/sc_clustered.rds"]}),
    );
    wait_for(app, "id:quarto-page");
    let from = "id:guide-notebook-source >> text:From the Guide";
    wait_for(app, from);
    let folder = Path::new(&w.project).to_path_buf();
    let source = std::fs::read_to_string(folder.join("notebooks/markers.qmd")).unwrap();
    for words in ["read.csv(", "readRDS(", "# Marker genes ·", "# Clusters ·"] {
        assert!(source.contains(words), "{words}\n{source}");
    }
    try_call(
        &w.socket,
        Call::GuideReportAdd {
            project: w.project.clone(),
            notebook: "notebooks/markers.qmd".into(),
            caption: "Marker genes in each cluster".into(),
            code: "table(guide_results[[1]]$cluster)".into(),
            png: PNG.into(),
        },
    )
    .unwrap();

    // Markers found again: the notebook says so until Run All.
    app.press("id:guide-tab").unwrap();
    open_step(app, &w.project, GuidedStepId::Markers, "id:guided-run");
    wait_run(app);
    app.press("id:guided-run").unwrap();
    wait_ran(app, &w, GuidedStepId::Markers, 2);
    app.press("text:markers.qmd >> nth=0").unwrap();
    wait_for(
        app,
        "id:guide-notebook-source >> text:From the Guide · Marker genes changed. Run All to bring this notebook up to date.",
    );
    wait_for(app, "id:run-all");
    app.press("id:run-all").unwrap();
    wait_for(app, from);

    app.press("id:guide-tab").unwrap();
    open_step(
        app,
        &w.project,
        GuidedStepId::Report,
        "id:guide-report-figures >> text:Marker genes in each cluster",
    );
    let written = report(&w);
    for words in [
        "Marker genes in each cluster",
        "Quality check by Codex",
        "Clusters by Codex",
        "with the analyst’s approval",
    ] {
        assert!(written.contains(words), "{words}\n{written}");
    }

    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
