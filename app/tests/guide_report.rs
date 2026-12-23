//! A notebook's figure added after the report was written puts the Report
//! out of date, as any step made from something that changed (Juanjose,
//! 2026-12-22), on nsh's headless driver with the Codex stand-in and a
//! plot in real R:
//!
//! - an analysis from before, its figure added since its report was
//!   written, opens with the report written;
//! - Add Figure says so where the figure is, and the Report step has the
//!   words and mark of the other steps out of date, with Write Again;
//! - Write Again puts the figure in the report and clears them, and so it
//!   goes with a figure removed.
//!
//! The count table is read once R has started, a while after the project
//! opens. R is held until a document is in front, opened by the agent or
//! brought back with the project's tabs: the table's tab then opens behind
//! it (Juanjose, 2026-12-23).
//!
//! Needs what `guide_ai.rs` needs, and skips with a message as it does.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{Call, GuidedStatus, GuidedStepId};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_held::{hold, r_waits_to_start};
use support::guide_peaks::{PNG, call, open_step, report, step, texts, wait_for, wait_record};
use support::guide_world::{World, record, step_index, try_call, world};
use support::recovery;

const REPORT: GuidedStepId = GuidedStepId::Report;
const TABLE: &str = "results/counts_deseq2_R1881_vs_Vehicle.csv";
const BEFORE: &str = "Added before this change";
const ADDED: &str = "Mean counts and fold changes";
const AGAIN: &str = "id:guided-footer >> text:Write the report again to finish.";

fn status(w: &World) -> GuidedStatus {
    step(&record(&w.project), REPORT).status
}

/// The Report's line in the step list says `words`.
fn rail_says(app: &mut Headless, w: &World, words: &str) {
    let rail = step_index(&record(&w.project), REPORT);
    wait_for(app, &format!("id:guided-step-{rail} >> text:{words}"));
}

/// The Report step says it is out of date; Write Again ends that.
fn write_again(app: &mut Headless, w: &World) -> String {
    rail_says(app, w, "Out of date: run it again");
    wait_for(app, AGAIN);
    wait_for(app, "id:guided-run >> text:Write Again");
    assert_eq!(status(w), GuidedStatus::OutOfDate);
    app.press("id:guided-run").unwrap();
    wait_record(app, w, "the report again", |analysis| {
        step(analysis, REPORT).status == GuidedStatus::Done
    });
    rail_says(app, w, "Report written");
    wait_for(app, "id:guided-footer >> text:Report written");
    let file = record(&w.project).report_file.unwrap();
    std::fs::read_to_string(Path::new(&w.project).join(file)).unwrap()
}

fn open(w: &World, daemon: &Path) -> Headless {
    let mut app = recovery::open(daemon, &w.home, &w.state, &w.project);
    wait_for(&mut app, "id:guide-tab");
    app
}

/// R goes on (`go`) with the document in front: the count table read, its
/// tab is there, and the document still in front.
fn table_opens_behind(app: &mut Headless, go: impl FnOnce()) {
    wait_for(app, "id:quarto-page");
    assert!(!app.screen().matches("id:data-tabs").unwrap());
    go();
    wait_for(app, "id:data-tabs >> text:/_counts$/");
    app.wait(Duration::from_millis(500)).unwrap();
    let front = app.screen().matches("id:quarto-page").unwrap();
    assert!(front, "the count table covers the document");
}

#[test]
fn a_figure_added_after_the_report_puts_it_out_of_date() {
    let Some(mut w) = world(true) else {
        return;
    };
    assert!(!report(&w).contains(BEFORE));
    let daemon = w.dir.app_daemon(&w.exe).unwrap();
    r_waits_to_start(&w);
    std::fs::write(hold(&w), "").unwrap();
    let mut app = open(&w, &daemon);
    wait_for(&mut app, "id:agent-composer");
    call(
        &mut app,
        "guide_notebook",
        &json!({"name": "comparison", "files": [TABLE]}),
    );
    table_opens_behind(&mut app, || std::fs::remove_file(hold(&w)).unwrap());
    try_call(
        &w.socket,
        Call::GuideReportAdd {
            project: w.project.clone(),
            notebook: "notebooks/comparison.qmd".into(),
            caption: BEFORE.into(),
            code: "plot(1)".into(),
            png: PNG.into(),
        },
    )
    .unwrap();
    assert_eq!(status(&w), GuidedStatus::OutOfDate);
    drop(app);
    // As a Sandhill from before left it: the figure was added since the
    // report, and nothing said so.
    let mut earlier = record(&w.project);
    let written = earlier.steps.iter_mut().find(|s| s.id == REPORT).unwrap();
    written.status = GuidedStatus::Done;
    std::fs::write(
        Path::new(&w.project).join(".sandhill/analysis.json"),
        serde_json::to_vec_pretty(&earlier).unwrap(),
    )
    .unwrap();
    // Its R answers nothing until the tabs are back.
    recovery::signal_r(w.dir.path(), "-STOP");
    let mut app = open(&w, &daemon);
    let app = &mut app;
    table_opens_behind(app, || recovery::signal_r(w.dir.path(), "-CONT"));
    let listed = format!("id:guide-report-figures >> text:{BEFORE}");
    app.press("id:guide-tab").unwrap();
    open_step(app, &w.project, REPORT, &listed);
    rail_says(app, &w, "Report written");
    wait_for(app, "id:guided-footer >> text:Report written");
    assert_eq!(status(&w), GuidedStatus::Done);

    // The analyst adds another, from a notebook of the Guide's.
    call(
        app,
        "guide_notebook",
        &json!({"name": "second", "files": [TABLE]}),
    );
    wait_for(app, "id:agent-code-target >> text:Code File");
    wait_for(app, "id:run-line-from-the-guide >> id:chunk-run");
    app.press("id:run-line-from-the-guide >> id:chunk-run")
        .unwrap();
    wait_for(app, "id:run-line-from-the-guide >> text:/Output/");
    call(
        app,
        "add_cell",
        &json!({"file": "notebooks/second.qmd", "run": true,
            "code": "plot(guide_results[[1]]$baseMean, guide_results[[1]]$log2FoldChange)"}),
    );
    wait_for(app, "id:guide-report-add");
    app.press("id:guide-report-add").unwrap();
    app.type_text("id:guide-report-caption", ADDED).unwrap();
    app.press("id:guide-report-add-confirm").unwrap();
    app.wait_for_within(
        "text:Figure added. Write the report again to include it.",
        Duration::from_secs(30),
    )
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));

    app.press("id:guide-tab").unwrap();
    let listed = format!("id:guide-report-figures >> text:{ADDED}");
    open_step(app, &w.project, REPORT, &listed);
    let written = write_again(app, &w);
    assert!(
        written.contains(ADDED) && written.contains(BEFORE),
        "{written}"
    );

    // Removed, it is still in the report until that is written again.
    app.press("id:guide-report-figures >> text:Remove >> nth=0")
        .unwrap();
    wait_for(app, &format!("text:Remove {BEFORE}?"));
    app.press("id:guide-report-figures >> text:Remove >> nth=0")
        .unwrap();
    let written = write_again(app, &w);
    assert!(
        written.contains(ADDED) && !written.contains(BEFORE),
        "{written}"
    );

    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
