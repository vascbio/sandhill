# Sandhill's look beside shadcn-nsh's Apple theme, again (v0.20.0)

Juanjose, 2026-12-16. Status: **answered and approved** (2026-12-16): A, B
and C adopted, D not; built the same day in the order A, B, C, one commit
each. The pictures are in
`docs/design/ui/look-shadcn-compare-2/`; the questions page is
`docs/design/ui/look-shadcn-compare-2/questions-page.html`.

## Juanjose's answers (2026-12-16)

Every recommended answer, on the questions page:
- **A: adopt.** Separators, groups' edges and the floating edge take
  macOS's own `separatorColor`, black at 10% in Light and white at 12% in
  Dark; fields' and plain buttons' edges keep the line of 2026-12-08 as
  a control edge of their own.
- **B: adopt.** The slider's rail is the thin bars' track, the text at
  12%.
- **C: adopt.** The 40 edges in Kit's old `glass_edge` take the line, at
  half a point; `glass_edge` goes.
- **D: no.** Menus, popovers and tooltips keep the one solid floating
  surface.
- **The set: approve.** Built in the order A, B, C, each its own step and
  commit, with its `look.md` lines rewritten as it is built.

## What Juanjose asked

Compare Sandhill's look again with shadcn-nsh's Apple theme (its Liquid
Glass theme), now at v0.20.0, and see what else is worth borrowing. The
first comparison (`docs/design/done/look-shadcn-compare-plan.md`, read at
commit `537c398b` of 2026-12-06) gave six picks, all built on 2026-12-08:
Dark's popups lighter (Q960), one focus ring (Q961), the arrow over
controls (Q962), one labelled button with a pressed look (Q963),
half-point see-through lines (Q964), an off switch that shows (Q965).

As before, shadcn-nsh's controls are TSX for nsh's JavaScript layer and
Sandhill draws with nsh 0.10.0 from Rust with `js` off, so only values
and ideas can be borrowed.

## Short answer

Most of what changed in the Apple theme between `537c398b` and v0.20.0
(`ef7fe7f5`, 2026-12-16) is renamed, not changed, and the one large
change, glass on menus and dialogs, fails the theme's own contrast rule
with Sandhill's colours. What it points at is worth more: three places
where Sandhill still draws Kit's old colours or a value no Mac source
backs.

