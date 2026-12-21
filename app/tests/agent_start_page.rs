//! The new conversation page as one group under the agent (Juanjose,
//! 2026-12-21, Q1538–Q1541, `docs/design/ai-pane-start-plan.md`): Start
//! with as pills no wider than their words, the project notes as a card
//! with at most two open items of at most two lines, Continue with the
//! three latest conversations, and the notice last. At text size 18 in the
//! narrowest right column nothing in the group is wider than the pane, the
//! page starts at its top under the header, it ends over the message box,
//! and it scrolls to its end.
//!
//! On nsh's headless driver, against a test-owned sandhilld, a guided Bulk
//! RNA-seq analysis of made-up human (LNCaP) counts and a Codex stand-in;
//! it never contacts a provider and sends nothing. A file of its own, so
//! its `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::time::Duration;

use nsh_core::geometry::{Bounds, Points, point, px, size};
use nsh_testing::{DragOptions, Headless};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_world::world;
use support::recovery;

const NOTES: &str = "# Project notes

## Androgen response in LNCaP

*Added by Codex on Dec 18*

**Still open**

- Confirm whether the R1881 and vehicle dishes were treated and harvested on the same day before fitting the model with the day as the batch; the sample sheet records only the treatment.
- Check that KLK3, TMPRSS2 and FKBP5 rise in every replicate, not only on average, before writing them up as the androgen response in the figure legend.

## Quality check of the six libraries

*Added by Codex on Dec 19*

**Still open**

- Ask the sequencing facility whether the vehicle libraries ran on a different lane, since all three hold fewer reads than the treated ones.
- Decide whether to keep the smallest library or report the results both with and without it.
";

/// General's Interface size at its largest; the group's measure is 30
/// times it (`look::ai_start_measure`).
const SIZE: f32 = 18.0;

fn texts(app: &Headless) -> String {
    format!("{:?}", app.screen().texts())
}

fn wait_for(app: &mut Headless, selector: &str) {
    app.wait_for_within(selector, Duration::from_secs(90))
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
}

/// Where layout put the one view `selector` names, and whether a view
/// around it (the page's scroll view) cuts it.
struct Place {
    bounds: Bounds<Points>,
    clipped: bool,
}

fn place(app: &Headless, selector: &str) -> Place {
    let l = app
        .screen()
        .layout(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("{selector} is not on screen\n{}", texts(app)));
    Place {
        bounds: l.bounds,
        clipped: l.clipped,
    }
}

fn top(l: &Place) -> f32 {
    l.bounds.origin.y.0
}
fn bottom(l: &Place) -> f32 {
    l.bounds.origin.y.0 + l.bounds.size.height.0
}
fn left(l: &Place) -> f32 {
    l.bounds.origin.x.0
}
fn right(l: &Place) -> f32 {
    l.bounds.origin.x.0 + l.bounds.size.width.0
}
fn width(l: &Place) -> f32 {
    l.bounds.size.width.0
}

/// Drags the right column's edge until the column is `wanted` wide
/// (within a point), or as near as it goes.
fn right_column(app: &mut Headless, wanted: f32) -> f32 {
    for _ in 0..6 {
        let now = width(&place(app, "id:right-column"));
        if (now - wanted).abs() < 1.0 {
            return now;
        }
        app.drag(
            "label:Right panes' width",
            point(px(now - wanted), px(0.0)),
            DragOptions::default(),
        )
        .unwrap();
        app.wait(Duration::from_millis(300)).unwrap();
    }
    width(&place(app, "id:right-column"))
}

/// Every selector's matches lie across inside the right column.
fn inside_the_pane(app: &Headless, selectors: &[&str]) {
    let pane = place(app, "id:right-column");
    for selector in selectors {
        let n = app.screen().count(selector).unwrap();
        for i in 0..n {
            let one = format!("{selector} >> nth={i}");
            let l = place(app, &one);
            assert!(
                left(&l) >= left(&pane) - 0.5 && right(&l) <= right(&pane) + 0.5,
                "{one} runs out of the pane: {:?} in {:?}",
                l.bounds,
                pane.bounds
            );
        }
    }
}

