//! The screen of the Sandhill window used last: a new Sandhill window (the
//! main window, Welcome, a Data Explorer of its own) opens there, as today's
//! `Windows.display` (Juanjose, 2026-11-22: with two monitors the main window
//! opened on the other one).

use std::cell::Cell;

use nsh_core::desktop::DisplayId;
use nsh_core::element::desktop::{self, WindowRef};

thread_local! {
    static LAST: Cell<Option<DisplayId>> = const { Cell::new(None) };
}

/// Notes `window`'s screen whenever it is used (comes to the front, or is
/// moved to another screen while in front).
pub fn follow(window: &WindowRef) {
    let w = window.clone();
    window.on_focus_change(move |focused| {
        if focused && let Some(display) = w.state().and_then(|s| s.display) {
            LAST.set(Some(display));
        }
    });
    let w = window.clone();
    window.on_display_change(move |display| {
        if w.state().is_some_and(|s| s.focused) {
            LAST.set(Some(display));
        }
    });
    if let Some(display) = window.state().and_then(|s| s.display) {
        LAST.set(Some(display));
    }
}

/// `window` opening on the screen used last, when there is one.
pub fn place(window: desktop::Window) -> desktop::Window {
    match last() {
        Some(display) => window.display(display),
        None => window,
    }
}

/// The screen used last, while it is still connected.
pub fn last() -> Option<DisplayId> {
    LAST.get()
        .filter(|id| desktop::displays().iter().any(|d| d.id == *id))
}

/// The height of the screen a new window opens on: the one used last,
/// else the first.
pub fn height() -> Option<f32> {
    let displays = desktop::displays();
    last()
        .and_then(|id| displays.iter().find(|d| d.id == id))
        .or_else(|| displays.first())
        .map(|d| d.bounds.size.height.0)
}
