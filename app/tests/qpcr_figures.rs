//! RT-qPCR's pages show the figures their steps saved, as Western blot's do:
//! they stayed on “Loading…” because nothing read the pictures there
//! (Juanjose, 2026-12-22). On nsh's headless driver: Reference genes with
//! two saved pictures, then Compare groups run in real R from its button.
//! With one or two reference genes, Reference genes draws the one figure it
//! can and says why the other isn't there.
//!
//! Needs what `guide_ai_bench.rs` needs, with ggplot2 in R, and skips with a
//! message as it does.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::time::Duration;

use base64::Engine as _;
use nsh_testing::Headless;
use sandhill_proto::{GUIDED_RECORD, GuidedFigure, GuidedStepId, QuickPlot};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::{alone, qpcr_two_references_world, qpcr_world};
use support::guide_peaks::{open_step, step, texts, wait_for, wait_record};
use support::guide_world::{World, record};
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
    shows_its_figures(&mut app, &w.project, REFERENCES, 2);

    open_step(&mut app, &w.project, COMPARE, "id:guided-continue");
    app.press("id:guided-continue").unwrap();
    wait_record(&mut app, &w, "the groups compared", |analysis| {
        !step(analysis, COMPARE).figures.is_empty()
    });
    shows_its_figures(&mut app, &w.project, COMPARE, 2);

    // A picture that was read opens in the plot window, not as a file.
    let first = step(&record(&w.project), COMPARE).figures[0].file.clone();
    app.press(&format!("id:guide-figure-{first}")).unwrap();
    wait_for(&mut app, "id:plot-zoom-card >> id:plot");

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

#[test]
fn one_reference_gene_shows_its_figure_and_why_there_is_no_other() {
    let _alone = alone();
    let Some(w) = qpcr_world("codex") else {
        return;
    };
    draws_what_it_can(w, "there is one here");
}

#[test]
fn two_reference_genes_show_their_figure_and_why_there_is_no_other() {
    let _alone = alone();
    let Some(w) = qpcr_two_references_world("codex") else {
        return;
    };
    draws_what_it_can(w, "there are two here");
}

/// Reference genes' button draws the Cq by group in real R, and the page
/// shows it with the reason the stability figure was skipped.
fn draws_what_it_can(mut w: World, genes: &str) {
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    open_step(&mut app, &w.project, REFERENCES, "id:qpcr-draw-references");
    app.press("id:qpcr-draw-references").unwrap();
    wait_record(&mut app, &w, "the figure drawn", |analysis| {
        !step(analysis, REFERENCES).figures.is_empty()
    });
    shows_its_figures(&mut app, &w.project, REFERENCES, 1);
    let kept = step(&record(&w.project), REFERENCES).clone();
    assert_eq!(kept.figures[0].plot, Some(QuickPlot::QpcrReferenceCq));
    wait_for(
        &mut app,
        &format!(
            "text:Stability figure skipped because it compares the reference genes with one another and needs three or more; {genes}."
        ),
    );
    assert!(!app.screen().matches("id:qpcr-draw-references").unwrap());

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// Each of the step's figures is on its page, and none still says Loading….
fn shows_its_figures(app: &mut Headless, project: &str, id: GuidedStepId, count: usize) {
    let figures = step(&record(project), id).figures.clone();
    assert_eq!(figures.len(), count, "{figures:?}");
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
