//! RT-qPCR says what went wrong when R can't finish a step, in the footer
//! as Western blot does, and never leaves an older figure on the page as if
//! it were the new one (Juanjose, 2026-12-22). On nsh's headless driver with
//! real R: a folder can't be written to, R is killed or stopped while it
//! works, and there is no R.
//!
//! Needs what `qpcr_figures.rs` needs, and skips with a message as it does.

use std::io::Write as _;
use std::path::Path;
use std::process::Command;

use sandhill_proto::{GuidedStatus, GuidedStepId, QPCR_FOLD_CHANGES, QPCR_REFERENCE_CQ};

use crate::support;

use support::bench_errors::{
    Bench, End, FIGURES, NO_R, SAID, close, compare_groups_ends, compare_groups_ends_while_closed,
    drawn, on_page, open, options_draw_in_a_project_opened_again, r_gone,
};
use support::guide_bench::qpcr_world;
use support::guide_held::LONG;
use support::guide_peaks::{open_step, step, texts, wait_for, wait_record};
use support::guide_world::record;
use support::wait_outside;

const WELLS: GuidedStepId = GuidedStepId::WellChecks;
const REFERENCES: GuidedStepId = GuidedStepId::ReferenceGenes;
const DRAW: &str = "id:qpcr-draw-references";
const REFERENCES_DRAWN: &str = "text:Each reference gene, by group";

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

#[test]
fn a_figures_options_draw_in_a_project_opened_again() {
    options_draw_in_a_project_opened_again(&QPCR, (REFERENCES, DRAW, REFERENCES_DRAWN));
}

/// The new R of a project opened again reads those tables first: a step
/// pressed meanwhile waits for it. R stops at a table that the test has not
/// written yet.
#[test]
fn a_step_pressed_while_the_tables_are_read_runs_after() {
    let Some(w) = qpcr_world("codex") else {
        return;
    };
    let mut app = open(&w);
    open_step(&mut app, &w.project, REFERENCES, DRAW);
    app.press(DRAW).unwrap();
    drawn(&mut app, &w, REFERENCES);
    drop(app);
    r_gone(&w);

    let table = Path::new(&w.project).join(QPCR_REFERENCE_CQ);
    let aside = table.with_extension("aside");
    std::fs::rename(&table, &aside).unwrap();
    let made = Command::new("/usr/bin/mkfifo").arg(&table).status();
    assert!(made.unwrap().success());
    // Opened once R opens it.
    let pipe = table.clone();
    let opened = std::thread::spawn(move || std::fs::File::create(pipe).unwrap());
    let mut app = open(&w);
    open_step(&mut app, &w.project, WELLS, "id:guided-continue");
    wait_outside(&mut app, "R at the table", LONG, || opened.is_finished());
    app.press("id:guided-continue").unwrap();
    wait_record(&mut app, &w, "the older figure gone", |analysis| {
        step(analysis, REFERENCES).figures.is_empty()
    });
    std::fs::rename(&aside, &table).unwrap();
    let text = std::fs::read(&table).unwrap();
    opened.join().unwrap().write_all(&text).unwrap();
    drawn(&mut app, &w, REFERENCES);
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
