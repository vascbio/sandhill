# Switch checklist: look.md

Every look named in `docs/decisions/look.md`, ticked in Sandhill Next
(`app-next/`) before the switch. Checked on 2026-11-25 by Agent K1 against
`main` with nsh 0.7.0, the second round of fixes on nsh 0.7.1. Marks and the ways of checking (live, code, test)
are as in [window.md](window.md).

**Count** (after the third round of fixes, 2026-11-25): 26 ✅, 5 ⚠️, 0 ❌, 1 ⏸ (and 3 more ⏸ checks at the end). For Juanjose's hand checks: `app/target/release/Sandhill Next.app`, built from `1318d3d`.

The Mac's screen was locked for most of the run: pictures were drawn by the
views themselves, without the desktop's blur behind them, so the glass
itself was checked in code and by the window's views (`views`), not by eye.

## The Mac app

- ✅ **Today's sizes, every font 2px larger than the Tauri app's.** code: the
  named sizes in `app-next/src/look.rs:18-58` match `app/src/look.rs:53-180`
  at the default sizes (chrome 15, small 13, tab text 14, tab 20, track 24,
  control card 26, row 28, title bar 31…). They don't follow the interface
  size yet: see Fonts.
- ⚠️ **Sandhill Next shares the old app's settings and warns when the other
  is open** (2026-11-24). code: it reads and writes `~/.sandhill/app/gpui.json`
  and `servers.json` with today's keys, keeping keys it doesn't know
  (`settings.rs:1-99`), test (`welcome.rs`); it checks every 3 seconds for
  Sandhill.app and shows "Sandhill is open too…" (`other_app.rs`). Today's
  app doesn't warn when Sandhill Next is open (the old app gets bug fixes
  only, so left as is). The window list isn't shared (see `window.md`).
  ⏸ Juanjose: with Sandhill.app open, start Sandhill Next.app: the card should
  show in Welcome and in the project window.

## Glass, colours and tabs

- ✅ **Frosted glass window, panes floating on it** (2026-11-05). code
  (`glass.rs`, a port of the blur view), live (`views`: a `SandhillGlass`
  with a blur layer under each window).
- ✅ **The editor solid; side panels and Console, Terminal, Jobs see-through.**
  code (`look.rs:213-236`; `pane()` for the editor, `side_pane()` for the
  rest).
- ✅ **Tab bars and tool rows float over their content at 82% opacity**
  (2026-11-11). code (`BAR_ALPHA` 0.82, the same strips float as today's).
- ✅ **Terminals, Plots, Viewer and code editors keep stacked headers**
  (2026-11-13). code, live (picture `light`).
- ⚠️ **Notebook cells hide line numbers; scripts and Quarto Source view keep
  them.** code and live: cells hide them, scripts show them ✅. Markdown and
  plain text also show them in Sandhill Next (today's shows them only for
  files with a language, `app/src/workbench/tabs.rs:484`), and the Quarto
  Source/Cells switch isn't in Sandhill Next yet (K2's list).