- **A. Lines as the Mac draws them** (recommended): separators, groups'
  edges and the floating edge take macOS's own `separatorColor`, black at
  10% in Light and white at 12% in Dark. Light's lines get lighter
  (Finder's); Dark's stay as they are.
- **B. One track** (recommended): the slider's rail takes the track the
  thin bars and the off switch already use, the text at 12%. In Dark
  today's rail all but vanishes (1.07:1).
- **C. The old edge colour retires** (recommended): 40 edges still drawn
  in Kit's old `glass_edge` (bars' and rows' edges in the Packages pane,
  Jobs, Git, the Guide's footer and step list) take the line. Today they
  show in Dark but not in Light (1.02:1).
- **D. Glass menus** (not recommended): the theme's frosted menus and
  popovers, now drawable with nsh 0.10.0. With Sandhill's muted text the
  theme's own rule fails (2.6:1 and 2.5:1, 4.5 needed).

## What changed in the theme, 537c398b to v0.20.0

Read from a clone of `github.com/aningdev/shadcn-nsh` at the tag v0.20.0
(`ef7fe7f5`, "chore(release): v0.20.0 (#1077)"), against `537c398b`:
`packages/theme/themes/apple/index.ts` (its values, which its README says
win), `README.md`, `DESIGN.md`, `packages/theme/materials.ts` and the
v0.20.0 and earlier entries of `CHANGELOG.md`. Nothing of it was run.

**Renamed, not changed** (Theme v5 to v7): `surface` is `secondary`,
`rail` is `track`, `knob` is `thumb`, `pressed` is `press`, `accent` is
`primary`, `plate` is `tabs.indicator`, `fill`'s accent surface is
`primary`. Their values are the same. The springs, the popover and
dialog entrances, the press's stretch and follow, the shadows and the
corners are unchanged for Apple; the base theme's new 0.97 press over
180 ms doesn't reach Apple (CHANGELOG, v0.20.0).

**Changed:**

1. **The line in Light**, `UIColor.separator` at 29%, is now at 20%
   (`oklch(... / 0.2)`). Dark stays at 60%. The change came inside a
   refactor (#800, `0f33618e`, "Looks are pixel-identical in the six
   themes") with no reason given; the comment above it and the README
   still say 29%.
2. **Glass by level.** Per-surface materials (`appleGlass(...)`, blur,
   saturation, a refraction shader on the `glass` layer) are gone. Every
   surface has an opaque fill, and five roles add `glass: { level }`:
   the chrome (sidebar and toolbars), the overlay (menus and popovers)
   and the hint (tooltips) are `regular`, the modal (dialogs) `thick`
   (`materials.ts`, `GLASS_LEVEL`: the fill at 75% and 85% over the
   blur; the overlay was 88% before). Glass edges are `GLASS_EDGE`,
   white at 60% (Light) and 18% (Dark). On a Mac the overlay maps to
   AppKit's menu and popover materials, the modal to the sheet's, the
   hint to the tooltip's, macOS 26's `glassEffect` where there is one.
   For now popups get a CSS-like blur instead: the native popup material
   waits on nsh#6124 (CHANGELOG, v0.20.0). The theme's rule for glass:
   text reaches 4.5:1 on the fill over black and over white, with no
   allowance for the blur.
3. **The tabs' track** keeps an inset shade (`edge: "none"` became
   `shade: "inset"`).
4. **A toggle button that is on** is the system blue with white
   (`pressed: { face: "primary" }`), as `NSSegmentedControl` and a
   toolbar's chosen tool.
5. **A field under the pointer** darkens its edge to the muted text
   colour (`field.hover.edge`), from nsh's own gallery.
6. **A list's chosen row** takes the accent (`list.option.highlight:
   "accent"`), AppKit's selection in a focused list.
7. **The slider and the progress bar share one track** ("the slider and
   the progress bar are one rail", README).

Where the README and `index.ts` disagree, `index.ts` wins (the README
says so): the line (29% against 0.2) and the picked tab ("0.5px and
`0 1px 2px` 6%" against `shadow: null`).

## What nsh 0.10.0 can draw

This decides what Sandhill could take of the theme's glass:

- `backdrop_blur(px)`: what is behind a view, blurred (`backdropFilter`;
  on a Mac drawn by an `NSVisualEffectView`, Core Animation's own
  filters doing nothing in AppKit windows: `nsh-platform-macos`,
  `visual.rs`).
- `macos_backdrop(MacOsBackdrop)`: an `NSVisualEffectView` with AppKit's
  own material (`Menu`, `Popover`, `Sheet`, `ToolTip`, `HudWindow`,
  `Sidebar` and the others), blending within the window or behind it,
  following the window's active state or not (`nsh-core`, `effects.rs`).
  Sandhill already draws its side columns this way: `look::side_pane`
  with the `Sidebar` material behind the window.
- `glass_effect(GlassEffect::Regular | Clear)`: macOS 26's
  `NSGlassEffectView`, with `glass_tint_color`. This Mac runs macOS 27.

Sandhill's menus and popups are views in the same window: nsh shows an
`overlay()` on top of its window's root view, and puts it in a panel of
its own only when it asks to reach past the window's edge
(`beyond_root`, `nsh-platform-macos`, `popup.rs`), which none of
Sandhill's does. So a `Menu` material blending within the window
would blur the window's own content under them. The first comparison
said frosting them "would need a blur inside the window that its menus
don't have today": nsh 0.10.0 has it now.

## The Mac's own colours, measured

`NSColor` on this Mac (macOS 27.2.1), in Aqua and DarkAqua, with Swift:

| | Light | Dark |
| --- | --- | --- |
| `separatorColor` | black at 10% | white at 12% |
| `quaternaryLabelColor` | black at 9.8% | white at 9.8% |
| `controlBackgroundColor` | white | #1E1E1E |
| `unemphasizedSelectedContentBackgroundColor` | #DCDCDC | #464646 |
| `gridColor` | #E6E6E6 | #1A1A1A |

Sandhill's lines took UIKit's separator (Q964), an iPhone value. The
Mac's own is lighter in Light (#E6E6E6 on white, Sandhill's #C6C6C6) and
the same, within a level, in Dark.

## Sandhill today and the theme, part by part

Sandhill's values from `app/src/look.rs`, `app/src/window.rs`,
`app/src/welcome/widgets.rs` and `docs/decisions/look.md`, at Interface
size 14 (General's default), main at `e8ed496e`. "As on 2026-12-08"
means the first comparison's answer stands and neither side changed.

| Part | Sandhill today | Apple theme v0.20.0 | Borrow? |
| --- | --- | --- | --- |
| **Lines** | Half a point, grey at 29% (Light) and 60% (Dark), everywhere (Q964). | Half a point; `line` at 20% in Light, 60% in Dark; control edges (`border`, `input`) are their own colours. | **A: the Mac's own separator** (10% / 12%) for separators, groups' edges and the floating edge. Not the theme's 20%: no source backs it. |
| **Old edges** | `glass_edge`, Kit's #E5E5E5 at 10% and #262626 at 55%, on 40 edges. | One `line` for every rule. | **C.** |
| **Slider** | 4-point rail, Kit's #E5E5E5 / #262626 at 80%; round 16-point knob. | One `track` with the progress bar; capsule knob 20 × 16. | **B: the track.** The knob's shape: as on 2026-12-08, no. |
| **Progress bars, off switch** | The text at 12% (`BAR_TRACK`, Q927; the switch since Q965). | `track`. | Already one track; B joins the slider. |
| **Menus, popovers, tooltips** | One solid floating surface: white / #2C2C2C, half-point edge, 12 corners, one soft shadow (look refresh Q8, Q960). | Glass, the fill at 75% over the blur; dialogs at 85%. | **D: not recommended** (below). |
| **Side columns** | AppKit's sidebar material behind the window; General's See-through lays AppKit's opaque sidebar over it (`glass.rs`, `look::glass_mix`). | Chrome is regular glass (macOS 26's `glassEffect`). | **No.** See-through (2026-12-01) works on the sidebar material; `glassEffect` would replace it, and the rule is Finder's sidebar. |
| **Tabs and segments** | A faint wash, no edge; the picked pill raised. | The track with an inset shade. | **No.** `look.md`: "a faint neutral wash with no edge". |
| **Toggles that are on** | The text at 10% (`ON_TINT`). | The system blue with white. | **No.** `look.md`: the accent is for the one main button, focus and links, and never an icon's colour. |
| **A list's chosen row** | Raised and neutral (`look::selected`, Q7). | The accent. | **No.** Settled (look refresh, question 7). |
| **Fields** | 25 high, corners 6, half-point edge, no fill; the focus ring while editing (Q961). | A fill (white / `secondary`), and the edge darkens under the pointer. | **No.** AppKit's text fields don't change under the pointer; the hover edge is the web gallery's. |
| **Press** | Washes and darkening, nothing changes size (Q963). | Sinks to 97% and stretches 12% along a drag, up to 6 points toward the pointer (Liquid Glass). | **No.** `look.md`: "Nothing shrinks when pressed"; motion is small, quick, no bounce. |
| **Switch** | 28 × 16, a round 12-point knob, raised; navy knob in Dark. | 40 × 18 small, capsule knob, the knob grows a third and clears while held. | **No**, as on 2026-12-08 (size and knob kept with Q965). |
| **Focus ring, pointer, buttons, red buttons** | As built on 2026-12-08 (Q961–Q963). | Unchanged. | As on 2026-12-08. |
| **Corners, sizes, density, text, dim, motion, colours** | As settled. | Unchanged. | As on 2026-12-08. |

## The candidates

### A. Lines as the Mac draws them (recommended)

**Today.** Every line is grey (rgb 60) at 29% in Light and (rgb 84) at
60% in Dark (Q964, the Apple theme's UIKit separator of 2026-12-08). In
Light that is #C6C6C6 on white (1.7:1), darker than AppKit's own
`separatorColor`, black at 10%: #E6E6E6 on white (1.25:1).
The theme itself has since lowered it to 20%, with no source.

**Change.** Separators, groups' edges and the floating edge take
`NSColor.separatorColor` as macOS 27 gives it: **black at 10% in Light,
white at 12% in Dark**, half a point as now. Fields' and plain buttons'
edges keep today's line, so a field still reads as a place to type (the
theme keeps control edges apart from `line` too).

| | Today | After |
| --- | --- | --- |
| Light, on white | #C6C6C6, 1.71:1 | #E6E6E6, 1.25:1 |
| Light, on the side column (#F6F6F6) | #C0C0C0, 1.68:1 | #DDDDDD, 1.26:1 |
| Dark, on the editor (#1E1E1E) | #3E3E3E, 1.56:1 | #393939, 1.44:1 |
| Dark, on a card (#2C2C2C) | #444444, 1.43:1 | #454545, 1.46:1 |
| Dark, on the side column (#383838) | #494949, 1.30:1 | #505050, 1.45:1 |

Lines stay lighter than the surface in Dark, the rule Q964 was for.
Light's pages get calmer: Juanjose found the Guide's pages busy
(2026-12-13, 2026-12-15).

**Goes against.** `look.md`, Glass, colours and tabs: lines ("groups'
edges, separators, field and button edges, the floating edge") are "neutral
grey at 29% in Light and 60% in Dark (rgb 60 and 84), the Apple theme's
separator". Two things change: the numbers and their source, and the one
colour for all of them, since fields' and plain buttons' edges keep
today's as a colour of their own. Half a point, see-through and lighter
than the surface in Dark stay.

**Work.** `look::LINE` and `LINE_A` become the Mac's; a second value,
`look::CONTROL_EDGE`, keeps today's for fields and plain buttons
(`welcome::widgets::field`, `look::button_look`).

**Pictures:** `lines-before-*.png`, `lines-after-*.png`.

### B. One track (recommended)

**Today.** The slider (General's See-through) still draws Kit's rail,
#E5E5E5 and #262626 at 80%. In Dark that is #242424 on the editor,
1.07:1, a groove: the problem Q965 fixed for the off switch. The thin
bars and the off switch use the text at 12% (`look::BAR_TRACK`).

**Change.** The slider's rail is the same track: the text at 12%. Light
hardly changes (#E2E2E2 for #E5E5E5); Dark's rail shows, #383838 on the
editor (1.42:1) and #454545 on a card. The theme's own rule since
v0.20.0: "the slider and the progress bar are one rail".

**Goes against.** Nothing settled.

**Work.** One line in `welcome::widgets::slider`.

**Pictures:** `track-before-*.png`, `track-after-*.png`.

### C. The old edge colour retires (recommended)

**Today.** `Palette::glass_edge`, Kit's #E5E5E5 at 10% and #262626 at
55%, still draws 40 edges: rows and bars in the Packages pane, Jobs, Git
and its menus, the Guide's footer and step list, the R and Python
review's foot, the document's missing-packages bar, the history and the
viewer. In Light it is #FCFCFC on white (1.02:1): those edges don't
show. In Dark, #222222 on the editor (1.05:1), and darker than the side
column, a groove: the same faults Q964 fixed for every other line.

**Change.** They take the line, A's colour if A is adopted (#E6E6E6 and
#393939), today's otherwise, and half a point, as every line: 20 of
the 40 are 1 point today (`border_1()` or `px(1.0)`: the Guide's footer
and step list, Explore's column edge, the reads' and design pages'
boxes, the images Guide's). `glass_edge` goes.

**Goes against.** Nothing settled.

**Work.** The 40 places read `p.line` at `look::HAIRLINE`; `glass_edge`
leaves the palette.
Each is checked in Light and Dark, since edges that didn't show will.

**Pictures:** `edge-before-*.png`, `edge-after-*.png` (drawn with A's
colour, the footer's edge half a point).

### D. Glass menus and popovers (not recommended)

**What it would be.** Menus, dropdowns and tooltips on AppKit's own menu
material, blurring the window under them (`macos_backdrop`, `Menu`,
within the window), the floating colour laid over it at the theme's 75%.
Cards and dialogs would stay solid.

**Why not.** The theme's own rule for glass (text 4.5:1 on the fill over
black and over white, no allowance for the blur) fails with Sandhill's
muted text: #737373 on white at 75% over black is 2.6:1; #A3A3A3 on
#2C2C2C at 75% over white is 2.5:1; `look.md` asks 4.5. The text itself
passes (10.8:1 and 5.9:1); the shortcut keys and group names, fainter
still, fail further. A fill high enough to pass reads as solid. It would
also undo the floating surface Juanjose chose (look refresh question 8,
Q960) and put a native view under every menu, completion list and
tooltip, whose text nsh then draws as views of their own above it
(`decor.rs`), a cost to measure first.

**For it.** The Mac's own menus on macOS 26 and later are glass, and
`look.md` keeps "Menus the Mac draws ... as macOS draws them".

**No pictures.** The screen was locked: the window server draws the
blur, and pictures taken inside the app (`shot-views`) can't show it. A
flat fill would not be a fair picture of glass.

**Goes against.** `look.md`, Popups and dropdowns: "one floating
surface: white in light, ... `#2C2C2C`".

## What goes against settled decisions

- **A**: the line's numbers in `look.md` (Q964), and its one colour for
  every line: fields' and plain buttons' edges get their own.
- **B, C**: nothing.
- **D** (not recommended): `look.md`'s one floating surface (look
  refresh question 8, Q960).
