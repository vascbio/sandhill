//! One focus ring (Juanjose, 2026-12-08, Q961;
//! `docs/design/done/look-shadcn-compare-plan.md`, pick 2): 3 points just
//! outside the edge, the accent at 50% in Light. A field shows it while it
//! edits; a labelled button, a tab and an icon button when Tab brings the
//! keyboard there, not after a click. On nsh's headless driver, in a home
//! of its own (the light appearance, as the headless driver draws).

#![cfg(target_os = "macos")]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nsh_core::{MountItem, NodeId};
use nsh_core::{platform::Os, prelude::*};
use nsh_engine::EngineConfig;
use nsh_testing::{Headless, windowed_root};
use sandhill::look;

#[component]
fn Controls() -> impl IntoElement {
    let typed = signal(String::new());
    let pressed = signal(0u32);
    view()
        .flex_row()
        .items_center()
        .gap(px(20.0))
        .p(px(20.0))
        .child(
            sandhill::welcome::widgets::field(typed, "Filter")
                .w(px(120.0))
                .test_id("field"),
        )
        .child(
            sandhill::window::button("Save", true)
                .test_id("button")
                .on_press(move || pressed.update(|n| *n += 1)),
        )
        .child(look::tab("Files", false).test_id("tab").on_press(|| {}))
        .child(
            look::icon_button("refresh", false, || false)
                .test_id("icon")
                .on_press(|| {}),
        )
        .child(text(move || format!("pressed {}", pressed.get())))
}

/// The ring a view was last sent with: its outline right at its edge, as
/// `(width, colour)`.
type Rings = Arc<Mutex<HashMap<NodeId, Option<(f32, u32)>>>>;

fn ring(rings: &Rings, id: NodeId) -> Option<(f32, u32)> {
    rings.lock().unwrap().get(&id).copied().flatten()
}

#[test]
fn the_keyboard_shows_one_ring() {
    let home = tempfile::tempdir().unwrap();
    // SAFETY: this is the only test in the process and the app has not started.
    unsafe {
        std::env::set_var("HOME", home.path());
        std::env::remove_var("SANDHILL_APPEARANCE");
    }
    let mut config = EngineConfig::new(windowed_root::<Controls>());
    config.environment.os = Os::MacOs;
    config.viewport = nsh_core::geometry::size(px(600.0), px(100.0));
    let mut app = Headless::start(config).unwrap();
    let rings: Rings = Arc::default();
    let record = rings.clone();
    app.observe(move |_, batch| {
        for item in &batch.items {
            if let MountItem::ViewStyle { id, style } = item {
                let o = style.outline;
                let ring = (o.width.0 > 0.0 && o.offset.0 == 0.0).then_some((o.width.0, o.color.0));
                record.lock().unwrap().insert(*id, ring);
            }
        }
    });
    let wait = Duration::from_secs(5);
    app.wait_for_within("text:pressed 0", wait).unwrap();
    let id = |app: &Headless, selector: &str| app.screen().id(selector).unwrap();
    let (field, button, tab, icon) = (
        id(&app, "id:field"),
        id(&app, "id:button"),
        id(&app, "id:tab"),
        id(&app, "id:icon"),
    );

    // The accent (navy in Light) at 50%: 3 points wide.
    let accent = look::ACCENT.0;
    let is_ring = |r: Option<(f32, u32)>| {
        r.is_some_and(|(spread, rgba)| {
            let alpha = rgba & 0xff;
            spread == look::FOCUS_RING && rgba >> 8 == accent && (127..=128).contains(&alpha)
        })
    };

    // A click on the button shows no ring.
    app.press("id:button").unwrap();
    app.wait_for_within("text:pressed 1", wait).unwrap();
    assert!(!is_ring(ring(&rings, button)), "after a click");

    // Tab goes through the field, the button, the tab and the icon button:
    // each rings while it has the keyboard, and the one it left doesn't.
    let order = [field, button, tab, icon];
    for (n, &now) in order.iter().enumerate() {
        app.press_key("tab").unwrap();
        app.wait_until(&format!("stop {n} ringed alone"), wait, |_| {
            order
                .iter()
                .all(|&other| is_ring(ring(&rings, other)) == (other == now))
        })
        .unwrap();
    }

    // A click on the button again: it takes no ring.
    app.press("id:button").unwrap();
    app.wait_for_within("text:pressed 2", wait).unwrap();
    assert!(!is_ring(ring(&rings, button)), "after the second click");
}
