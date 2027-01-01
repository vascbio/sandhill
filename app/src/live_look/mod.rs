//! Tuning the look without building again (`docs/live-look.md`): in a build
//! made by `tools/live-look.sh`, and only there, the numbers in `look.rs` and
//! the files beside it follow a copy of them while Sandhill runs. Any other
//! build, the installed Sandhill's and the tests' too, has none of that: its
//! look is what `look.rs` says.

// It holds only where Sandhill's own code isn't optimised (`on::set`).
#[cfg(all(feature = "live-look", not(debug_assertions)))]
compile_error!("live-look is for development: never with --release (docs/live-look.md)");

#[cfg(feature = "live-look")]
mod on;
#[cfg(feature = "live-look")]
pub(crate) use on::{made, set, start, value};

/// What `make` makes. In a build for tuning the look it is made again at
/// every change, as most of a view reads its numbers only then.
#[cfg(not(feature = "live-look"))]
pub(crate) fn made<E: nsh_core::prelude::IntoElement>(
    make: impl Fn() -> E + 'static,
) -> impl nsh_core::prelude::IntoElement {
    make()
}