- Every "No" in the table keeps a settled rule; none is reopened.

## Licence

shadcn-nsh is MIT (© 2026 Aning); its controls adapt nsh's gallery
(Apache-2.0, its `NOTICE`), and `materials.ts` says so of its glass
edge. A, B and C borrow numbers and ideas (and A's numbers are macOS's
own, measured), so `docs/decisions/licences.md`'s rule for code taken
from elsewhere doesn't come into play: nothing is copied.

## Building it (after approval)

Each adopted pick its own step and commit, checked in Light and Dark with
the check aid's `shot-views`, and its `look.md` lines rewritten as it is
built:

1. A: `look::LINE`, `LINE_A` and `CONTROL_EDGE`; fields and plain buttons
   take `CONTROL_EDGE`; a test that Dark's line stays lighter than the
   editor, a card and the side column.
2. B: the slider's rail.
3. C: the 40 edges take the line; `glass_edge` goes.

## Questions for Juanjose

On the questions page, each under its pictures:

- **A**, lines as the Mac draws them: adopt (recommended), or keep
  today's.
- **B**, one track for the slider: adopt (recommended), or keep.
- **C**, the old edge colour retires: adopt (recommended), or keep.
- **D**, glass menus and popovers: no (recommended), or a measured trial
  first.
- **The set**: build what was adopted in the order A, B, C, each its own
  step (recommended), or wait.

