//! Start an Analysis → A study in GEO: its stages, drawn in the page's
//! place while they show. A stand-in until the GEO pages' port fills it
//! (`app/src/welcome/start_screen/start_analysis/geo.rs`).

use nsh_core::prelude::*;

use crate::welcome::Welcome;

/// "A study in GEO": its first stage.
pub fn start(_w: &Welcome) {}

/// Whether a GEO stage shows instead of the page's own (tracked).
pub fn active() -> bool {
    false
}

/// The GEO stages.
pub fn section(_w: &Welcome) -> AnyElement {
    view().into_element()
}

/// Whether the study is being read on a server, so this Mac's readiness
/// doesn't matter.
pub fn on_server() -> bool {
    false
}
