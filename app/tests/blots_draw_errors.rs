//! Western blot says what went wrong when R can't finish a step, and never
//! leaves what R made before on the page as if it were the new result
//! (Juanjose, 2026-12-22), as RT-qPCR does (`qpcr_draw_errors.rs`). The blot
//! for a figure and Normalise's numbers aren't R's and stay.
//!
//! Needs what `qpcr_figures.rs` needs, and skips with a message as it does.

#![cfg(target_os = "macos")]

use sandhill_proto::{BLOTS_COMPARE, GuidedStatus, GuidedStepId, ImageGroupTest};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::bench_errors::{
    BLOTS_SETTLED, Bench, COMPARE, End, FIGURES, NO_R, SAID, close, compare_groups_ends,
    compare_groups_ends_while_closed, drawn, on_page, open,
};
use support::guide_bench::{alone, blots_measured_world, blots_to_normalise_world};
use support::guide_peaks::{open_step, step, texts, wait_for, wait_record};
use support::guide_world::record;

const SAMPLES: GuidedStepId = GuidedStepId::Samples;
const NORMALISE: GuidedStepId = GuidedStepId::Normalise;
const NOTHING: &str = "id:blots-divide >> text:Nothing";
const TOTAL: &str = "id:blots-divide >> text:Total protein";
const DRAW: &str = "id:guided-run";
/// Normalise's table, and the blot for a figure's button.
const FIRST_LANE: &str = "id:blots-normalised-0";
const BLOT_FIGURE: &str = "id:blots-save-figure";

const BLOTS: Bench = Bench {
    world: blots_measured_world,
    name: "blots",
    earlier: (NORMALISE, FIRST_LANE),
    settled: BLOTS_SETTLED,
    stays: BLOT_FIGURE,
    choose: (
        "blots-change-test",
        "Fixed point: each blot divided by its control lanes",
    ),
    chosen: |comparison| comparison.test == ImageGroupTest::Fixed,
};

#[test]
fn compare_groups_says_why_its_figure_was_not_drawn() {
    compare_groups_ends(&BLOTS, End::Shut(FIGURES));
}

#[test]
fn compare_groups_says_why_its_table_was_not_saved() {
    compare_groups_ends(&BLOTS, End::Shut(BLOTS_COMPARE));
}

#[test]
fn compare_groups_says_when_r_stopped() {
    compare_groups_ends(&BLOTS, End::Killed);
}

#[test]
fn compare_groups_can_be_stopped() {
    compare_groups_ends(&BLOTS, End::Halted);
}

/// The background program carries the run: what it leaves with the project
/// closed is what it leaves on the page (Juanjose, 2026-12-23,
/// `docs/design/done/guide-background-plan.md`, phase 3).
#[test]
fn a_figure_not_drawn_while_the_project_is_closed_is_told() {
    compare_groups_ends_while_closed(&BLOTS, End::Shut(FIGURES));
}

#[test]
fn a_table_not_saved_while_the_project_is_closed_is_told() {
    compare_groups_ends_while_closed(&BLOTS, End::Shut(BLOTS_COMPARE));
}

#[test]
fn r_stopped_while_the_project_is_closed_is_told() {
    compare_groups_ends_while_closed(&BLOTS, End::Killed);
}

#[test]
fn stopped_with_the_project_compare_groups_is_put_away() {
    compare_groups_ends_while_closed(&BLOTS, End::Halted);
}

/// Normalise draws again for another loading control and ends as `end`
/// says: the figures of the one before go, its new numbers stand, the footer
/// has the reason, and Draw the Figures draws. Its status is the numbers':
/// R changes nothing of it. Continue goes on without the figures.
fn normalise_ends(end: End) {
    let _alone = alone();
    let Some(w) = blots_measured_world("codex") else {
        return;
    };
    let mut app = open(&w);
    open_step(&mut app, &w.project, NORMALISE, NOTHING);
    app.press(NOTHING).unwrap();
    let older = drawn(&mut app, &w, NORMALISE);

    end.before(&w);
    app.press(TOTAL).unwrap();
    end.now(&mut app, &w);
    assert!(!on_page(&app, &older), "{}", texts(&app));
    wait_for(&mut app, FIRST_LANE);
    let kept = record(&w.project);
    assert_eq!(step(&kept, NORMALISE).figures, []);
    let normalised = kept.blots.unwrap().normalise.unwrap();
    assert_eq!(normalised.divide, sandhill_proto::BlotDivide::Total);

    // Still so when the page is left and opened again.
    open_step(&mut app, &w.project, SAMPLES, "id:guided-continue");
    open_step(&mut app, &w.project, NORMALISE, DRAW);
    assert!(!on_page(&app, &older), "{}", texts(&app));

    end.over(&w);
    app.press(DRAW).unwrap();
    drawn(&mut app, &w, NORMALISE);
    assert!(!app.screen().matches(SAID).unwrap(), "{}", texts(&app));
    assert!(!app.screen().matches(DRAW).unwrap());
    app.press("id:guided-continue").unwrap();
    drawn(&mut app, &w, COMPARE);
    close(app, w);
}

#[test]
fn normalise_says_why_its_figures_were_not_drawn() {
    normalise_ends(End::Shut(FIGURES));
}

#[test]
fn normalise_says_when_r_stopped() {
    normalise_ends(End::Killed);
}

#[test]
fn normalise_can_be_stopped_while_it_draws() {
    normalise_ends(End::Halted);
}

/// A step that was done and only lacks its figures stays done when they are
/// stopped, and so does what follows from it.
#[test]
fn normalise_stays_done_when_its_figures_are_stopped() {
    let _alone = alone();
    let Some(w) = blots_measured_world("codex") else {
        return;
    };
    let mut app = open(&w);
    open_step(&mut app, &w.project, COMPARE, "id:guided-continue");
    app.press("id:guided-continue").unwrap();
    drawn(&mut app, &w, COMPARE);
    open_step(&mut app, &w.project, NORMALISE, DRAW);
    End::Halted.before(&w);
    app.press(DRAW).unwrap();
    End::Halted.now(&mut app, &w);
    let kept = record(&w.project);
    for id in [NORMALISE, COMPARE] {
        assert!(matches!(
            step(&kept, id).status,
            GuidedStatus::Done | GuidedStatus::Warning
        ));
    }
    close(app, w);
}

/// The first time Normalise is opened, with no R on the device: the footer
/// says so, with the way to R and Python, and Continue still keeps the
/// numbers and goes on. Compare groups says the same, with the blot for a
/// figure on its page.
#[test]
fn the_steps_say_when_there_is_no_r() {
    let _alone = alone();
    let Some(w) = blots_to_normalise_world("codex") else {
        return;
    };
    std::fs::remove_file(w.home.join("jupyter/kernels/ir/kernel.json")).unwrap();
    let mut app = open(&w);
    open_step(&mut app, &w.project, NORMALISE, TOTAL);
    assert_eq!(
        step(&record(&w.project), NORMALISE).status,
        GuidedStatus::NotRun
    );
    app.press(NOTHING).unwrap();
    wait_for(&mut app, NO_R);
    wait_for(&mut app, "id:guided-open-ready");
    wait_for(&mut app, DRAW);
    app.press("id:guided-continue").unwrap();
    wait_record(&mut app, &w, "Normalise kept", |analysis| {
        step(analysis, NORMALISE).status != GuidedStatus::NotRun
    });
    wait_for(&mut app, BLOT_FIGURE);
    wait_for(&mut app, NO_R);
    wait_for(&mut app, "id:guided-open-ready");
    close(app, w);
}