#[test]
fn the_start_page_fits_the_pane_and_scrolls() {
    let Some(w) = world(true) else { return };
    // General's Interface size at its largest.
    let settings = w.home.join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&settings).unwrap();
    std::fs::write(
        settings.join("gpui.json"),
        r#"{"fonts":{"interfaceSize":18,"codeSize":14,"version":2}}"#,
    )
    .unwrap();
    let folder = std::path::Path::new(&w.project).join(".sandhill");
    std::fs::write(folder.join("notes.md"), NOTES).unwrap();
    // Four earlier conversations: Continue shows the three latest.
    for i in 1..=4 {
        let saved = folder.join(format!("agents/4{i}"));
        std::fs::create_dir_all(&saved).unwrap();
        std::fs::write(
            saved.join("conversation.json"),
            json!({"id": format!("4{i}"), "kind": "codex",
                   "title": format!("Earlier question {i} about the androgen response"),
                   "created_ms": i, "updated_ms": i})
            .to_string(),
        )
        .unwrap();
        let chat = [
            json!({"kind": "prompt", "turn": "t", "text": "Does KLK3 rise with R1881?"}),
            json!({"kind": "text", "turn": "t", "message": "m", "index": 0, "text": "Yes."}),
        ]
        .into_iter()
        .enumerate()
        .map(|(seq, event)| format!("{}\n", json!({"seq": seq, "event": event})))
        .collect::<String>();
        std::fs::write(saved.join("chat.jsonl"), chat).unwrap();
    }

    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    app.set_viewport(size(px(1650.0), px(962.0))).unwrap();
    wait_for(&mut app, "id:agent-start-group");
    wait_for(&mut app, "id:agent-notes-item");
    wait_for(&mut app, "id:agent-continue");
    wait_for(&mut app, "id:agent-provider-notice");

    // Wide: each pill as wide as its words, the group at its measure.
    let wide = right_column(&mut app, 700.0);
    assert!(wide > 600.0, "the right column is {wide} wide");
    app.wait(Duration::from_millis(300)).unwrap();
    let group = place(&app, "id:agent-start-group");
    assert!(
        width(&group) <= 30.0 * SIZE + 0.5,
        "the group is {} wide",
        width(&group)
    );
    // The table's Summarise comes once the counts are read into R.
    app.wait_until(
        "Summarise and the Guide's pill",
        Duration::from_secs(90),
        |s| s.count("id:agent-starter").unwrap_or(0) >= 2,
    )
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    let group = place(&app, "id:agent-start-group");
    let pills = app.screen().count("id:agent-starter").unwrap();
    for i in 0..pills {
        let pill = place(&app, &format!("id:agent-starter >> nth={i}"));
        assert!(
            width(&pill) < width(&group) - 40.0,
            "pill {i} spans the group: {} of {}",
            width(&pill),
            width(&group)
        );
    }
    assert_eq!(app.screen().count("id:agent-notes-item").unwrap(), 2);
    assert!(app.screen().matches("text:2 more in the notes").unwrap());
    assert_eq!(app.screen().count("id:agent-continue").unwrap(), 3);

    // The narrowest right column, at size 18.
    let narrow = right_column(&mut app, sandhill::layout::RIGHT_MIN);
    assert!(
        narrow < sandhill::layout::RIGHT_MIN + 1.0,
        "the right column is {narrow} wide"
    );
    app.wait(Duration::from_millis(300)).unwrap();
    inside_the_pane(
        &app,
        &[
            "id:agent-start-group",
            "id:agent-starter",
            "id:agent-notes",
            "id:agent-notes-sections",
            "id:agent-notes-item",
            "id:agent-continue",
            "id:agent-provider-notice",
            "id:explore-without-ai",
        ],
    );
    // Each open item at most two lines: its words would take five here.
    let line = sandhill::look::Role::Body.at(SIZE) * sandhill::look::INTERFACE_LINE;
    for i in 0..2 {
        let item = place(&app, &format!("id:agent-notes-item >> nth={i}"));
        let tall = item.bounds.size.height.0;
        assert!(
            tall <= 2.0 * line + 2.0 * sandhill::look::GAP_4 + 1.0,
            "open item {i} is {tall} tall, more than two lines of {line}"
        );
    }

    // Taller than the pane: the page starts at its top, under the header,
    // ends over the message box, and its end is out of sight.
    let page = place(&app, "id:agent-start-scroll");
    let header = place(&app, "id:agent-title");
    let tray = place(&app, "id:agent-box-line");
    assert!(
        top(&page) >= bottom(&header) - 0.5,
        "the page is under the header"
    );
    assert!(
        bottom(&page) <= top(&tray) + 0.5,
        "the page is under the box"
    );
    let name = "id:agent-start-scroll >> text:/^Codex$/";
    assert!(
        !place(&app, name).clipped,
        "the page doesn't start at its top"
    );
    let end = place(&app, "id:explore-without-ai");
    assert!(
        end.clipped || top(&end) >= bottom(&page),
        "the page fits; it should not, at size 18 in {narrow} points"
    );
    // Scrolled to its end: Continue Without AI shows whole, over the box.
    app.scroll("id:agent-start-scroll", px(3000.0)).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let end = place(&app, "id:explore-without-ai");
    assert!(!end.clipped, "Continue Without AI is cut: {:?}", end.bounds);
    assert!(bottom(&end) <= bottom(&page) + 0.5);
    assert!(bottom(&end) <= top(&place(&app, "id:agent-box-line")) + 0.5);
    assert!(place(&app, name).clipped, "the page didn't move");

    drop(app);
}
