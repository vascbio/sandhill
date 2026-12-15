# Sandhill's copy of nsh-platform-macos 0.9.0

Source: crates.io release `nsh-platform-macos` 0.9.0
(<https://github.com/longbridge/nsh>), Apache-2.0 (`LICENSE-APACHE`).
Used through `[patch.crates-io]` in `app/Cargo.toml`. Copied again from
0.9.0 and every change below re-applied on 2026-12-11 (Q1239; before:
0.8.1, from 2026-12-04).

The release's `tests/` folder and `Cargo.lock` are left out, with the
`[[test]]` entries of `Cargo.toml` that point into `tests/`
(Juanjose, 2026-12-04, `docs/design/less-code-plan.md`). Leave them out
again when the copy is made from a newer release.

- `src/input.rs` and `src/scroll.rs`: a nested scroll view configured
  with `bounces(false)` can pass subsequent turns to a scrollable ancestor
  at its edge. Mouse wheels, trackpad gestures and momentum keep their
  current owner otherwise, even as other views pass under the pointer.
  Since 0.8 nsh glides a flick itself, as `NSScrollView` does, and the
  system's momentum events move nothing. So a glide on such a view that
  runs into its edge hands the speed it has left there to the ancestor,
  which glides on with it (`scroll::glide`, `input::glide_out`); the
  system's momentum ending stops that glide as it stops any. Fingers still
  on the trackpad hand the gesture over at the edge, as before.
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
  nsh 0.9.0 still follows only the root view's appearance (checked
  2026-12-11).

- `src/text.rs` and `src/lib.rs`: ligatures can be turned off in code
  (2026-11-29, General's Ligatures switch). nsh 0.7.1 has no ligature
  setting, and its `fontVariant` only turns OpenType features on. A bit nsh
  does not define, `CODE_LIGATURES_OFF` (0x80, above nsh's five), set on a
  window's root and inherited as any `fontVariant`, turns `liga`, `clig`
  and `calt` off for monospaced fonts; proportional fonts (the interface)
  keep theirs. It is part of the font cache's key and the layout's, so a
  change lays text out again. `without_ligatures` gives an `NSFont` the
  same settings, for the Terminal's AppKit grid. nsh 0.9.0 added
  `fontFeatureSettings` (#4926), which can turn features off, but for
  every font a view uses, the interface's included, and not from the
  window's root down to code alone; so the bit stays, now applied with
  those settings (a feature the settings name keeps their value).
- `src/view.rs`: the Edit menu's Copy and Select All (`copy:`,
  `selectAll:`) find their window's surface from a focused view inside
  the root too, as its keys do (2026-12-03). nsh 0.7.1 looked only at the
  view itself, which only a root has, so with a `focusable` view focused
  (the Console's runs after a press in them) Copy copied nothing. nsh
  0.9.0 first runs the key's binding where the focus is (a table's
  cells), and greys Copy out when there is nothing to copy
  (`validateMenuItem`), but still asks the view itself: Copy and Select
  All take their surface from the root above a focused view, and so does
  the check of whether Copy can copy, without entering the input as a
  key does.
- `src/long_text.rs` (new), `src/lib.rs` and `src/selectable_view.rs`:
  a copy from a long output drawn as a virtual list of pieces takes the
  whole selection (2026-12-13, `docs/design/performance-plan.md`, phase
  3; `app/src/long_output.rs`). nsh 0.9.0 selects across the texts of a
  selectable view and keeps the list rows at the selection's two ends
  rendered, but a copy takes only the texts that have views, and Select
  All and Shift+Cmd+Up or Down reach only those: with 39,377 lines in
  pieces of 50, a selection past the screen copied its ends and what was
  on screen. The app registers the whole text with where each piece
  starts (`long_text::register`) and names each piece's view
  (`long_text::piece_id` as its test id). When both ends of a selection
  are pieces of one registered text, Copy, the Services and Speech take
  what lies between them from that text; Select All, three clicks and
  Shift+Cmd+Up or Down are remembered (`Reach`) so that they take all of
  it, or from the anchor to its start or end, and the pieces that come
  into view while scrolling are highlighted too. Anything else selected
  in a selectable view copies as nsh copies it. Checked in the app with
  the check aid's `selected` against the printed file (the plan has the
  numbers).
- `src/popup.rs`: configure the child panel's mouse handling before it
  appears, and keep `pointerEvents: none` overlays click-through. In
  nsh 0.9.0 the panel's transparent shadow can take the mouse from a
  stationary trigger as its tooltip appears. AppKit sends an exit to the
  trigger's window, the tooltip closes, and the mouse enters again. The
  plot window's Copy plot made this visible (2026-12-15).
  See the [unposted upstream issue draft](../../../docs/design/nsh-issue-tooltip-pointer.md).

nsh 0.8.1 has none of these (checked 2026-12-04): a scroll view at its
edge still keeps the rest of a scroll, web views still take every scroll
over them, the host still follows only its root view's appearance,
`fontVariant` still has no ligature setting, and Copy and Select All
still ask the view itself. Nor has 0.9.0 (checked 2026-12-11), as each
item says; the long text's copy was added on 0.9.0. Return to the crates.io release once upstream offers the same
behavior.
