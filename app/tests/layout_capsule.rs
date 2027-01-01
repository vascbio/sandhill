//! The Guided | Full capsule in the title bar, and the AI pane in the full
//! layout (Juanjose, 2026-12-21, Q1542–Q1544,
//! `docs/design/ai-pane-start-plan.md`):
//!
//! - In a guided analysis the capsule stands before the AI usage; a press
//!   switches the layout as the View menu does.
//! - In the full layout the message box adds no Guide chip by itself and
//!   Start with has no row for the step; a switch takes the step's chip
//!   off and brings it back at once. Ask AI still brings its chip, and it
//!   stays across a switch.
//! - Full is an ordinary project's layout (Juanjose, 2027-01-01, Q1745):
//!   the left column on Files, the Console open, and the file last looked
//!   at in the middle; the Guide while no file is open or the file is gone.
//!   Guided brings the Guide back to the front.
//! - At size 18 in the narrowest right column the capsule's words give
//!   way, nothing in the title bar's part reaches over the middle or the
//!   buttons, and the Guide chip ends in "…" inside the message box
//!   instead of running past it.
//!
//! On nsh's headless driver, against a test-owned sandhilld, a guided Bulk
//! RNA-seq analysis of made-up human (LNCaP) counts and a Codex stand-in;
//! it never contacts a provider and sends nothing.

use std::path::Path;
use std::time::Duration;

use nsh_core::geometry::{Bounds, Points, point, px, size};
use nsh_testing::{DragOptions, Headless};

use crate::support;

use sandhill_proto::GuidedStepId;
use support::guide_world::{PCA, record, step_index, world};
use support::recovery;

const STEP_CHIP: &str = "id:agent-guide-chip >> text:/^Guide · /";
const FIGURE_CHIP: &str = "id:agent-guide-chip >> text:Quality check · PCA";
const STEP_ROW: &str = "id:agent-starter >> text:/^Guide · /";

fn texts(app: &Headless) -> String {
    format!("{:?}", app.screen().texts())
}

fn wait_for(app: &mut Headless, selector: &str) {
    app.wait_for_within(selector, Duration::from_secs(90))
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
}

fn wait_gone(app: &mut Headless, selector: &str) {
    app.wait_for_gone(selector, Duration::from_secs(30))
        .unwrap_or_else(|err| panic!("{selector} stays: {err}\n{}", texts(app)));
}

fn bounds(app: &Headless, selector: &str) -> Option<Bounds<Points>> {
    app.screen()
        .layout(selector)
        .unwrap()
        .filter(|l| !l.hidden && l.bounds.size.width.0 > 0.0)
        .map(|l| l.bounds)
}

fn right(b: Bounds<Points>) -> f32 {
    b.origin.x.0 + b.size.width.0
}

/// Whether the left column shows: the full layout opens it.
fn left_column_open(app: &Headless) -> bool {
    bounds(app, "id:left-column").is_some()
}

/// How tall the Console stands: its title row alone when it is folded.
fn console_height(app: &Headless) -> f32 {
    bounds(app, "id:console-panel").map_or(0.0, |b| b.size.height.0)
}

/// Full and Guided with a file open behind the Guide, and with the file
/// gone: what the middle, the left column and the Console show.
fn full_shows_the_last_file(app: &mut Headless, project: &str) {
    let guide = "id:guide-header";
    let files = "id:left-column >> text:notes.R";
    let script = "text:/^EGFR <- 2/";
    wait_for(app, guide);
    let folded = console_height(app);

    // No file open yet: the Guide stays, beside the project's files.
    app.press("id:layout-full").unwrap();
    wait_for(app, files);
    assert!(bounds(app, guide).is_some(), "no file is open");
    assert!(console_height(app) > folded + 50.0, "the Console is folded");
    app.press(files).unwrap();
    wait_for(app, script);

    // Another left tab and the Console folded by hand: each switch from
    // Guided opens Full the same way, on the file.
    app.press("id:tab-packages").unwrap();
    wait_gone(app, files);
    app.press("id:layout-guided").unwrap();
    wait_for(app, guide);
    wait_gone(app, script);
    assert!(!left_column_open(app));
    assert!((console_height(app) - folded).abs() < 1.0);
    app.press("id:layout-full").unwrap();
    wait_for(app, script);
    wait_for(app, files);
    wait_gone(app, guide);
    assert!(console_height(app) > folded + 50.0, "the Console is folded");

    // The Guide's tab is there, and Full pressed again leaves it in front.
    app.press("id:guide-tab").unwrap();
    wait_for(app, guide);
    app.press("id:layout-full").unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    assert!(bounds(app, guide).is_some(), "Full again left the Guide");

    // The file deleted while the Guide shows: the Guide stays.
    app.press("id:layout-guided").unwrap();
    wait_for(app, guide);
    std::fs::remove_file(Path::new(project).join("notes.R")).unwrap();
    app.press("id:layout-full").unwrap();
    wait_for(app, "id:tab-files");
    wait_gone(app, script);
    wait_for(app, guide);
    app.press("id:layout-guided").unwrap();
    wait_for(app, guide);
}