- ⚠️ **Kit's Default Light/Dark supply surfaces, status, chart and terminal
  ANSI colours.** code: the surface and status colours are written out in
  `look.rs:164-186` (not compared value by value with Kit's); the terminal
  uses Ghostty's own palette rather than Kit's ANSI colours
  (`terminal/src/native.rs:458-485`). At the switch this line changes anyway
  (plan, "Must change at the switch").
- ✅ **Accents in the crane's navy `#142844`, a lighter blue in dark**
  (2026-11-08). code (`look.rs:171`), live (pictures `light`, `main3`).
- ✅ **Glass off on Welcome → General: the window solid, the panes opaque**
  (2026-11-16). It took effect only at the next start; since `6b544a2` at
  once in every window (`glass.rs` apply: the blur hidden, the window
  opaque; `look::wall`/`glass_surface` solid). live: off hid the blur in
  both windows and made the wall solid, on brought both back.
- ✅ **Sandhill Next's glass stays as it is** (2026-11-24). code: unchanged.
- ✅ **File and folder icons in Sandhill's palette, others in their own.**
  code (`icons.rs`, the same generated icons), live (pictures: `qc` with its
  own icon, `data`, R, Quarto, Markdown).
- ✅ **Code in Xcode's Default colours and italics.** code
  (`editor/colour.rs:52-67`, the same values), live (picture `light`).
- ✅ **Surfaces not tinted blue or cream.** live.
- ✅ **Tabs and capsules fully round; 20px tabs in a 24px track; 26px
  title-bar capsules; a faint wash with no edge; only the picked tab raised**
  (2026-11-14). code (`look.rs:286-320`, `shell.rs:460,673`), live.
- ⚠️ **The active project's capsule isn't raised; its name in the text
  colour, others muted, semibold.** code, live ✅; other projects' capsules
  have no waiting dot, and no right-click to close (today's has both).
- ✅ **Close buttons: a 16px circle with a muted cross; on the picked tab
  after its label, on others in the icon's place under the pointer; unsaved
  tabs keep their dot.** code: ✅ in shape and place. Under the pointer the
  cross stayed muted; it now turns to the text colour, as today's (fixed in
  `370fda1` and `e1d7c92`; not seen with a real pointer, ⏸ below). On the
  picked tab the unsaved dot sits in the close circle, after the label.
- ✅ **Consistency: one bar backdrop, `TAB_PAD`, bar icons edge to edge,
  round kernel pickers, 13px labels, row questions in the row** (2026-11-15).
  code, live.

## Popups and dropdowns

- ✅ **Popups and dropdowns at 13px; the same trigger closes them; outside
  clicks and Escape dismiss them.** code (`window.rs:380-470`,
  `general.rs:417-437`: `small()` text, toggling triggers, press outside and
  Escape). The keys and clicks themselves: ⏸ below.

## Icons, crane and fonts

- ✅ **Gruvbox Material for files and folders, Lucide for controls,
  Developer Icons for logos, no Atom Material** (2026-11-06). code
  (`icons.rs:16-21`, the same `docs/design/ui/icons`).
- ✅ **Gruvbox repainted in Xcode's palette; lighter-theme versions**
  (2026-11-14). code (`*.light.svg`, `icons.rs:61`), live (picture `light`).
- ✅ **Each folder its own colour; dark: colour with white emblem; light:
  dark tint with the emblem in its colour** (2026-11-16). code, live.
- ✅ **QC, FASTQ, BAM and 10x folders have their own icons.** live (`qc`),
  code.
- ✅ **Jupyter, Quarto and R in two colours; R Markdown its own.** code, live.
- ✅ **Sandhill-drawn formats, one icon per family, `.zarr` as its format,
  PLINK `.bed` told apart.** code (`tree.rs:655`).
- ✅ **A project's default icon is the project folder's.** code, live.
- ✅ **Device logos: Tux for Linux, a drawn Mac for macOS, never Apple's**
  (2026-11-23). code: Apple's logo is never used. The title bar's capsule
  showed a server for every other device; it now shows Tux or a drawn Mac
  from the system the daemon reports (fixed in `68c7939`). Welcome's
  laptop and server icons are as today's Welcome.
- ✅ **The crane: navy, teal feather, red crown on `#F5F5F7`** (2026-11-14).
  code (the same `app/assets/brand/icon.png`), live.
- ⏸ **The Dock icon follows the theme on macOS 26 and later** (2026-11-14).
  Both bundles use Xcode's icon name for the catalog and fallback.
  The catalog contains distinct light, dark and mono entries. On macOS
  27.2.1, Icon Services rendered both light and dark when asked explicitly,
  in the previous bundles and in a test bundle with the rebuilt catalog.
  The Dock's automatic choice still needs a live check.
  Juanjose: quit the old build and open the rebuilt Sandhill Next.app.
  In System Settings → Appearance, with Icon & widget style set to
  Dark → Auto, switch Appearance from Light to Dark and back. The Dock
  tile should change between white with a navy crane and navy with a
  white crane.
- ⚠️ **Fonts: the system font for the interface; SF Mono by default; General
  picks any monospaced font, the code size (10 to 24) and the interface
  size (12 to 18), both 15; sizes and row heights move together**
  (2026-11-18). None of these took effect; since `6b544a2` they do, at once
  in every window: the size functions and the code font read the live
  setting, and the 350+ sizes given straight to a view follow it. live:
  interface 18 and code 20, then back to 15, changed the open project's
  text and editor at once (picture `k1-size18`). Differs: sizes worked out
  in code elsewhere (some row heights inside lists and helpers) follow only
  when their view is next made. The range is 12 to 18 (`b5e5155`).
- ✅ **Maple Mono NF isn't bundled.** code.
- ✅ **Agent marks without a background** (2026-11-12). code
  (`icons.rs:47-57`), live (Codex's mark in the AI pane).

## For Juanjose to check

- ⏸ **Close buttons under the pointer**: with two projects open, move the
  pointer over the other project's capsule: its icon turns into a round ×;
  over the × itself the cross darkens (light) or brightens (dark). The same
  over the open file's tab ×.

- ⏸ **Glass over a real desktop**: open Sandhill Next.app over a light and a
  dark wallpaper; the side panes should look as today's app (and about 10%
  lighter over dark ones, as recorded on 2026-11-24).
- ⏸ **Dropdowns**: click the Console's kernel picker, click it again (it
  closes), open it and press Escape (it closes), open it and click outside
  (it closes).
