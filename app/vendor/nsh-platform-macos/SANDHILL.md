# Sandhill's copy of nsh-platform-macos 0.12.0

Source: crates.io release `nsh-platform-macos` 0.12.0
(<https://github.com/longbridge/nsh>), Apache-2.0 (`LICENSE-APACHE`).
Used through `[patch.crates-io]` in `app/Cargo.toml`. Copied again from
0.12.0 on 2026-12-30 (`docs/design/nsh-0.12.0-upgrade.md`), after 0.11.1 the
same day, 0.11.0 on 2026-12-25, 0.10.0 on 2026-12-16 and 0.9.0 on 2026-12-11
(Q1239).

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
  on the trackpad hand the gesture over at the edge, as before. Since 0.12.0
  a slanted scroll moves two views, one each way (#7881), and each glides by
  itself: only the glide that ran into its edge is handed on. A mouse's
  notches glide too since 2026-12-30 (`smooth_wheel`, `app/src/screens.rs`):
  such a view counts as at its edge once its last notch points there
  (`can_scroll`), not when its glide arrives, or the notches in between went
  nowhere.
- `src/view.rs`, `src/native.rs` and `src/output_wheel.js`: an ongoing
  notebook scroll stays with the host as embedded WebKit views pass under
  the pointer. A scroll started over a web page is handled there while it
  can move. The wheel bridge passes unused steps out to the containing
  scroll views. Sandhill uses this for the capped scroll boxes around cell
  outputs. A page can't tell a mouse's notch from two fingers, so the input
  notes which it was (`web_notched`), and an unused notch glides as others do.
- `src/mount.rs`: a scroll view knows from the start that it scrolls
  sideways (2026-12-25). nsh-core makes a view inside a scroll view after
  the layout, and sends that view's `ScrollConfig` after the batch's
  commands, so a horizontal `contentOffset`, or a `scroll_to` sent as the
  view is made, went along the wrong axis: x was lost, and 0 reported.
  `Mounter::begin_batch` now looks the direction up for the views the batch
  makes. The numbers table (`start_offset` in nsh-base's copy) and the
  Guide's sample table start where they were scrolled this way. The tests'
  driver makes every view at once and never shows the fault: check a change
  here in a window. `Core::ensure_created` sends the behaviour before the
  commands for the same reason, and would be the place for it in nsh.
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
- `src/text.rs`: a text's height is a whole point, rounded up, as it was up to
  0.11.1 (2026-12-30, two calls). The release takes the lines' exact height
  (#8496). Sandhill's interface lines are 1.35 times their size, so ten labels
  of 12 points under one another would take 162 points in place of 170, and
  every page would move up a little. The lines stay on a whole point in their
  row too (`prepare_core`, one line): the release puts them on a pixel of the
  screen, as a browser does (#7955), half a point to a point higher in
  Sandhill's rows. The tests' driver measures text roughly and can't show
  either: check a change here in a window, or with a small program on the Mac's
  own text.
- `src/text.rs` (`prepare`): a text that the editor measures and that names no
  language is in the one nsh-base's copy gives (`nsh_base::measured_language`,
  2026-12-31). Why, and when it can go, is in that copy's `SANDHILL.md`.
- `src/image.rs` (`stays`): from one file of this Mac to another, a view
  keeps the picture it shows until the new one is decoded, as a browser does
  (2026-12-31). The release empties the view first: a figure drawn again was
  blank for a moment, about a tenth of a second for one of 6000 by 4000
  pixels. One that fails to load still empties it. Pictures of the web, of
  the app's own and in an address (`data:`), and views with a placeholder, are
  as in the release. The tests' driver decodes no pictures: check a change
  here in a window.
- `src/selectable_view.rs`: three clicks on a document of lines
  (`SelectionDocument`, below) select all of it, as they select a whole
  text elsewhere (2026-12-25; since 2026-12-13 as part of the change that
  0.11.0 made needless). The release takes the one line clicked, which in
  `app/src/long_output.rs` is a piece of 50 of the output's lines.
- `src/file_requests.rs` and `src/lib.rs`: `folders_too`, a filter that
  lets an open dialog for files take a folder too (2026-12-25). 0.10.0's
  `OpenDialog::files_and_folders` did this; 0.11.0's `FileDialog` picks
  files or folders, not both. Sandhill's choosers that take either (a 10x
  folder or a file, a skill's folder or its zip) use it.
- `src/surface.rs`, `src/keyboard.rs` and `src/text_input.rs`: what is
  typed right behind a press is typed where the press was (2026-12-26). A
  press reaches the app on the engine's thread, and the keyboard goes to its
  new place with a later batch. A key in between was lost, or went where the
  keyboard had been: into the cell of a notebook edited before, or into the
  chat box. 0.10.0 did the same. The key monitor now notes presses too, and
  the first key after one waits in `Surface::await_press` until the engine
  has answered them (`EngineControl::flush`; two seconds at most), as a
  resize waits for its layout. Fields that take the keyboard at the next
  frame (`auto_focus`) take it then (`focus_waiting`). A key that the app
  acts on counts as a press does: what is typed right behind Tab or Return
  in the numbers table is for the cell it goes to. The engine is asked twice,
  as the app binds its keys once it hears that a view has the keyboard. A
  key held down waits for nothing. And a field told to
  take the keyboard in the batch that makes it goes the same way: at once, it
  came before the field's settings, which ended the editing again. What an
  app does only in a later frame is not waited for. The tests' driver
  answers a press before the next key and never shows the fault: check a
  change here in a window, with the check aid's `click-type`
  (`app/src/checks.rs`), in the numbers table, a notebook, a Quarto page,
  the chat box, the Console and the Terminal.

## What went with 0.12.0

- **Following the Mac's Light and Dark while the window is hidden**
  (`src/system.rs`). The release observes the application's appearance
  itself (`effectiveAppearance`, by key-value observing) and reads the colour
  scheme from it while no window shows.

## What went with 0.11.0

- **Copying a long output whole** (`src/long_text.rs`, `Reach` and its
  calls in `src/selectable_view.rs`). `nsh_core::selection` has a
  `SelectionDocument`: a selectable view given one copies the lines that
  have no view, and Select All and Shift+Cmd+Up or Down reach the text's
  ends (#7388, made for the DiffView). `app/src/long_output.rs` gives its
  pieces as the document's lines. The two calls it uses
  (`__selection_document`, `__document_line`) are hidden from nsh's
  documentation, so look at them first when nsh moves on.
- **Popups that let the pointer through** (`src/popup.rs`). The release
  sets the panel's mouse handling before the panel shows, and keeps
  `pointerEvents: none` overlays click-through. The
  [issue draft](../../../docs/design/nsh-issue-tooltip-pointer.md) was
  never posted.

## What 0.12.0 already provides

- `src/view.rs` routes the Edit menu's Copy and Select All through the
  focused child's root. Copy validation and Services also use that root
  via `menu_surface` (since 0.10.0).
- `system::apply_appearance` sets the appearance of the standalone
  application, its windows, root and popups, and new windows inherit it
  (since 0.10.0).

The wheel handoff for AppKit text inputs does not cover scrolling WebKit
outputs or handing off a nested native scroll view's remaining glide. The
release still lacks a code-only ligature switch, an app's own accent
colour under Multicolor, a dialog for files and folders at once, a
horizontal scroll view's start inside another scroll view (#9180, on nsh's
main, may bring it), and keys that wait for the press before them.
Return to the crates.io release once upstream offers these behaviors.
