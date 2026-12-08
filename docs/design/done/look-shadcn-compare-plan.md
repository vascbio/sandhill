# Sandhill's look beside shadcn-nsh's Apple theme

Juanjose, 2026-12-08. Status: **built** (2026-12-08): approved (Q960 to
Q966) with all six picks adopted, and built the same day in order 1 to
6, one commit each, then the Signal tab given the same changes.
Drawings and the page are in `docs/design/ui/look-shadcn-compare/`; the
page Juanjose answered on is `look-shadcn-compare-page.html` there.

## Juanjose's answers (2026-12-08)

Every recommended answer:
- **Q960: adopt.** Pick 1: the floating surface in Dark becomes #2C2C2C,
  a step lighter than the editor; Light stays white.
- **Q961: adopt.** Pick 2: one focus ring, 3 points just outside the
  edge, following its corners, the accent at 50% (Light) and 70% (Dark):
  on a field while it edits, on a button, a tab and an icon button when
  Tab brings the keyboard there; not on the message box, the Console's
  prompt or the editor.
- **Q962: adopt.** Pick 3: the arrow over controls, the pointing hand
  only on links.
- **Q963: adopt.** Pick 4: one labelled button, Welcome's filled plain
  look everywhere, with a pressed look: plain ones the text at 8%
  pointed at and 14% pressed, the main button 90% and 80%, red ones
  darkening (black at 8% and 16%).
- **Q964: adopt.** Pick 5: half-point, see-through lines (grey at 29% in
  Light, 60% in Dark) for groups' edges, menu separators, field and
  button edges and the floating edge.
- **Q965: adopt.** Pick 6: the off switch's track the text at 12%, its
  knob raised; the immunofluorescence Guide's toggle becomes the same
  switch.
- **Q966: approve.** Build what was adopted, in the order 1 to 6, each
  its own step and commit, with its `look.md` lines rewritten as it is
  built.

## Juanjose's answers to the follow-up questions (2026-12-08)

Asked in the report after the six picks were built:
- **Q999: lighten.** In Dark a plain button's fill becomes a step
  lighter than the card it sits on: #3A3A3A on the floating surface's
  #2C2C2C (`look::PLAIN_FILL`), so it reads as raised, not a slot; Kit's
  #262626 had become a shade darker than the card once pick 1 lifted it.
  Light is unchanged. Pointed at and pressed still step up from it, and
  its label keeps at least 4.5:1 in every state.
- **Q1000: keep.** The side panes' text actions (Clear Filters, Export,
  Apply, Source) stay plain text with the hover wash.
- **Q1001: add.** Switches and checkboxes reached by Tab show the same
  focus ring, not after a click; a checkbox's ring sits on its box.

## What Juanjose asked

