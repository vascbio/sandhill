//! The arrow over controls, the pointing hand only on links (Juanjose,
//! 2026-12-08, Q962; `docs/design/done/look-shadcn-compare-plan.md`, pick 3):
//! labelled buttons, a red one, tabs, icon buttons, close buttons, menu
//! rows, switches and checkboxes keep the Mac's arrow; they still answer
//! the pointer with their hover wash. On nsh's headless driver, in a home
//! of its own.

use crate::common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nsh_core::{Cursor, MountItem, NodeId};
use nsh_core::{platform::Os, prelude::*};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root};
use sandhill::look;
use sandhill::welcome::widgets::{self, Kind, Size};

const CONTROLS: [&str; 10] = [
    "button", "primary", "red", "welcome", "tab", "icon", "close", "menu-row", "switch", "checkbox",
];

#[component]
fn Controls() -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(12.0))
        .p(px(12.0))
        .child(
            sandhill::window::button("Cancel", false)
                .test_id("button")
                .on_press(|| {}),
        )
        .child(
            sandhill::window::button("Save", true)
                .test_id("primary")
                .on_press(|| {}),
        )
        .child(
            sandhill::window::danger_button("Stop")
                .test_id("red")
                .on_press(|| {}),
        )
        .child(
            widgets::button("Continue", None, Kind::Plain, Size::Card)
                .test_id("welcome")
                .on_press(|| {}),
        )
        .child(look::tab("Files", false).test_id("tab").on_press(|| {}))
        .child(
            look::icon_button("refresh", false, || false)
                .test_id("icon")
                .on_press(|| {}),
        )
        .child(look::close_button().test_id("close").on_press(|| {}))
        .child(
            look::menu_row(Some("folder"), "Open project…", None, false)
                .test_id("menu-row")
                .on_press(|| {}),
        )
        .child(widgets::switch(false, true, "Glass", |_| {}).test_id("switch"))
        .child(widgets::checkbox(false, "Keep", |_| {}).test_id("checkbox"))
        .child(text("ready"))
}

#[test]
fn controls_keep_the_arrow() {
    if common::ran_apart() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    // SAFETY: this is the only test in the process and the app has not started.
    unsafe {
        std::env::set_var("HOME", home.path());
        std::env::remove_var("SANDHILL_APPEARANCE");
    }
    let mut config = EngineConfig::new(windowed_root::<Controls>());
    config.environment.os = Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(900.0), px(200.0));
    let mut app = Headless::start(config).unwrap();
    let cursors: Arc<Mutex<HashMap<NodeId, Cursor>>> = Arc::default();
    let record = cursors.clone();
    app.observe(move |_, batch| {
        for item in &batch.items {
            if let MountItem::ViewStyle { id, style } = item {
                record.lock().unwrap().insert(*id, style.cursor);
            }
        }
    });
    let wait = Duration::from_secs(5);
    app.wait_for_within("text:ready", wait).unwrap();
    // Pointed at too: a hover style mustn't bring the hand back.
    for name in CONTROLS {
        let selector = format!("id:{name}");
        app.hover(&selector).unwrap();
        app.wait_for_within(&selector, wait).unwrap();
        let id = app.screen().id(&selector).unwrap();
        let cursor = cursors.lock().unwrap().get(&id).copied();
        assert_ne!(
            cursor,
            Some(Cursor::Pointer),
            "{name} shows the pointing hand"
        );
    }
    // Nothing on the page asks for the hand.
    let hands = cursors
        .lock()
        .unwrap()
        .values()
        .filter(|c| **c == Cursor::Pointer)
        .count();
    assert_eq!(hands, 0, "a control asks for the pointing hand");
}
