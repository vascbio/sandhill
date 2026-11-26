# Sandhill's copy of nsh-platform-macos 0.7.1

Source: crates.io release `nsh-platform-macos` 0.7.1
(<https://github.com/longbridge/nsh>), Apache-2.0 (`LICENSE-APACHE`).
Used through `[patch.crates-io]` in `app-next/Cargo.toml`.

- `src/input.rs` and `src/scroll.rs`: a nested scroll view configured
  with `bounces(false)` can pass subsequent turns to a scrollable ancestor
  at its edge. Mouse wheels, trackpad gestures and momentum keep their
  current owner otherwise, even as other views pass under the pointer.
- `src/view.rs`, `src/native.rs` and `src/output_wheel.js`: an ongoing
  notebook scroll stays with the host as embedded WebKit views pass under
  the pointer. A scroll started over a web page is handled there while it
  can move. The wheel bridge passes unused steps out to the containing
  scroll views. Sandhill uses this for the capped scroll boxes around cell
  outputs.
- `src/system.rs` and `src/window.rs`: the standalone runner observes
  AppKit's application appearance so System keeps following macOS when the
  host window is hidden. Explicit Light and Dark apply to windows opened
  later too, and switching back to System clears the host's override.

Return to the crates.io release once upstream offers the same behavior.
