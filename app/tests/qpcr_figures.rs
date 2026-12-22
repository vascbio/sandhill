//! RT-qPCR's pages show the figures their steps saved, as Western blot's do:
//! they stayed on “Loading…” because nothing read the pictures there
//! (Juanjose, 2026-12-22). On nsh's headless driver: Reference genes with
//! two saved pictures, then Compare groups run in real R from its button.
//!
//! Needs what `guide_ai_bench.rs` needs, with ggplot2 in R, and skips with a
//! message as it does.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::time::Duration;

use base64::Engine as _;
use nsh_testing::Headless;
use sandhill_proto::{GUIDED_RECORD, GuidedFigure, GuidedStepId};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::{alone, qpcr_world};
use support::guide_peaks::{open_step, step, texts, wait_for, wait_record};
use support::guide_world::record;
use support::recovery;

const COMPARE: GuidedStepId = GuidedStepId::CompareGroups;
const REFERENCES: GuidedStepId = GuidedStepId::ReferenceGenes;
/// A 1 × 1 PNG.
const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aPgAAAABJRU5ErkJggg==";

#[test]
fn rtqpcr_shows_the_figures_its_steps_saved() {
    let _alone = alone();
    let Some(mut w) = qpcr_world("codex") else {
        return;
    };
    let folder = Path::new(&w.project);
    let png = base64::engine::general_purpose::STANDARD
        .decode(PNG)
        .unwrap();
    std::fs::create_dir_all(folder.join("results/figures")).unwrap();
    let mut analysis = record(&w.project);
    let references = analysis
        .steps
        .iter_mut()
        .find(|step| step.id == REFERENCES)
        .unwrap();
    references.set_figures(
        ["reference-genes-by-sample", "reference-genes-stability"]
            .map(|name| {
                let file = format!("results/figures/{name}.png");
                std::fs::write(folder.join(&file), &png).unwrap();
                GuidedFigure {
                    label: name.replace('-', " "),
                    file,
                    plot: None,
                    table: None,
                }
            })
            .to_vec(),
    );
    std::fs::write(
        folder.join(GUIDED_RECORD),
        serde_json::to_string(&analysis).unwrap(),
    )
    .unwrap();

    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    open_step(&mut app, &w.project, REFERENCES, "id:guided-continue");
    shows_its_figures(&mut app, &w.project, REFERENCES);

    open_step(&mut app, &w.project, COMPARE, "id:guided-continue");
    app.press("id:guided-continue").unwrap();
    wait_record(&mut app, &w, "the groups compared", |analysis| {
        !step(analysis, COMPARE).figures.is_empty()
    });
    shows_its_figures(&mut app, &w.project, COMPARE);

    // A picture that was read opens in the plot window, not as a file.
    let first = step(&record(&w.project), COMPARE).figures[0].file.clone();
    app.press(&format!("id:guide-figure-{first}")).unwrap();
    wait_for(&mut app, "id:plot-zoom-card >> id:plot");

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// Each of the step's figures is on its page, and none still says Loading….
fn shows_its_figures(app: &mut Headless, project: &str, id: GuidedStepId) {
    let figures = step(&record(project), id).figures.clone();
    assert_eq!(figures.len(), 2, "{figures:?}");
    for figure in figures {
        let shown = format!("id:guide-figure-{}", figure.file);
        wait_for(app, &shown);
        app.wait_for_gone(
            &format!("{shown} >> text:Loading…"),
            Duration::from_secs(20),
        )
        .unwrap_or_else(|err| panic!("{}: {err}\n{}", figure.file, texts(app)));
    }
}
