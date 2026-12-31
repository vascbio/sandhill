//! What Sandhill's surfaces are drawn with, without Liquid Glass and on it.
//! The big tests hold for both: they run without it, and
//! `SANDHILL_LIQUID=1 ../tools/test.sh --test all` runs them on it. The values
//! are written out here and not asked of `look::liquid`, so a change there is
//! noticed.

use nsh_core::prelude::px;
use nsh_testing::{Headless, Screen};

/// Whether this run is on Liquid Glass (with General's Glass on, as it is
/// unless a test turns it off).
pub fn on_glass() -> bool {
    sandhill::look::liquid::here()
}

/// A picked row, tab or step in Light: raised and white, a see-through white
/// on glass.
pub fn raised() -> Option<u32> {
    Some(if on_glass() { 0xFFFFFFB8 } else { 0xFFFFFFFF })
}

/// A main button's fill of `rgb`: nearly whole on glass, so that the glass
/// can answer the pointer.
pub fn main_button(rgb: u32) -> Option<u32> {
    Some((rgb << 8) | if on_glass() { 0xEB } else { 0xFF })
}

/// The view floats in Light on the shared surface: white, or glass, which has
/// no fill of its own there and whose edge keeps its room but isn't drawn (a
/// surface that lost its fill without being glass still draws its edge).
#[track_caller]
pub fn assert_floats(app: &Headless, selector: &str) {
    let style = app
        .screen()
        .view_style(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("no {selector}"));
    if on_glass() {
        assert_eq!(style.background_color, None, "{selector}: {style:?}");
        assert_eq!(style.border_widths, [px(1.0); 4], "{selector}: {style:?}");
        assert!(
            style.border_colors.iter().all(|c| c & 0xFF == 0),
            "{selector} has glass's edge: {style:?}"
        );
    } else {
        assert_eq!(
            style.background_color,
            Some(0xFFFFFFFF),
            "{selector}: {style:?}"
        );
    }
}

/// Whether the row `selector` of `screen` is the raised, picked one.
pub fn is_raised(screen: &Screen, selector: &str) -> bool {
    screen
        .view_style(selector)
        .ok()
        .flatten()
        .is_some_and(|style| style.background_color == raised())
}
