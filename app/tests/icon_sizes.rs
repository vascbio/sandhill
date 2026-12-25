//! Icon sizes are roles that follow General's Interface size at once, and
//! a control icon keeps one line weight (look refresh step 24): at 14 an
//! icon is 14 with a 1-point line, at 18 it is 18 with a 1.5-point line;
//! the title bar's are 2 larger, ticks 4 smaller. In a window already
//! open, on nsh's headless driver, with a home of its own.

use crate::common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use nsh_core::MountItem;
use nsh_core::canvas::{CanvasOp, Num};
use nsh_core::{platform::Os, prelude::*};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root};
use sandhill::look;
use sandhill::settings::{self, Typography};

#[component]
fn Icons() -> impl IntoElement {
    let p = look::palette();
    view()
        .flex_col()
        .child(sandhill::icons::icon("close", look::icon, p.muted).test_id("plain"))
        .child(sandhill::icons::icon("search", look::icon_large, p.muted).test_id("large"))
        .child(sandhill::icons::icon("check", look::icon_tick, p.muted).test_id("tick"))
        .child(
            view()
                .test_id("bigger")
                .w(px(40.0))
                .h(px(20.0))
                .on_press(|| {
                    settings::save_typography(&Typography {
                        code_font: None,
                        code_size: 18.0,
                        ui_size: 18.0,
                        italic: false,
                        ligatures: false,
                    })
                }),
        )
}

fn width(app: &Headless, selector: &str) -> f64 {
    app.screen()
        .layout(selector)
        .unwrap()
        .unwrap()
        .bounds
        .size
        .width
        .0 as f64
}

#[test]
fn icons_grow_with_the_text_and_keep_one_line() {
    if common::ran_apart() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    // SAFETY: this is the only test in the process and the app has not started.
    unsafe {
        std::env::set_var("HOME", home.path());
        std::env::remove_var("SANDHILL_APPEARANCE");
    }
    let app_dir = home.path().join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::write(
        app_dir.join("gpui.json"),
        r#"{"fonts":{"interfaceSize":14,"codeSize":14,"version":2}}"#,
    )
    .unwrap();
    let mut config = EngineConfig::new(windowed_root::<Icons>());
    config.environment.os = Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(400.0), px(300.0));
    let mut app = Headless::start(config).unwrap();
    let widths = Arc::new(Mutex::new(Vec::<f32>::new()));
    let record = widths.clone();
    app.observe(move |_, batch| {
        for item in &batch.items {
            if let MountItem::Canvas { drawing, .. } = item {
                for op in &drawing.ops {
                    if let CanvasOp::LineWidth(Num::Const(w)) = op {
                        record.lock().unwrap().push(*w);
                    }
                }
            }
        }
    });
    let wait = Duration::from_secs(5);
    app.wait_for_within("id:plain", wait).unwrap();
    // At the default of 14.
    assert_eq!(width(&app, "id:plain"), 14.0);
    assert_eq!(width(&app, "id:large"), 16.0);
    assert_eq!(width(&app, "id:tick"), 10.0);

    // General's Interface size at 18: every icon grows at once, and its
    // line is drawn again at 1.5 points (2 of the drawing's 24 units at
    // 18, 1.8 at 20).
    app.press("id:bigger").unwrap();
    app.wait_until("the icons follow", wait, |screen| {
        let w = |s: &str| screen.layout(s).unwrap().unwrap().bounds.size.width.0;
        w("id:plain") == 18.0 && w("id:large") == 20.0 && w("id:tick") == 14.0
    })
    .unwrap();
    app.wait_until("the lines drawn again", wait, |_| {
        let seen = widths.lock().unwrap();
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        seen.iter().any(|w| near(*w, 2.0)) && seen.iter().any(|w| near(*w, 1.8))
    })
    .unwrap();
}
