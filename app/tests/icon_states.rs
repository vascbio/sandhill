//! One icon button, one rule for states (look refresh step 25): nothing
//! behind it at rest; an 8% wash when pointed at; 10% while on and 14%
//! while on and pointed at; disabled, no wash and no presses. The close
//! button answers in a 20-point area. On nsh's headless driver, in a home
//! of its own (the light appearance, as the headless driver draws).

use crate::common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use nsh_core::MountItem;
use nsh_core::canvas::{CanvasOp, Paint};

use nsh_core::{platform::Os, prelude::*};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root};
use sandhill::look::{self, Off as _};

#[component]
fn Buttons() -> impl IntoElement {
    let presses = signal(0u32);
    let on = signal(false);
    view()
        .flex_row()
        .gap(px(30.0))
        .p(px(10.0))
        .child(
            look::icon_button("refresh", false, || false)
                .test_id("rest")
                .on_press(move || presses.update(|n| *n += 1)),
        )
        .child(look::icon_button("editor.wrap", false, move || on.get()).test_id("toggle"))
        .child(
            look::icon_button("refresh", false, || false)
                .test_id("off")
                .off_when(|| true)
                .on_press(move || presses.update(|n| *n += 100)),
        )
        .child(look::icon_button("search", true, || false).test_id("round"))
        .child(look::close_button().test_id("close"))
        .child(
            view()
                .test_id("turn-on")
                .size(px(20.0))
                .on_press(move || on.set(true)),
        )
        .child(view().test_id("away").size(px(20.0)))
        .child(text(move || format!("pressed {}", presses.get())))
}

fn alpha(app: &Headless, selector: &str) -> Option<u32> {
    app.screen()
        .view_style(selector)
        .unwrap()
        .unwrap()
        .background_color
        .map(|c| c & 0xff)
}

fn side(app: &Headless, selector: &str) -> (f32, f32) {
    let b = app.screen().layout(selector).unwrap().unwrap().bounds;
    (b.size.width.0, b.size.height.0)
}

#[test]
fn icon_buttons_follow_one_rule_for_states() {
    if common::ran_apart() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    // SAFETY: this is the only test in the process and the app has not started.
    unsafe {
        std::env::set_var("HOME", home.path());
        std::env::remove_var("SANDHILL_APPEARANCE");
    }
    let mut config = EngineConfig::new(windowed_root::<Buttons>());
    config.environment.os = Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(400.0), px(120.0));
    let mut app = Headless::start(config).unwrap();
    // The stroke colours of the drawings sent from now on: the icon takes
    // its button's text colour (it has none of its own).
    let strokes = Arc::new(Mutex::new(Vec::<u32>::new()));
    let record = strokes.clone();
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
    let wait = Duration::from_secs(5);
    app.wait_for_within("id:rest", wait).unwrap();

    // Sizes at the default Interface size of 14: a 23-point square, a
    // 25-point circle in the title bar, a close button answering in 20.
    assert_eq!(side(&app, "id:rest"), (23.0, 23.0));
    assert_eq!(side(&app, "id:round"), (25.0, 25.0));
    assert_eq!(side(&app, "id:close"), (20.0, 20.0));

    // The keyboard reaches it: Tab brings the focus (where its accent
    // ring shows) and Space presses it.
    app.press_key("tab").unwrap();
    app.press_key("space").unwrap();
    app.wait_for_within("text:pressed 1", wait).unwrap();

    // At rest: nothing behind it. Pointed at: an 8% wash.
    assert_eq!(alpha(&app, "id:rest"), None, "rest");
    app.hover("id:rest").unwrap();
    app.wait_until("the wash under the pointer", wait, |s| {
        s.view_style("id:rest")
            .unwrap()
            .unwrap()
            .background_color
            .map(|c| c & 0xff)
            == Some(20)
    })
    .unwrap();
    // Its icon is drawn again in the text colour (near black in light),
    // then muted again once the pointer leaves.
    let dark = |c: u32| (c >> 24) < 0x40;
    app.wait_until("the icon in the text colour", wait, |_| {
        strokes.lock().unwrap().last().is_some_and(|c| dark(*c))
    })
    .unwrap();
    app.hover("id:away").unwrap();
    app.wait_until("the icon muted again", wait, |_| {
        strokes.lock().unwrap().last().is_some_and(|c| !dark(*c))
    })
    .unwrap();
    app.press("id:rest").unwrap();
    app.wait_for_within("text:pressed 2", wait).unwrap();

    // On: 10%, and 14% while pointed at.
    app.press("id:turn-on").unwrap();
    app.hover("id:away").unwrap();
    app.wait_until("the toggle on", wait, |s| {
        s.view_style("id:toggle")
            .unwrap()
            .unwrap()
            .background_color
            .map(|c| c & 0xff)
            == Some(26)
    })
    .unwrap();
    app.hover("id:toggle").unwrap();
    app.wait_until("on and pointed at", wait, |s| {
        s.view_style("id:toggle")
            .unwrap()
            .unwrap()
            .background_color
            .map(|c| c & 0xff)
            == Some(36)
    })
    .unwrap();

    // Disabled: no wash under the pointer, and a press does nothing.
    app.hover("id:off").unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        alpha(&app, "id:off").is_none_or(|a| a == 0),
        "{:?}",
        alpha(&app, "id:off")
    );
    let _ = app.press("id:off");
    std::thread::sleep(Duration::from_millis(200));
    assert!(app.screen().matches("text:pressed 2").unwrap());
}
