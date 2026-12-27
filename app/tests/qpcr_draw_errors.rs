//! RT-qPCR says what went wrong when R can't finish a step, in the footer
//! as Western blot does, and never leaves an older figure on the page as if
//! it were the new one (Juanjose, 2026-12-22). On nsh's headless driver with
//! real R: a folder can't be written to, R is killed or stopped while it
//! works, and there is no R.
//!
//! Needs what `qpcr_figures.rs` needs, and skips with a message as it does.

use std::path::Path;
use std::time::{Duration, Instant};

use sandhill_proto::{GuidedStatus, GuidedStepId, QPCR_FOLD_CHANGES};

use crate::support;

use support::bench_errors::{
    Bench, COMPARE, End, FIGURES, NO_R, SAID, close, compare_groups_ends,
    compare_groups_ends_while_closed, drawn, on_page, open, press_once_on, signal_r,
};
use support::guide_bench::qpcr_world;
use support::guide_held::{LONG, sessions};
use support::guide_peaks::{open_step, step, texts, wait_for};
use support::guide_world::record;

const WELLS: GuidedStepId = GuidedStepId::WellChecks;
const REFERENCES: GuidedStepId = GuidedStepId::ReferenceGenes;
const DRAW: &str = "id:qpcr-draw-references";

const QPCR: Bench = Bench {
    world: qpcr_world,
    name: "qpcr",
    earlier: (WELLS, "id:guided-continue"),
    settled: "id:qpcr-change-open",
    stays: "id:qpcr-efficiency",
    choose: ("qpcr-change-pairs", "Every pair of groups (Tukey’s)"),
    chosen: |comparison| comparison.pairs.len() == 1,
};

#[test]
fn compare_groups_says_why_its_figures_were_not_drawn() {
    compare_groups_ends(&QPCR, End::Shut(FIGURES));
}

#[test]
fn compare_groups_says_why_its_table_was_not_saved() {
    compare_groups_ends(&QPCR, End::Shut(QPCR_FOLD_CHANGES));
}

#[test]
fn compare_groups_says_when_r_stopped() {
    compare_groups_ends(&QPCR, End::Killed);
}

#[test]
fn compare_groups_can_be_stopped() {
    compare_groups_ends(&QPCR, End::Halted);
}

/// The background program carries the run: what it leaves with the project
/// closed is what it leaves on the page (Juanjose, 2026-12-23,
/// `docs/design/done/guide-background-plan.md`, phase 3).
#[test]
fn a_figure_not_drawn_while_the_project_is_closed_is_told() {
    compare_groups_ends_while_closed(&QPCR, End::Shut(FIGURES));
}

#[test]
fn a_table_not_saved_while_the_project_is_closed_is_told() {
    compare_groups_ends_while_closed(&QPCR, End::Shut(QPCR_FOLD_CHANGES));
}

#[test]
fn r_stopped_while_the_project_is_closed_is_told() {
    compare_groups_ends_while_closed(&QPCR, End::Killed);
}

#[test]
fn stopped_with_the_project_compare_groups_is_put_away() {
    compare_groups_ends_while_closed(&QPCR, End::Halted);
}

