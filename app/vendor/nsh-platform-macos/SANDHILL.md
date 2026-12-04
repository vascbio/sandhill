# Sandhill's copy of nsh-platform-macos 0.7.1

Source: crates.io release `nsh-platform-macos` 0.7.1
(<https://github.com/longbridge/nsh>), Apache-2.0 (`LICENSE-APACHE`).
Used through `[patch.crates-io]` in `app/Cargo.toml`.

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

- `src/text.rs` and `src/lib.rs`: ligatures can be turned off in code
  (2026-11-29, General's Ligatures switch). nsh 0.7.1 has no ligature
  setting, and its `fontVariant` only turns OpenType features on. A bit nsh
  does not define, `CODE_LIGATURES_OFF` (0x80, above nsh's five), set on a
  window's root and inherited as any `fontVariant`, turns `liga`, `clig`
  and `calt` off for monospaced fonts; proportional fonts (the interface)
  keep theirs. It is part of the font cache's key and the layout's, so a
  change lays text out again. `without_ligatures` gives an `NSFont` the
  same settings, for the Terminal's AppKit grid.
- `src/view.rs`: the Edit menu's Copy and Select All (`copy:`,
  `selectAll:`) find their window's surface from a focused view inside
  the root too, as its keys do (2026-12-03). nsh 0.7.1 looked only at the
  view itself, which only a root has, so with a `focusable` view focused
  (the Console's runs after a press in them) Copy copied nothing.

Return to the crates.io release once upstream offers the same behavior.