Juanjose pointed at [shadcn-nsh](https://github.com/aningdev/shadcn-nsh)
and asked whether it could improve Sandhill, then: "好的，按你的建议做给我看看先"
("yes, show me first").

shadcn-nsh is a set of copy-in controls for nsh's JavaScript layer, written
in TSX. Sandhill uses nsh from Rust with `js` off, so none of its
components can be used. What can help is:

- its `apple` theme (`packages/theme/themes/apple/`: `README.md` with the
  values and where each comes from, `index.ts` with the values themselves),
  which extends its base theme (`themes/nsh-gallery/index.ts`) and takes
  every value it doesn't set from there;
- its theme architecture (`docs/theme.md`, `docs/ARCHITECTURE.md`): one
  place for colours, corners, lines, surfaces, hover, press, focus,
  disabled and motion;
- its design guide (`.agents/skills/nsh-design-guides/references/design-guides.md`,
  a copy of nsh's own design guide).

Read at its commit `537c398` (2026-12-08). Nothing of it was run.

## Licence

shadcn-nsh is MIT (© 2026 Aning). Its controls adapt nsh's gallery,
under Apache-2.0 (its `NOTICE`); its Solid Glass theme is MIT; its icons
are Lucide (ISC). Every pick below borrows a number or an idea; none
copies code, drawings or text, so the rule for code taken from elsewhere
in `docs/decisions/licences.md` (a GPL-3.0-compatible licence, its notice
shipped in `Resources/licenses`) doesn't come into play. If a later step
did copy code, MIT and Apache-2.0 are both GPL-3.0-compatible: the
copied file would keep its header, and the notice (with `NOTICE` for the
Apache-2.0 parts) would ship with Sandhill's other notices. Sandhill
already draws Lucide's control icons with their notice.

## Sandhill today and the Apple theme, part by part

Sandhill's values are from `app/src/look.rs`, `app/src/window.rs`
(`button`), `app/src/welcome/widgets.rs` (`button`, `switch`, `field`,
`slider`) and `docs/decisions/look.md`, at Interface size 14. The Apple
theme's are from its `index.ts` and README (UIKit's and AppKit's names
for each are the README's). "Apple's own" is said only where it matters
and is sure. Colours were measured where they could be: the dark
window colours below are from the real screenshot of 2026-12-07
(`docs/design/ui/guide-side-columns/today-dark.png`, Glass off).

| Part | Sandhill today | Apple theme | Change? |
| --- | --- | --- | --- |
| **Corners** | 6 for buttons, fields, rows and menu rows; 12 for popups, cards and groups; 4 inside code; tabs and capsules fully round. Circular arcs. | 8 for controls (buttons 5 small, 6 medium, a capsule large), 12 for containers, 16 for dialogs; "continuous" corners (Apple's smooth squircle). | **No.** 6 and 12 already sit where the theme's medium buttons and containers are, and a menu row's 6 inside a 12-point menu with 6 of padding is the concentric pair the design guide asks for. Cards at 16 would go against the settled 12. Continuous corners differ by a fraction of a point at these radii; nsh's Mac drawing can make them (`BorderCurve::Continuous`, `decor.rs`), so they can come along any time. |
| **Lines** (edges and separators) | `line`, opaque, 1 point: #E5E5E5 in Light, #262626 in Dark (group edges, menu separators, field and plain-button edges). The floating edge: 1 point, black 8% / white 9%. | Half a point (one screen pixel on a Retina screen; one pixel on others). Translucent: UIKit's separator, rgb(60, 60, 67) at 29% in Light, rgb(84, 84, 88) at 60% in Dark. | **Yes: pick 5.** In Dark, #262626 is darker than the side columns (#383838), a groove, and all but vanishes on the editor (#1E1E1E, 1.1:1). |
| **Tabs and segmented controls** | Track: the text colour at 5.5% (Light) and 7.5% (Dark); the picked pill white, or the text at 20% in Dark, with a soft shadow. | Track: rgb(118, 118, 128) at 12% / 24%; the picked segment white with a half-point edge and `0 1px 2px` at 6%; #636366 in Dark. | **No.** On white the tracks come out #F2F2F2 and #EFEFF0; on #1E1E1E, #2E2E2E and #333336; the dark picked pill about #575757 against #636366. A few levels apart. |
| **Buttons: size and corners** | 25 high in cards and popups, 19 in rows, 29 on Welcome; corners 6. | 24 / 28 / 32; corners 5 / 6 / capsule. | **No.** Within a point or two. |
| **Buttons: hover** | Plain: the text at 8% (12% in Welcome's). Filled: none in the main window, 90% in Welcome's. | 6% wash; filled 94%. | **No.** Two points of a percent don't show. |
| **Buttons: pressed** | Main window's `button` and the red `danger_button`: no pressed look at all (the red one fades to 90% under the pointer: its label 4.3:1 on a white card). Welcome's: 80% opacity. Icon buttons: the text at 14% (settled). | 16% wash (20% in Dark); filled at 72%; the whole button shrinks to 97% (`press.scale`, from its base theme, used on iOS too). Apple's own push buttons turn darker while pressed and keep their size. | **Yes: pick 4** (a pressed look; no shrinking). |
| **Buttons: plain look** | Two: the main window's is outlined (an edge, no fill); Welcome's and the Guide's are filled (#F5F5F5 / #262626) with an edge. | Secondary filled (`surface`), no edge. Apple's own push buttons are filled. | **Yes: pick 4** (one plain look, filled). |
| **Buttons: disabled** | Icon buttons: faint, no wash, no presses (settled, `look::Off`). Welcome's buttons and switches: 50% opacity. | Content at 40%. | **No.** 40% and 50% look the same. |
| **Fields** | 25 high, corners 6, a 1-point `line` edge, no fill. | White (Light) or `surface` (Dark), edge `border` / `input`. | Only their focus (next row); the rest **no**. |
| **Focus rings** | Fields: **none**. nsh turns off the Mac's own ring (`NSFocusRingType::None`, `vendor/nsh-platform-macos/src/text_input.rs`) and Sandhill draws none. Labelled buttons: none. Icon buttons, chevrons and close buttons: a 2-point solid accent ring. | A 3-point halo in the accent around whatever has the keyboard, fields while they edit. Apple's own fields show the accent ring while they edit. | **Yes: pick 2.** |
| **Menus and popups** | One solid floating surface: white / **#1C1C1C**, a 1-point edge, 12 corners, one soft shadow (`0 12 32` at 14% / 50% with a half-point contact line), 6 inside, rows 24, an 8% tint. | Frosted "regular" glass with its fill at 88% (menus, popovers, tooltips) and 90% (dialogs); corners 12 (16 dialogs); shadow a half-point edge and `0 8 24` at 14% / 38%; **dark popover #2C2C2E**. | **Dark colour yes: pick 1.** The rest **no**: the shadow is the same idea; at 88% fill only an eighth of what is behind shows, so it reads as solid anyway, and frosting Sandhill's menus would need a blur inside the window that its menus don't have today. Juanjose chose one solid floating surface (look refresh, question 8). |
| **Switches** | Kit's small switch, 28 × 16, a 12-point knob, the accent when on; the knob white in Light and **navy in Dark** (on the light blue accent); **no shadow**; off track #E5E5E5 / #262626 at 80% (#242424 on the dark page: the track all but vanishes). | 54 × 24 (small 40 × 18) with a capsule knob, Liquid Glass's shape; the knob white in both, with a small shadow; off track light grey. Apple's own knobs are white with a shadow. | **The off track and the knob's shadow yes: pick 6.** The white knob in Dark **no**: Sandhill's dark accent is light blue (#8DACD5), and white on it is 2.3:1 where the navy knob is 6.4:1. The size **no**. |
| **Sliders** | General's See-through: a 4-point rail, the accent from its start, a 16-point round knob with the raised shadow. | A 4-point rail; a 20 × 16 capsule knob, white with an edge. | **No.** Only the knob's shape differs. |
| **Progress bars and spinner** | A 4-point bar, the accent on the text at 12%; the spinner a ring with its track at 25% (Juanjose, 2026-12-07, Q925–Q927). | An 8-point bar; a spinner without a track. | **No.** Settled yesterday. |
| **Motion** | About 0.2 s on one spring that doesn't bounce (`Spring::new(140.0)`: a 140 ms response); menus fade in over 0.16 s and grow from 96%; cards rise 4 points, notices 8; menus don't fade when they close yet. | 120 / 150 / 250 / 350 ms; springs 360/30, snappy 520/34, smooth 340/34, bouncy 380/26 (responses 0.27 to 0.34 s; three of the four overshoot a little); popovers from 94% and 4 points toward what opened them; dialogs from 94% and 8 points below, on the bouncy spring. | **No.** Juanjose chose small, quick and no bounce (look refresh, question 5); the theme's springs are slower and some bounce. A 0.12 s fade when a menu closes and the grow "from what opened them" are already in the look refresh's shared rules, approved and not built yet: they need no new decision. |
| **Density** | Rows 27, dense rows 21, menu rows 24, strips 28. | Controls 24 / 28 / 32, rows about 28. | **No.** |
| **Pointer** | The pointing hand over buttons, tabs, menu rows, list rows, checkboxes and switches: `cursor_pointer()` in 144 places in 67 files. | The design guide: the arrow over controls, the hand only over links. Apple's own: the pointing hand means a link; Mac apps keep the arrow over their controls. | **Yes: pick 3.** |
| **Colours** | The crane's navy accent; neutral greys; red buttons #DC2626 (white on it 4.8:1). | systemBlue; greys with a faint blue; red #FF3B30 (white on it about 3.5:1). | **No.** The accent is the crane's (settled); Sandhill's red reads better. |
| **Text** | 14 body, 13 labels, 12 small (settled, the Text design). | 13 body, 14 labels, 12 detail. | **No.** Settled. |
| **Dim behind a card** | Black at 16% (Light) and 45% (Dark): "a little". | 40%. | **No.** Settled. |
| **Tooltips** | The floating surface with 6-point corners. | 12-point corners. | **No.** The design guide itself warns that a tooltip mustn't become a capsule. |
| **Where the values live** | `look.rs`: the palette, the size functions, one floating surface, `menu`, `icon_button`, `Off`, `focus_ring`, `motion`. | One theme spec: palette, metrics, surfaces by role, hover / press / focus / disabled, motion, controls. | **Nothing to take.** Sandhill already keeps its values in one place; picks 2 and 4 add the pressed look and the focus ring there. |

## The picks, best first

### 1. Popups in Dark lighter than what they float over (Q960)

**Today.** Every menu, popup, card, notice and tooltip in Dark is
#1C1C1C (`look::Palette::float`). Since the columns took Finder's
colours (2026-11-29) the editor and the Console are #1E1E1E and the side
columns, with Glass off, #383838 (measured in the screenshot of
2026-12-07), so a popup is a shade darker than the editor and clearly
darker than the side columns. It reads as a hole, the problem the look
refresh fixed on 2026-11-26 (question 8: "one shared surface, lighter
than the panes in dark") and which came back when the panes changed.

**Change.** The floating surface in Dark becomes **#2C2C2C**: the Apple
theme's popover (#2C2C2E) without its faint blue. Light stays white. The
edge, corners and shadow stay.

| On #2C2C2C | Today (#1C1C1C) | Then |
| --- | --- | --- |
| Text | 16.3:1 | 13.4:1 |
| Muted text | 6.8:1 | 5.5:1 (at least 4.5 needed) |
| Shortcut keys (faint) | 2.0:1 | 1.7:1 |
| The 8% pointed-at tint | #2E2E2E | #3C3C3C |
| Against the editor (#1E1E1E) | 1.02:1, a shade darker | 1.19:1, a step lighter |
| Against the side columns, Glass off (#383838) | 1.45:1 darker | 1.19:1 darker |

Over the side columns with Glass off it stays a little darker; its light
edge and shadow set it apart there, as the Mac's own menus are. With
Glass on (the default), the side columns are Finder's sidebar, whose
colour follows what is behind the window.
Shortcut keys get a little fainter; if they read too weak, they can take
the muted colour.

**Goes against.** `look.md`, Popups and dropdowns: "one step lighter than
the panes in dark (`#1C1C1C`)": the number changes, the rule it states
is kept, and restored. The look refresh foresaw this in its shared rules
("A limit": the floating colour "can be worked out from the pane surface
instead").

**Work.** One value in `look.rs`, and a check that Dark's floating colour
stays lighter than the middle column's.

### 2. Show where the keyboard is (Q961)

**Today.** A one-line field (Welcome's dialogs and settings, the side
panes' filters, the Guide's forms) shows nothing while you type in it but
the text cursor: nsh turns off the Mac's own focus ring and Sandhill
draws none. Labelled buttons show nothing when Tab reaches them. Only
icon buttons, chevrons and close buttons show a ring (2 points, the
accent, solid).

**Change.** One ring for everything the keyboard is in, drawn the Mac's
way: **3 points, just outside the edge, following its corners, in the
accent at 50% in Light and 70% in Dark** (at least 3:1 against every
surface: 3.1:1 on white; 4.2:1 on the editor and 3.3:1 on the side
columns in Dark). A field shows it while it edits; a button, a tab and an
icon button when Tab brings the keyboard there, not after a click. The
message box, the Console's prompt and the editor don't take it: they are
where one types all the time.

**Goes against.** Nothing settled: `look.md` says a button the keyboard
reaches "shows an accent ring", and fields are new. The ring on icon
buttons changes from 2 points solid to this one.

**Work.** Style only: nsh 0.8.1's `focus_visible` covers "an input that
edits", and `focus_within` rings a field's frame. `look::focus_ring`
changes; fields and the two labelled buttons take it.

### 3. The arrow over controls, the hand only on links (Q962)

**Today.** The pointing hand shows over every button, tab, menu row, list
row, checkbox and switch (`cursor_pointer()`, 144 places in 67 files).
On a Mac that is a web page's habit: Finder, Mail, Xcode and System
Settings keep the arrow over their controls, and the hand means "this is
a link".

**Change.** The arrow over controls; the hand stays on links (in rendered
Markdown, Help, the agents' replies, and the few places that open a web
page). Buttons still answer the pointer with their hover wash.

**Goes against.** Nothing settled (no decision names the pointer, except
the plot window's arrow, which this follows).

**Work.** Mechanical: the hand comes off each control; links keep it.

### 4. One labelled button that answers a press (Q963)

**Today.** Two labelled buttons look different: the main window's plain
button (cards, notices, questions in a row) is outlined with no fill;
Welcome's and the Guide's is filled with an edge. Pressing the main
window's buttons, or a red one, changes nothing; Welcome's fade to 80%.

**Change.** Welcome's filled plain look everywhere (#F5F5F5 / #262626
with its edge). Pointed at: the text colour at 8% over the fill.
**Pressed: plain ones the text at 14% (the icon buttons' pressed wash);
the main button 80%, after 90% pointed at, as Welcome's are now (its
label keeps 7.8:1 in Light and 4.6:1 in Dark); red ones darken, black at
8% pointed at and 16% pressed, so their white label keeps 5.6:1 and
6.4:1.** Today a red button fades to 90% under the pointer, and its
label drops to 4.3:1 on a white card, under the 4.5:1 `look.md` asks
for (2026-12-05); fading to 80% would make it 3.8:1. Nothing shrinks:
the Apple theme's 97% comes from its base theme and its iPhone side; the
Mac's own buttons darken and keep their size.

**Goes against.** `docs/design/ui/consistency.html`: "plain for an
outlined action". CLAUDE.md's UI rule (Sandhill's Button,
`window::button` and `welcome::widgets::button`) stays as it is: the two
keep their names and take one look.

**Work.** `window::button`, `danger_button` and Welcome's `button` share
one look and one pressed state in `look.rs`.

### 5. Half-point lines that show on every surface (Q964)

**Today.** Lines are opaque and 1 point: #E5E5E5 (Light) is 1.26:1 on
white and 1.17:1 on the side columns; #262626 (Dark) is 1.10:1 on the
editor, where it nearly vanishes, and darker than the side columns
(#383838), where it is a groove.

**Change.** Lines become **half a point** (one screen pixel on a Retina
screen, one pixel on others) and **see-through**: neutral grey at 29% in
Light (rgb 60, 60, 60) and at 60% in Dark (rgb 84, 84, 84), the Apple
theme's separator without its faint blue. They come out #C6C6C6 on white
(1.7:1), #3E3E3E on the editor (1.6:1) and #494949 on the side columns
(1.3:1), always lighter than the surface in Dark. Groups' edges, menu
separators, field and plain-button edges and the floating edge take
them.

**Goes against.** `look.md`, Popups and dropdowns: "a 1-point line
between groups" becomes half a point; `look.md`, Glass, colours and tabs:
"Sandhill's theme supplies neutral surfaces ... (the values of Kit's
Default Light/Dark)": the line is no longer Kit's colour.

**Work.** A half-point width in `look.rs` and a new `line`; the places
that draw the line colour (about 110) take them. nsh's Mac drawing takes
any border width (Core Animation borders, `decor.rs`); the half point
would be rounded to one screen pixel.

### 6. An off switch shows its shape (Q965)

**Today.** In Dark the off track (#262626 at 80%) comes out #242424 on
the page, 1.07:1: an off switch is a lone white dot. In Light the knob is
flat, and a white knob on the off track (#E5E5E5) is 1.26:1: off, it
nearly disappears. And there are two switches: Kit's small switch
(`welcome::widgets::switch`, used by Welcome and the reads and
single-cell Guides) and the immunofluorescence Guide's own `toggle`
(26 × 15, an 11-point knob that stays white on the dark accent).

**Change.** The off track becomes the text at 12%, the thin bars' track
(#383838 on the dark page, 1.4:1; #E2E2E2 in Light), and the knob takes
the raised shadow the picked tab and the See-through knob already have
(`look::raise`). Size and colours stay, the navy knob in Dark included.
The immunofluorescence Guide's toggle becomes the same switch.

**Goes against.** Nothing settled (the switch is Kit's small switch,
carried over).

**Work.** Two lines in `welcome::widgets::switch`, and the images Guide's
`toggle` (seven places) calls it instead of drawing its own.

## What goes against settled decisions

- **Pick 1**: the number in `look.md` (#1C1C1C), not its rule.
- **Pick 4**: `consistency.html`'s "plain for an outlined action". Its red
  buttons darken rather than fade, which keeps `look.md`'s red-button
  rule (at least 4.5:1) where today's 90% under the pointer breaks it.
- **Pick 5**: `look.md`'s "a 1-point line between groups" and the line
  being Kit's colour.
- **Picks 2, 3 and 6**: nothing.
- **The look refresh** (`docs/design/look-refresh-plan.md`): nothing it
  decided is undone. Pick 1 restores its question 8 answer. Its
  approved, unbuilt motion (menus fading out in 0.12 s, growing from what
  opened them) is left to its own plan.

## Building it (after approval)

Each pick is its own step and commit, checked in Light and Dark with the
check aid's `shot-views`, and its `look.md` lines rewritten as it is built:

1. Pick 1: `float` in `look.rs`; a test that Dark's floating colour is
   lighter than the middle column's (as `red_button_tests` checks its
   contrast).
2. Pick 2: `look::focus_ring` (3 points, 50% / 70%), `focus_visible` on
   the fields and the labelled buttons; a headless test that an editing
   field shows its ring.
3. Pick 3: the hand off the controls, kept on links.
4. Pick 4: one button look and pressed state in `look.rs`; the red
   buttons' darker states join `red_button_tests`.
5. Pick 5: `look::HAIRLINE` and the new `line`; every edge drawn in the
   line colour.
6. Pick 6: the switch's off track and knob; the images Guide's toggle
   uses it.

## Questions for Juanjose

On the page, tagged Q960 to Q966, each under its drawings.

- **Q960** Pick 1, popups in Dark lighter than what they float over:
  adopt (recommended) or not.
- **Q961** Pick 2, the ring that shows where the keyboard is: adopt
  (recommended) or not.
- **Q962** Pick 3, the arrow over controls: adopt (recommended) or not.
- **Q963** Pick 4, one labelled button that answers a press: adopt
  (recommended) or not.
- **Q964** Pick 5, half-point lines: adopt (recommended) or not.
- **Q965** Pick 6, an off switch that shows its shape: adopt (recommended) or not.
- **Q966** The set: approve what was adopted above to be built in that
  order (recommended), or wait.

## Drawings

In `docs/design/ui/look-shadcn-compare/`, each before and after, Light
and Dark, at Interface size 14 with Glass off:

- `drawings.html`: the mockups, drawn from `look.rs`'s values (dark by
  default; open with `#<id>-light` or `#<id>-dark` to see one alone, as
  the PNGs were made).
- `<id>-before-light.png`, `-before-dark.png`, `-after-light.png` and
  `-after-dark.png` for each pick: `float` (pick 1), `focus` (2),
  `cursor` (3), `buttons` (4), `lines` (5) and `switch` (6). In Light,
  pick 1's two pictures are the same: Light doesn't change.
- `look-shadcn-compare-page.html`: the Live page in Chinese, with the
  same mockups and the questions.
- `build.py`: writes the three from one set of mockups
  (`/usr/bin/python3 -I build.py`; `--png` with a headless Chromium named
  in `CHROME` makes the pictures).

Every "before" is a drawing, not a screenshot: no test copy of Sandhill
was built for this (design only), and the Mac's screen was locked. The
dark colours they use were measured in the real screenshot of
2026-12-07 (`docs/design/ui/guide-side-columns/today-dark.png`): the
editor #1E1E1E, the side column #383838, Welcome's plain button #262626
and the accent #8DACD5; in its Light twin: white, #F6F6F6, #F5F5F5 and
#142844.
