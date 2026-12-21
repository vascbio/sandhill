# Sandhill's copy of nsh-platform-macos 0.10.0

Source: crates.io release `nsh-platform-macos` 0.10.0
(<https://github.com/longbridge/nsh>), Apache-2.0 (`LICENSE-APACHE`).
Used through `[patch.crates-io]` in `app/Cargo.toml`. Updated to 0.10.0
on 2026-12-16, after 0.9.0 on 2026-12-11 (Q1239).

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
- `src/system.rs`: the standalone runner observes
  AppKit's application appearance so System keeps following macOS when the
  host window is hidden. The release still derives the scheme from the
  root view and watches the root's appearance changes.
- `src/system.rs` and `src/lib.rs`: the app's own accent colour while the
  theme colour of System Settings → Appearance is Multicolor (2026-12-20,
  Juanjose's Q1536: Sandhill's navy there; `app/src/lib.rs`). With
  Multicolor the Mac lets each app use the colour it names, but AppKit
  reads that name (`NSAccentColorName` in `Info.plist`) from a colour in
  the bundle's compiled asset catalogue: Sandhill's `Assets.car` holds
  only the icon (`app/assets/icon/make.mjs`, with Xcode's actool), and the
  program also runs outside a bundle (its checks and test windows), where
  nothing is read; there Multicolor and Blue both give
  `controlAccentColor` the same blue. So `set_app_accent_color` keeps the app's colour, and
  `accent_color()` gives it while `AppleAccentColor` is absent from the
  user's defaults, as System Settings leaves it for Multicolor (a
  `-AppleAccentColor N` launch argument names a colour for one program).
  Because a switch between Multicolor and Blue changes no colour AppKit
  gives, the release's `NSSystemColorsDidChangeNotification` need not
  come; the host also hears System Settings'
  `AppleColorPreferencesChangedNotification` on the distributed centre.
  AppKit holds distributed notifications back while another app is in
  front, as System Settings is while the colour is changed, so the
  observer (`Observer`'s `themeColorChanged:`) asks for it at once with
  `NSNotificationSuspensionBehaviorDeliverImmediately`, and the colour is
  also read again when the app comes to the front.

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
  nsh 0.10.0 the panel's transparent shadow can take the mouse from a
  stationary trigger as its tooltip appears. AppKit sends an exit to the
  trigger's window, the tooltip closes, and the mouse enters again. The
  plot window's Copy plot made this visible (2026-12-15).
  See the [unposted upstream issue draft](../../../docs/design/nsh-issue-tooltip-pointer.md).

## What 0.10.0 already provides

- `src/view.rs` routes the Edit menu's Copy and Select All through the
  focused child's root. Copy validation and Services also use that root
  via `menu_surface`. Sandhill dropped its Edit menu patch.
- `system::apply_appearance` sets the appearance of the standalone
  application, its windows, root and popups. New windows inherit the
  chosen appearance. Sandhill dropped its window override and retained
  only the standalone observation and scheme read above.

The non-activating popup panels still set mouse pass-through in `follow`,
after they can appear, and still test only the overlay's frame there.
The wheel handoff for AppKit text inputs does not cover scrolling WebKit
outputs or handing off a nested native scroll view's remaining glide.
The release still lacks a code-only ligature switch and does not recover
the intervening virtual rows when copying a long selection. Return to the
crates.io release once upstream offers these behaviors.
