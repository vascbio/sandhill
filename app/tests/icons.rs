//! Control icons drawn as vectors (`docs/design/look-refresh-plan.md`,
//! Icons, step 24): an icon's colour follows its button's state. A vector
//! icon paints `currentColor` with its view's text colour; this checks
//! that a colour changed under the pointer reaches the drawing nsh sends
//! to the screen, so the hover colour is a colour change, not only a wash.
//! On nsh's headless driver, with no window and no daemon.

use crate::common;

use std::sync::{Arc, Mutex};

use nsh_core::MountItem;
use nsh_core::canvas::{CanvasOp, Paint};
use nsh_core::element::{Root, desktop};
use nsh_core::geometry::{px, size};
use nsh_core::platform::Os;
use nsh_core::prelude::*;
use nsh_engine::EngineConfig;
use nsh_testing::Headless;

/// A button with a vector icon, muted at rest and in the text colour while
/// the pointer is on the button, beside a plain view to move the pointer to.
#[component]
fn Probe() -> impl IntoElement {
    desktop::open_window(
        desktop::window()
            .id("probe")
            .title("Probe")
            .default_size(size(px(200.0), px(100.0)))
            .content(probe_view),
    );
    view()
}

fn probe_view() -> impl IntoElement {
    let p = sandhill::look::palette();
    view()
        .flex_row()
        .gap(px(20.0))
        .child(
            view()
                .test_id("probe-button")
                .group()
                .size(px(30.0))
                .items_center()
                .justify_center()
                .child(
                    sandhill::icons::icon("close", sandhill::look::icon, p.muted)
                        .group_hover(move |s| s.text_color(p.text)),
                ),
        )
        .child(view().test_id("probe-away").size(px(30.0)))
}

/// The stroke colours of the canvases sent so far, in order.
fn strokes(seen: &Mutex<Vec<u32>>) -> Vec<u32> {
    seen.lock().unwrap().clone()
}

#[test]
fn a_vector_icon_takes_its_buttons_colour_under_the_pointer() {
    if common::ran_apart() {
        return;
    }
    // A home of its own: the look reads the app's settings from it.
    let home = tempfile::tempdir().unwrap();
    // SAFETY: this test is the only one in its process.
    unsafe {
        std::env::set_var("HOME", home.path());
        std::env::remove_var("SANDHILL_APPEARANCE");
    }
    let mut config = EngineConfig::new(Root::of::<Probe>());
    config.environment.os = Os::MacOs;
    config.viewport = size(px(200.0), px(100.0));
    let mut app = Headless::start(config).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    app.observe(move |_, batch| {
        for item in &batch.items {
            if let MountItem::Canvas { drawing, .. } = item {
                for op in &drawing.ops {
                    if let CanvasOp::StrokeStyle(Paint::Color(c)) = op {
                        record.lock().unwrap().push(c.0);
                    }
                }
            }
        }
    });
    app.wait_for("id:probe-button").unwrap();
    // The first drawing (sent before observing) is muted; pointing at the
    // button sends the drawing again in the text colour, and moving away
    // sends it muted again.
    app.hover("id:probe-button").unwrap();
    app.wait_until(
        "the icon redrawn under the pointer",
        std::time::Duration::from_secs(5),
        |_| !strokes(&seen).is_empty(),
    )
    .unwrap();
    let hovered = *strokes(&seen).last().unwrap();
    app.hover("id:probe-away").unwrap();
    app.wait_until(
        "the icon redrawn at rest",
        std::time::Duration::from_secs(5),
        |_| strokes(&seen).last() != Some(&hovered),
    )
    .unwrap();
    let rest = *strokes(&seen).last().unwrap();
    assert_ne!(hovered, rest, "{:?}", strokes(&seen));
    // The light appearance (as the headless driver draws): the text colour
    // is near black, the muted one a mid grey.
    let dark = |c: u32| (c >> 24) < 0x40;
    assert!(dark(hovered), "hovered {hovered:08x}");
    assert!(!dark(rest), "rest {rest:08x}");
}