/// A project opened again has a new R, without the tables that the figures
/// on the page were drawn from: Options… of a figure draws all the same
/// (Juanjose, 2026-12-26).
#[test]
fn a_figures_options_draw_in_a_project_opened_again() {
    let Some(w) = qpcr_world("codex") else {
        return;
    };
    let mut app = open(&w);
    open_step(&mut app, &w.project, COMPARE, "id:guided-continue");
    app.press("id:guided-continue").unwrap();
    drawn(&mut app, &w, COMPARE);
    wait_for(&mut app, QPCR.settled);
    drop(app);
    signal_r(&w, "-KILL");
    let start = Instant::now();
    while !sessions(&w).is_empty() {
        assert!(start.elapsed() < LONG, "the R never went");
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut app = open(&w);
    open_step(&mut app, &w.project, COMPARE, QPCR.settled);
    let ready = |screen: &nsh_testing::Screen| {
        screen.enabled("id:figure-options-keep").unwrap_or(false)
            && !screen.shows("Drawing…")
            && !screen.shows("Waiting for R…")
    };
    for figure in &step(&record(&w.project), COMPARE).figures {
        let options = format!("id:figure-options-open-{}", figure.file);
        press_once_on(&mut app, &options);
        wait_for(&mut app, "id:figure-options-picture");
        app.wait_until("the options drawn", LONG, ready)
            .unwrap_or_else(|err| panic!("{}: {err}\n{}", figure.file, texts(&app)));
        // The tables read back from the project draw the same picture.
        let folder = Path::new(&w.project);
        let name = Path::new(&figure.file).file_name().unwrap();
        let preview = folder.join(".sandhill/figure-preview").join(name);
        assert!(
            std::fs::read(preview).unwrap() == std::fs::read(folder.join(&figure.file)).unwrap(),
            "{} is drawn differently",
            figure.file
        );
        press_once_on(&mut app, "id:figure-options-cancel");
        app.wait_for_gone("id:figure-options-picture", LONG)
            .unwrap();
    }
    close(app, w);
}

/// Reference genes draws again after Replicates and blanks and ends as
/// `end` says: the figure of the wells as they were goes, the footer has the
/// reason, and Draw the Figure draws. The numbers are the step's own and
/// stand.
fn reference_genes_ends(end: End) {
    let Some(w) = qpcr_world("codex") else {
        return;
    };
    let mut app = open(&w);
    open_step(&mut app, &w.project, REFERENCES, DRAW);
    app.press(DRAW).unwrap();
    let older = drawn(&mut app, &w, REFERENCES);

    end.before(&w);
    open_step(&mut app, &w.project, WELLS, "id:guided-continue");
    app.press("id:guided-continue").unwrap();
    end.now(&mut app, &w);
    assert!(!on_page(&app, &older), "{}", texts(&app));
    if let End::Shut(_) = end {
        // Under the pointer, the whole of it: the footer has room for one line.
        app.hover(SAID).unwrap();
        wait_for(&mut app, &format!("{SAID} >> nth=1"));
        app.hover(DRAW).unwrap();
    }
    let kept = record(&w.project);
    assert!(matches!(
        step(&kept, REFERENCES).status,
        GuidedStatus::Done | GuidedStatus::Warning
    ));
    assert_eq!(step(&kept, REFERENCES).figures, []);

    // Still so when the page is left and opened again.
    open_step(&mut app, &w.project, WELLS, "id:guided-continue");
    open_step(&mut app, &w.project, REFERENCES, DRAW);
    assert!(!on_page(&app, &older), "{}", texts(&app));

    end.over(&w);
    app.press(DRAW).unwrap();
    drawn(&mut app, &w, REFERENCES);
    assert!(!app.screen().matches(SAID).unwrap(), "{}", texts(&app));
    wait_for(&mut app, "id:guided-continue");
    close(app, w);
}

#[test]
fn reference_genes_says_why_its_figure_was_not_drawn() {
    reference_genes_ends(End::Shut(FIGURES));
}

#[test]
fn reference_genes_says_when_r_stopped() {
    reference_genes_ends(End::Killed);
}

#[test]
fn reference_genes_can_be_stopped_while_it_draws() {
    reference_genes_ends(End::Halted);
}

/// No R on the device: the footer says so instead of nothing, with the way
/// to R and Python.
#[test]
fn reference_genes_says_when_there_is_no_r() {
    let Some(w) = qpcr_world("codex") else {
        return;
    };
    std::fs::remove_file(w.home.join("jupyter/kernels/ir/kernel.json")).unwrap();
    let mut app = open(&w);
    open_step(&mut app, &w.project, REFERENCES, DRAW);
    app.press(DRAW).unwrap();
    wait_for(&mut app, NO_R);
    wait_for(&mut app, "id:guided-open-ready");
    close(app, w);
}
