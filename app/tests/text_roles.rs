//! Text sizes named by role follow General's Interface size at once
//! (look refresh step 18): a pane's tab, a tooltip's text and Welcome's
//! page title change size as soon as the setting changes, in a window
//! already open.

use crate::common;

use std::time::Duration;

use nsh_core::{platform::Os, prelude::*};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root};
use sandhill::look;
use sandhill::settings::{self, Typography};

#[component]
fn Sizes() -> impl IntoElement {
    view()
        .flex_col()
        .child(view().test_id("tab").child(look::tab("Variables", false)))
        .child(view().test_id("tip").child(look::tip("A tooltip")))
        .child(
            text("Recent")
                .test_id("page-title")
                .text_size(move || px(look::page_title())),
        )
        // As General's Interface size does.
        .child(
            view()
                .test_id("bigger")
                .w(px(40.0))
                .h(px(20.0))
                .on_press(|| {
                    settings::save_typography(&Typography {
                        code_font: None,
                        code_size: 15.0,
                        ui_size: 17.0,
                        italic: false,
                        ligatures: false,
                    })
                }),
        )
}

fn size(app: &Headless, selector: &str) -> f32 {
    app.screen().span_style(selector).unwrap().font_size.0
}

#[test]
fn tabs_tooltips_and_welcome_titles_follow_the_interface_size_at_once() {
    if common::ran_apart() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    // SAFETY: this is the only test in the process and the app has not started.
    unsafe { std::env::set_var("HOME", home.path()) };
    let app_dir = home.path().join(sandhill_proto::APP_PATH);
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::write(
        app_dir.join("gpui.json"),
        r#"{"fonts":{"interfaceSize":14,"codeSize":14,"version":2}}"#,
    )
    .unwrap();
    let mut config = EngineConfig::new(windowed_root::<Sizes>());
    config.environment.os = Os::MacOs;
    config.viewport = size_of(800.0, 600.0);
    let mut app = Headless::start(config).unwrap();
    let wait = Duration::from_secs(5);
    app.wait_for_within("id:tab >> text:Variables", wait)
        .unwrap();
    // The Text design's sizes at the default of 14: label 13, small 12,
    // page title 26.
    assert_eq!(size(&app, "id:tab >> text:Variables"), 13.0);
    assert_eq!(size(&app, "id:tip >> text:A tooltip"), 12.0);
    assert_eq!(size(&app, "text:Recent"), 26.0);

    app.press("id:bigger").unwrap();
    app.wait_until("the sizes follow", wait, |screen| {
        let size = |selector: &str| screen.span_style(selector).unwrap().font_size.0;
        size("id:tab >> text:Variables") == 16.0
            && size("id:tip >> text:A tooltip") == 15.0
            && size("text:Recent") == 29.0
    })
    .unwrap();
}

fn size_of(width: f32, height: f32) -> Size<Points> {
    nsh_core::geometry::size(px(width), px(height))
}
