//! The AI in a Python single-cell analysis (`docs/design/ai-guide-plan.md`,
//! “Single-cell, in R and Python”, Juanjose, 2026-12-22), on nsh's headless
//! driver with the Claude Code stand-in. There is no OmicVerse here, so no
//! step runs, by hand or for the agent (`guide_ai_cells_omicverse.rs` has
//! one):
//!
//! - A step's page says who ran it.
//! - A request says what the step's page says is missing, and shows no card;
//!   Name the clusters is refused, and Plan refuses any.
//! - A notebook from the Guide is a Jupyter one: it opens, loads the
//!   markers' table with the project's Python, says when the table changed,
//!   and Run All brings it up to date, on a line its toolbar never covers.
//!   The analyst's click adds its figure to the report, and the Report step
//!   lists it.
//!
//! The kernel is the test Python, with a small stand-in for pandas. Needs
//! what `guide_ai.rs` needs and the local PBMC3k matrix, and skips with a
//! message as it does. Where a real OmicVerse is at hand, the daemon's
//! `guided_python/agent_runs.rs` compares an agent's runs with runs by hand.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{Call, GuidedLanguage, GuidedStepId};
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_peaks::{PNG, call, open_step, pick_claude, report, texts, wait_for};
use support::guide_world::{CELL_MARKERS, cells_world, record, try_call};
use support::recovery;

/// The notebook's line sits under its toolbar, clear of it: a notebook's
/// toolbar can float over what is below.
fn source_is_clear(app: &Headless) {
    let bounds = |selector: &str| app.screen().layout(selector).unwrap().unwrap().bounds;
    let toolbar = bounds("id:run-all");
    let line = bounds("id:guide-notebook-source");
    let bottom = toolbar.origin.y.0 + toolbar.size.height.0;
    assert!(line.origin.y.0 >= bottom, "{line:?} under {toolbar:?}");
}

#[test]
fn the_ai_works_beside_a_python_single_cell_guide() {
    let Some(mut w) = cells_world("claude", GuidedLanguage::Python) else {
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
    pick_claude(app);
    let before = record(&w.project);
    open_step(
        app,
        &w.project,
        GuidedStepId::Markers,
        "id:guide >> id:guide-history >> text:/Run by you/",
    );

    // The step's page says it too, so the answer is looked for in the
    // conversation.
    let missing = "Missing Python packages: omicverse";
    let names = "The analyst names the clusters and confirms every name";
    for (step, said) in [("quality", missing), ("names", names)] {
        call(app, "guide_run", &json!({"step": step}));
        wait_for(app, &format!("id:agents-pane >> text:/{said}/"));
        let card = app.screen().accessibility(Some("id:guide-run-card"));
        assert!(card.unwrap().is_none(), "{}", texts(app));
    }
    assert_eq!(record(&w.project), before);

    // A Jupyter notebook on the markers, in the project's Python.
    call(
        app,
        "guide_notebook",
        &json!({"name": "markers", "files": [CELL_MARKERS]}),
    );
    let from = "id:guide-notebook-source >> text:From the Guide";
    wait_for(app, from);
    wait_for(app, "id:run-all");
    source_is_clear(app);
    let folder = Path::new(&w.project).to_path_buf();
    let file = folder.join("notebooks/markers.ipynb");
    let notebook: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let code = notebook["cells"][1]["source"].to_string();
    assert!(code.contains("pd.read_csv("), "{code}");
    wait_for(app, "id:run-all");
    app.press("id:run-all").unwrap();
    call(
        app,
        "add_cell",
        &json!({"file": "notebooks/markers.ipynb", "run": true, "code": format!(
            "import base64\nfrom IPython.display import Image, display\n\
             assert guide_results[{CELL_MARKERS:?}][0][\"gene\"] == \"LYZ\"\n\
             display(Image(base64.b64decode(\"{PNG}\")))"
        )}),
    );
    wait_for(app, "id:guide-report-add");

    // The table changed while another notebook was open: this one says so
    // when it is shown again, until Run All.
    call(
        app,
        "guide_notebook",
        &json!({"name": "again", "files": [CELL_MARKERS]}),
    );
    app.wait_for_gone("id:guide-report-add", Duration::from_secs(30))
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    std::fs::write(
        folder.join(CELL_MARKERS),
        "cluster,gene,padj\n1,LYZ,0.0001\n2,CD79A,0.0002\n",
    )
    .unwrap();
    app.press("text:markers.ipynb >> nth=0").unwrap();
    wait_for(
        app,
        "id:guide-notebook-source >> text:From the Guide · Marker genes changed. Run All to bring this notebook up to date.",
    );
    wait_for(app, "id:run-all");
    source_is_clear(app);
    app.press("id:run-all").unwrap();
    wait_for(app, from);

    wait_for(app, "id:guide-report-add");
    app.press("id:guide-report-add").unwrap();
    app.type_text("id:guide-report-caption", "Markers of each cluster")
        .unwrap();
    app.press("id:guide-report-add-confirm").unwrap();
    app.wait_for_within("text:/Figure added to the report/", Duration::from_secs(30))
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    let figures = try_call(
        &w.socket,
        Call::GuideReportFigures {
            project: w.project.clone(),
        },
    )
    .unwrap();
    assert_eq!(figures[0]["caption"], "Markers of each cluster");
    let written = report(&w);
    assert!(written.contains("Markers of each cluster"));
    assert!(!written.contains("AI assistance contributed"), "{written}");

    app.press("id:guide-tab").unwrap();
    open_step(
        app,
        &w.project,
        GuidedStepId::Report,
        "id:guide-report-figures >> text:Markers of each cluster",
    );

    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