#[test]
fn the_layout_capsule_switches_and_the_ai_follows() {
    let Some(w) = world(true) else { return };
    std::fs::write(Path::new(&w.project).join("notes.R"), "EGFR <- 2\n").unwrap();
    // General's Interface size at its largest.
    let settings = w.home.join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&settings).unwrap();
    std::fs::write(
        settings.join("gpui.json"),
        r#"{"fonts":{"interfaceSize":18,"codeSize":14,"version":2}}"#,
    )
    .unwrap();
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    app.set_viewport(size(px(1650.0), px(962.0))).unwrap();

    // The guided layout: the capsule in words, the step's chip and its
    // Start with row.
    wait_for(&mut app, "id:layout-capsule >> text:Guided");
    wait_for(&mut app, "id:layout-capsule >> text:Full");
    wait_for(&mut app, STEP_CHIP);
    wait_for(&mut app, STEP_ROW);
    assert!(!left_column_open(&app));

    // Full: every pane open, no chip added by itself, no row for the step.
    app.press("id:layout-full").unwrap();
    for _ in 0..100 {
        if left_column_open(&app) {
            break;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    assert!(left_column_open(&app), "Full left the left column hidden");
    wait_gone(&mut app, "id:agent-guide-chip");
    wait_gone(&mut app, STEP_ROW);
    // Back to Guided: the step's chip and row come back at once.
    app.press("id:layout-guided").unwrap();
    wait_for(&mut app, STEP_CHIP);
    wait_for(&mut app, STEP_ROW);

    // Ask AI in Full still brings its chip, and it stays across a switch.
    app.press("id:layout-full").unwrap();
    wait_gone(&mut app, "id:agent-guide-chip");
    // Quality check, with its figure.
    let quality = step_index(&record(&w.project), GuidedStepId::Quality);
    let figure = format!("id:guide-ask-figure-{PCA}");
    for _ in 0..40 {
        app.press(&format!("id:guided-step-{quality}")).unwrap();
        if app.wait_for_within(&figure, Duration::from_secs(3)).is_ok() {
            break;
        }
    }
    wait_for(&mut app, &figure);
    app.press(&format!("id:guide-ask-figure-{PCA}")).unwrap();
    wait_for(&mut app, FIGURE_CHIP);
    wait_for(&mut app, "text:What does this figure show for my samples?");
    app.press("id:layout-guided").unwrap();
    wait_for(&mut app, "id:layout-capsule");
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(app.screen().matches(FIGURE_CHIP).unwrap());
    app.press("id:layout-full").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(app.screen().matches(FIGURE_CHIP).unwrap());
    app.press("id:layout-guided").unwrap();
    full_shows_the_last_file(&mut app, &w.project);

    // The narrowest right column at size 18, in the guided layout with the
    // step's chip in a new conversation's box.
    app.press("id:layout-guided").unwrap();
    app.press("id:agent-guide-chip-off").unwrap();
    wait_gone(&mut app, "id:agent-guide-chip");
    let column = |app: &Headless| bounds(app, "id:right-column").unwrap();
    for _ in 0..6 {
        let now = column(&app).size.width.0;
        if (now - sandhill::layout::RIGHT_MIN).abs() < 1.0 {
            break;
        }
        app.drag(
            "label:Right panes' width",
            point(px(now - sandhill::layout::RIGHT_MIN), px(0.0)),
            DragOptions::default(),
        )
        .unwrap();
        app.wait(Duration::from_millis(300)).unwrap();
    }
    let pane = column(&app);
    assert!(
        pane.size.width.0 < sandhill::layout::RIGHT_MIN + 1.0,
        "the right column is {} wide",
        pane.size.width.0
    );
    // The bar's part stays over the right column; the capsule, in icons
    // or given way (here no usage is known, so it has the usage's room
    // too), never reaches the buttons.
    let layout = bounds(&app, "id:layout-buttons").unwrap();
    if let Some(capsule) = bounds(&app, "id:layout-capsule") {
        assert!(
            capsule.origin.x.0 >= pane.origin.x.0,
            "{capsule:?} in {pane:?}"
        );
        assert!(
            right(capsule) <= layout.origin.x.0 + 0.5,
            "{capsule:?} on {layout:?}"
        );
        assert!(
            !app.screen()
                .matches("id:layout-capsule >> text:Guided")
                .unwrap(),
            "the capsule keeps its words in {} points at size 18",
            pane.size.width.0
        );
    }
    let buttons = bounds(&app, "id:title-buttons").unwrap();
    assert!(
        buttons.origin.x.0 >= pane.origin.x.0 - 0.5,
        "the title bar's buttons reach over the middle: {buttons:?} beside {pane:?}"
    );
    // A Start with row for the step puts its chip back in the box: inside
    // the box, its name cut short.
    app.press(&format!("{STEP_ROW} >> nth=0")).unwrap();
    wait_for(&mut app, STEP_CHIP);
    app.wait(Duration::from_millis(300)).unwrap();
    let chip = bounds(&app, "id:agent-guide-chip").unwrap();
    let card = bounds(&app, "id:agent-box").unwrap();
    assert!(
        right(chip) <= right(card) + 0.5,
        "the Guide chip runs past the box: {chip:?} in {card:?}"
    );
    let close = bounds(&app, "id:agent-guide-chip-off").unwrap();
    assert!(right(close) <= right(card) + 0.5, "its × is past the box");

    drop(app);
}
