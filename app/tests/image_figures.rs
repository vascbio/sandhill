//! Immunofluorescence's Compare groups shows each figure whole, two to a row
//! within the page's column: with two measures both were drawn at their
//! widest, the first under the second and the second cut off at the right
//! (Juanjose, 2026-12-22). On nsh's headless driver, two measures of the
//! stained area compared in real R from the step's button.
//!
//! Needs what `guide_ai_images.rs` needs, and skips with a message as it
//! does.

use std::path::Path;
use std::time::Duration;

use nsh_core::geometry::{Bounds, Points, px, size};
use nsh_testing::Headless;
use sandhill_proto::{GUIDED_RECORD, GuidedStepId};
use serde_json::{Value, json};

use crate::support;

use support::guide_bench::areas_world;
use support::guide_peaks::{open_step, step, texts, wait_for, wait_record};
use support::guide_world::record;
use support::recovery;

const COMPARE: GuidedStepId = GuidedStepId::CompareGroups;

/// The positive areas' step measured a second, longer-named share.
fn measure_a_second_area(folder: &Path) {
    let path = folder.join(GUIDED_RECORD);
    let mut analysis: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let areas = analysis["steps"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|step| step["id"] == "positive-areas")
        .unwrap();
    let table = areas["outputs"][0].as_str().unwrap().to_string();
    let measures = areas["facts"]["measures"].as_array_mut().unwrap();
    let mut second = measures[0].clone();
    second["id"] = json!("area_fraction_2");
    second["label"] = json!("PSMA-positive share of the vessels and the tissue around them");
    measures.push(second);
    std::fs::write(&path, serde_json::to_string(&analysis).unwrap()).unwrap();
    let table = folder.join(table);
    let rows = std::fs::read_to_string(&table).unwrap();
    let again: String = rows
        .lines()
        .skip(1)
        .map(|row| row.replace("area_fraction_1", "area_fraction_2") + "\n")
        .collect();
    std::fs::write(&table, rows + &again).unwrap();
}

fn bounds(app: &Headless, selector: &str) -> Bounds<Points> {
    app.screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} isn't on screen\n{}", texts(app)))
        .bounds
}

fn right(bounds: Bounds<Points>) -> f32 {
    bounds.origin.x.0 + bounds.size.width.0
}

#[test]
fn both_measures_figures_show_whole_within_the_page() {
    let Some(mut w) = areas_world("codex") else {
        return;
    };
    measure_a_second_area(Path::new(&w.project));
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    // The project's window, once it is open: wide enough for the notes
    // beside the figures with the AI open.
    app.set_viewport(size(px(1650.0), px(962.0))).unwrap();
    open_step(&mut app, &w.project, COMPARE, "id:compare-run");
    app.wait_until("the measures", Duration::from_secs(60), |screen| {
        screen.enabled("id:compare-run").unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    app.press("id:compare-run").unwrap();
    wait_record(&mut app, &w, "the groups compared", |analysis| {
        step(analysis, COMPARE).figures.len() == 2
    });
    let saved = step(&record(&w.project), COMPARE).figures.clone();
    let shown = |n: usize| format!("id:guide-figure-{}", saved[n].file);
    wait_for(&mut app, &shown(0));
    wait_for(&mut app, &shown(1));

    let (first, second) = (bounds(&app, &shown(0)), bounds(&app, &shown(1)));
    // The notes start where the results' column ends.
    let notes = bounds(&app, "text:What to look at").origin.x.0;
    assert!(
        right(first) <= second.origin.x.0,
        "the second figure covers the first: {first:?}, {second:?}"
    );
    assert!(
        right(second) <= notes,
        "the second figure is cut off at {notes}: {second:?}"
    );
    for (n, figure) in [first, second].into_iter().enumerate() {
        let (width, height) = (figure.size.width.0, figure.size.height.0);
        assert!(width > 200.0, "{figure:?}");
        assert!((width / height - 4.0 / 3.0).abs() < 0.02, "{figure:?}");
        // A name too long for the row under it is shortened, and pushes
        // neither itself nor its buttons past the figure's cell.
        let cell = (figure.origin.x.0 - 5.0, right(figure) + 5.0);
        for under in [
            format!("text:{} by group", saved[n].label),
            format!("id:compare-figure-options >> nth={n}"),
            format!("id:guide-ask-figure-{}", saved[n].file),
        ] {
            let it = bounds(&app, &under);
            assert!(
                it.origin.x.0 >= cell.0 && right(it) <= cell.1,
                "{under} is outside {cell:?}: {it:?}"
            );
        }
    }

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
