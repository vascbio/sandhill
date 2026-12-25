//! One focus ring (Juanjose, 2026-12-08, Q961;
//! `docs/design/done/look-shadcn-compare-plan.md`, pick 2), KokonutUI's
//! since 2026-12-18 (Q1495 A): 2 points with a 2-point gap, `#71717B` in
//! Light. A labelled button, a tab, an icon button, a switch and a
//! checkbox (Q1001) show it when Tab brings the keyboard there, not after
//! a click. A field shows KokonutUI's own focus instead while it edits, a
//! darker edge and a faint 4-point halo (Q1498 B).
//! A checkbox's ring sits on its box, not around its words. On nsh's headless driver, in a home
//! of its own (the light appearance, as the headless driver draws).

use crate::common;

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
        .child(sandhill::welcome::widgets::switch(false, true, "Glass", |_| {}).test_id("switch"))
        .child(sandhill::welcome::widgets::checkbox(false, "Keep", |_| {}).test_id("checkbox"))
        .child(text(move || format!("pressed {}", pressed.get())))
}

/// The outline a view was last sent with, as `(width, offset, colour)`.
type Rings = Arc<Mutex<HashMap<NodeId, Option<(f32, f32, u32)>>>>;

fn ring(rings: &Rings, id: NodeId) -> Option<(f32, f32, u32)> {
    rings.lock().unwrap().get(&id).copied().flatten()
}

#[test]
fn the_keyboard_shows_one_ring() {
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
    config.viewport = nsh_core::geometry::size(px(800.0), px(100.0));
    let mut app = Headless::start(config).unwrap();
    let rings: Rings = Arc::default();
    let record = rings.clone();
    app.observe(move |_, batch| {
        for item in &batch.items {
            if let MountItem::ViewStyle { id, style } = item {
                let o = style.outline;
                let ring = (o.width.0 > 0.0).then_some((o.width.0, o.offset.0, o.color.0));
                record.lock().unwrap().insert(*id, ring);
            }
        }
    });
    let wait = Duration::from_secs(5);
    app.wait_for_within("text:pressed 0", wait).unwrap();
    let id = |app: &Headless, selector: &str| app.screen().id(selector).unwrap();
    let (field, button, tab, icon, switch, checkbox) = (
        id(&app, "id:field"),
        id(&app, "id:button"),
        id(&app, "id:tab"),
        id(&app, "id:icon"),
        id(&app, "id:switch"),
        id(&app, "id:checkbox"),
    );

    // KokonutUI's grey, one shade darker in Light, opaque: 2 points wide,
    // 2 points outside the edge.
    let grey = 0x71717B;
    let is_ring = |r: Option<(f32, f32, u32)>| {
        r.is_some_and(|(spread, offset, rgba)| {
            spread == look::FOCUS_RING
                && offset == look::FOCUS_RING_GAP
                && rgba >> 8 == grey
                && rgba & 0xff == 0xff
        })
    };
    // A field's halo: 4 points at its edge, the ink at 5%.
    let is_halo = |r: Option<(f32, f32, u32)>| {
        r.is_some_and(|(spread, offset, rgba)| {
            spread == look::FIELD_HALO && offset == 0.0 && rgba & 0xff < 0x10
        })
    };

    // A click on the button shows no ring.
    app.press("id:button").unwrap();
    app.wait_for_within("text:pressed 1", wait).unwrap();
    assert!(!is_ring(ring(&rings, button)), "after a click");

    // Tab goes through the field, the button, the tab, the icon button and
    // the switch: the field shows its halo and no ring; then each rings
    // while it has the keyboard, and only it.
    let ringed = || -> Vec<NodeId> {
        let rings = rings.lock().unwrap();
        let mut on: Vec<NodeId> = rings
            .iter()
            .filter(|(_, r)| is_ring(**r))
            .map(|(id, _)| *id)
            .collect();
        on.sort_by_key(|id| format!("{id:?}"));
        on
    };
    app.press_key("tab").unwrap();
    app.wait_until("the field's halo, no ring", wait, |_| {
        is_halo(ring(&rings, field)) && ringed().is_empty()
    })
    .unwrap();
    for (n, now) in [button, tab, icon, switch].into_iter().enumerate() {
        app.press_key("tab").unwrap();
        app.wait_until(&format!("stop {n} ringed alone"), wait, |_| {
            ringed() == vec![now]
        })
        .unwrap();
    }
    // Then the checkbox: one ring, on its box rather than its whole row.
    app.press_key("tab").unwrap();
    app.wait_until("the checkbox's box ringed alone", wait, |_| {
        let on = ringed();
        on.len() == 1 && on[0] != checkbox && on[0] != switch
    })
    .unwrap();

    // A click on the button again: it takes no ring.
    app.press("id:button").unwrap();
    app.wait_for_within("text:pressed 2", wait).unwrap();
    assert!(!is_ring(ring(&rings, button)), "after the second click");
}
