//! Python's single-cell Guide says what R's says about the AI, and keeps
//! its words inside their column (Juanjose, 2026-12-22), on nsh's headless
//! driver with the Codex stand-in:
//!
//! - Ask AI stands beside every step's title, and puts the step in the
//!   message box;
//! - the Report step's Methods name what the AI did, as `report.qmd` does;
//! - Pathways' line on its gene sets, and Name the clusters' on SCSA's
//!   database, fold inside the step, in a wide window and a narrow one.
//!
//! No step runs, so it needs no OmicVerse: the record says they ran. Needs
//! what `guide_ai_cells_python.rs` needs, and skips with a message as it
//! does.

#![cfg(target_os = "macos")]

use std::time::Duration;

use nsh_core::geometry::Points;
use nsh_core::prelude::*;
use nsh_testing::Headless;
use sandhill_proto::{Call, GuidedLanguage, GuidedStatus, GuidedStepId, QuickRequest};
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::alone;
use support::guide_peaks::{open_step, report, texts, wait_for};
use support::guide_world::{World, cells_world, record};
use support::recovery;

const METHODS: &str = "id:guide >> id:py-report-methods";

/// Every step up to Compare conditions has run by its record, Quality check
/// for Claude Code; Name the clusters only when they are not `unnamed`.
fn finished(w: &World, unnamed: bool) {
    let mut analysis = record(&w.project);
    for step in &mut analysis.steps {
        if matches!(step.id, GuidedStepId::Pathways | GuidedStepId::Report) {
            continue;
        }
        step.status = GuidedStatus::Done;
        if unnamed && step.id == GuidedStepId::Names {
            step.status = GuidedStatus::NotRun;
        }
        match step.id {
            GuidedStepId::Samples => step.facts = json!({"organism": "human"}),
            GuidedStepId::Quality => {
                step.methods = Some("Low-quality cells were removed.".into());
                step.history = serde_json::from_value(json!([{
                    "at_ms": 1_790_000_000_000_i64, "elapsed_ms": 4700,
                    "author": {"agent": "Claude Code", "conversation": "one"},
                }]))
                .unwrap();
            }
            GuidedStepId::Compare => {
                step.requests = vec![
                    serde_json::from_value::<QuickRequest>(json!({
                        "action": "sc_compare_python", "samples": [], "conditions": ["ctrl", "stim"],
                    }))
                    .unwrap(),
                ];
                step.facts = json!({"cell_types": [{
                    "cell_type": "B cells", "compared": true,
                    "comparisons": [{"higher": "stim", "lower": "ctrl", "up": 12, "down": 7}],
                }]});
            }
            _ => {}
        }
    }
    let _: Value = recovery::call(
        &w.socket,
        Call::GuidedSave {
            project: w.project.clone(),
            analysis: Box::new(analysis),
        },
    );
}

fn bounds(app: &Headless, selector: &str) -> Bounds<Points> {
    let at = app.screen().layout(selector).unwrap();
    at.unwrap_or_else(|| panic!("no {selector}\n{}", texts(app)))
        .bounds
}

/// The analysis open, with its Guide and the message box ready.
fn opened(unnamed: bool, test: impl FnOnce(&mut Headless, &World, &str)) {
    let _alone = alone();
    let Some(mut w) = cells_world("codex", GuidedLanguage::Python) else {
        return;
    };
    finished(&w, unnamed);
    let written = report(&w);
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    wait_for(&mut app, "id:agent-composer");
    test(&mut app, &w, &written);
    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

#[test]
fn the_report_step_shows_the_methods_of_its_report() {
    opened(false, |app, w, written| {
        open_step(app, &w.project, GuidedStepId::Report, METHODS);
        for sentence in [
            "Low-quality cells were removed.",
            "AI assistance contributed to the choices or run requests for Quality check by Claude Code, with the analyst’s approval and Sandhill’s Guide templates.",
        ] {
            assert_eq!(written.matches(sentence).count(), 1, "{sentence}");
            let shown = app
                .screen()
                .matches(&format!("{METHODS} >> text:{sentence}"));
            assert!(shown.unwrap(), "{sentence}\n{}", texts(app));
        }
    });
}

/// On the title's line, at its end.
#[test]
fn ask_ai_stands_beside_every_steps_title() {
    opened(false, |app, w, _| {
        for step in record(&w.project).step_order().iter().copied() {
            let title = format!("id:guide-page >> text:{} >> nth=0", step.label());
            open_step(app, &w.project, step, &title);
            let ask = "id:guide-page >> id:guide-ask-step";
            let (title, ask) = (bounds(app, &title), bounds(app, ask));
            assert!(
                ask.origin.x.0 >= title.origin.x.0 + title.size.width.0
                    && ask.origin.y.0 < title.origin.y.0 + title.size.height.0
                    && title.origin.y.0 < ask.origin.y.0 + ask.size.height.0,
                "{step:?}: {ask:?} beside {title:?}"
            );
        }
        app.press("id:guide-page >> id:guide-ask-step").unwrap();
        wait_for(app, "id:agent-refs >> text:Guide · Report");
    });
}

/// The line `id` says `words`, whole and inside the step, in a wide window
/// and in a narrow one, where it folds.
fn folds(app: &mut Headless, id: &str, words: &str) {
    for width in [1650.0, 1100.0] {
        app.set_viewport(size(px(width), px(962.0))).unwrap();
        app.wait(Duration::from_millis(500)).unwrap();
        let words = bounds(app, &format!("id:guide-page >> id:{id} >> text:/{words}/"));
        let page = bounds(app, "id:guide-page");
        let right = |b: Bounds<Points>| b.origin.x.0 + b.size.width.0;
        assert!(
            right(words) <= right(page),
            "{width}: {words:?} in {page:?}"
        );
        assert!(width > 1100.0 || words.size.height.0 > 25.0, "{words:?}");
    }
}

#[test]
fn the_line_on_the_gene_sets_stays_in_the_step() {
    opened(false, |app, w, _| {
        let line = "id:guide-page >> id:py-genesets-line";
        open_step(app, &w.project, GuidedStepId::Pathways, line);
        folds(
            app,
            "py-genesets-line",
            "so the report can run again offline",
        );
    });
}

#[test]
fn the_line_on_scsas_database_stays_in_the_step() {
    opened(true, |app, w, _| {
        let line = "id:guide-page >> id:py-database-line";
        open_step(app, &w.project, GuidedStepId::Names, line);
        folds(app, "py-database-line", "so it works offline afterwards");
    });
}