## Pictures

In `docs/design/ui/look-shadcn-compare-2/`, each Today and After, Light
and Dark, at Interface size 14:

- `<id>-before-light.png`, `-before-dark.png`, `-after-light.png`,
  `-after-dark.png` for `lines` (A), `track` (B) and `edge` (C), and
  `<id>-before.png` and `<id>-after.png`, the Light one above the Dark
  one, for the page.
- `questions-page.html`: the questions page, in Chinese, with the
  pictures.

They were taken in a test app: a throwaway example program (not kept)
that draws Sandhill's own controls from its library at main `e8ed496e`
(`look::group`-style rows, `look::menu_row`, `widgets::slider`,
`widgets::switch`, `look::progress_bar`) beside the same controls with
the one value changed, photographed in Light and Dark by the check aid's
`shot-views` and cropped to the controls. The Mac's screen was locked,
and `shot-views` draws the views itself: it draws no shadows, so in
Light the slider's white knob doesn't show (in the app its shadow raises
it).

## Built (2026-12-16)

In the approved order, each its own commit, with its `look.md` lines
rewritten:

1. **A**: `look::LINE` and `LINE_A` are the Mac's `separatorColor`
   (black at 10%, white at 12%); `look::CONTROL_EDGE` keeps the line of
   2026-12-08 for fields (`welcome::widgets::field` and the eight fields
   that draw their own edge: find, the outline's filter, the side panes'
   filter, a job's command, the blot's and the plate's, the Files tree's
   rename and Git's commit message) and plain buttons
   (`look::button_look`); `docs/design/ui/consistency.html` takes the
   same two colours (`--line`, `--edge`). `lines_show_on_every_surface` holds both.
2. **B**: `welcome::widgets::slider`'s rail is `ink(BAR_TRACK)`.
3. **C**: the 40 `glass_edge` edges take `p.line`, the 20 that were 1
   point (`px(1.0)` or `border_1()`) now half a point, the two menu
   separators drawn as a thin view included; `glass_edge` left the
   palette.

`cargo fmt`, `clippy --all-targets -D warnings` and the app's tests
(1,420 passed, none failed, 1 ignored) pass. The proof page is
`docs/design/ui/look-shadcn-compare-2/built/proof-page.html`: a debug
build of Sandhill in a test home, before (the commit before A) and after,
Light and Dark, cropped to General's groups and slider, the ☰ menu, two
plain buttons (the same, pixel for pixel), the Guide's step list and
footer, and Explore's column edge. The pictures were drawn inside the
app (`shot-views`), which draws no shadows and no glass blur.
