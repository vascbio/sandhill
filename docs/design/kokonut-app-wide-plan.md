# Controls and motion after KokonutUI, across the app

2026-12-18 · Answered by Juanjose the same day: A to every question
(Q1490–Q1509) except Q1496 (B, the dark pill on every tab strip), Q1498
(B, KokonutUI's text fields) and Q1508 (B, the shimmer while an agent
works). Built in phases on the same day (section 13). Drawn against
`main` at `20373f12`. On 2026-12-19, after trying it, Juanjose put
Q1496 back to A, the white plate (section 13, item 3); the same day the
tabs were checked against the app before this work and the model popup's
plate taken out again.

Juanjose asked, the same day the AI pane took KokonutUI's look:
"能否增加动态效果。另外，其它地方的按钮开关等都用KodonutUI风格，不需要用天蓝或者海军蓝颜色"
(can we add motion; and elsewhere the buttons, switches and other
controls should take KokonutUI's style, without sky blue or navy blue).

This plan answers both. "Elsewhere" means every part of Sandhill outside
the AI pane, which already took KokonutUI's look (Q1466–Q1479,
`docs/design/ai-pane-kokonut-plan.md`). The questions are Q1490–Q1509.
Pictures, videos, the questions page and KokonutUI's own pictures are in
`docs/design/ui/kokonut-app-wide/`. KokonutUI is MIT (its licence is in
`notices/kokonutui-MIT.txt`); as with the AI pane, its looks and values
are redrawn in Sandhill's own code, and none of its code is used.

## 0. In short

- **The blue goes.** Today one colour, the crane's navy `#142844` with a
  lighter blue `#8DACD5` in Dark, marks what is on, picked or main
  (look.md, 2026-11-08). It shows in 145 places in 50 files (section 3).
  **Recommended (Q1490 A): ink**, black in Light and white in Dark, the
  same ink as the AI pane's main button, for the main button and
  everything on or picked; the green Sandhill already uses for work stays
  the colour of work, and now also fills the thin bars of counted work.
  Two other palettes were drawn (ink and green; ink and violet) with
  today's navy beside them.
- **The controls take KokonutUI's shapes.** Buttons become pills (an ink
  main button, a white outline button, a red one); switches, checkboxes,
  radio buttons, option cards, popups and the focus ring take KokonutUI's
  looks and values, at the sizes General sets today. Where KokonutUI's light greys make a control hard to
  see (an empty box's edge at 1.5:1, a button's edge at 1.3:1, its focus
  ring at 2.6:1), the recommended answer keeps KokonutUI's shape with
  today's stronger edge, and each question gives the numbers.
- **Motion: one-shot only.** Switches slide, ticks are uncovered,
  tabs slide, menus open and now also close with a short fade, sections
  unfold, a to-do ticks off with KokonutUI's small ring burst. Each lasts
  0.1 to 0.55 s and stops; with the Mac's Reduce Motion each lands at
  once. Recommended timing (Q1505 A) is KokonutUI's own: its strong
  ease-out curve and its springs, which settle without bounce.
- **Nothing loops.** A shimmer on "Working for 12s" was built in the test
  app and measured: the app went from 2.3% to 6% of one core and the
  window from drawing only when its clock ticks to 60 frames a second, for
  as long as the agent works. Recommended (Q1508 A): no loop, as settled
  (Q1292–Q1295).
- **What stays blue, and why.** Blue that is content, not a control,
  stays (Q1503 A): the AI pane's web mark (Juanjose's Q1478, inside the AI
  pane, not "elsewhere"), the Git graph's lanes, PubOmixR's
  down-regulated blue, the editor's blue syntax colours, the metro map's
  second line, the file icons' family colours. The crane icon stays
  navy: it is the brand's art, not a control. Menus that macOS draws keep
  the Mac's own colours.

## 1. What was looked at

- **KokonutUI's source** at `0a991d4` (kokonut-labs/kokonutui, MIT),
  read only: `components/ui/button.tsx`, `app/globals.css` and about 30
  of its controls (the switches inside `stack-panel` and `ai-memory`,
  `smooth-tab`, `toolbar`, `tip-selector`, `profile-dropdown`,
  `action-search-bar`, `hold-button`, `save-button`, `inline-alert`,
  `empty-state`, `promise-toast` and the rest). Its pins: Motion 15.0.1,
  Tailwind 4.3.5. The values below come from these files; where a value
  was converted (a Motion spring given by its duration into stiffness and
  damping) the plan says so.
- **KokonutUI's site**: the previews of those controls, pictured in a
  headless browser (with a throwaway profile and the mock keychain), in
  Light and Dark, under `docs/design/ui/kokonut-app-wide/kk-*.jpg`.
- **nsh 0.10.0's sources**: what it can animate on the Mac, and how
  (section 6).
- **Sandhill** at `20373f12`: every use of the accent, by kind
  (section 3), and the settled decisions that name it.
- **A test app**: the check aid's own home and daemon, the Codex
  stand-in (no real agent), GEO's GSE52778 airway samples, Glass off,
  Light and Dark. The controls were drawn in each palette in a gallery
  window, and real screens in today's look and in each palette
  (section 9). The trial code was not committed.

## 2. KokonutUI's controls in a few lines

KokonutUI sets no theme of its own: every control is written in
Tailwind's grey scale "zinc", with emerald for success, red for danger and
orange for warnings. What the controls share:

- **Main button**: zinc-900 `#18181B` with white words; pointed at
  zinc-800, pressed zinc-700, the colour changing in 150 ms. In Dark it is
  white with zinc-900 words. Pills 32 or 36 points high, or a 44-point
  bar with 12-point corners across a card. (The AI pane's ink is
  `#171717`, the same to the eye.)
- **Plain button**: white with a zinc-200 edge and a hair of shadow;
  pointed at zinc-50 with a zinc-300 edge; pressed zinc-100. Pills or
  8-point corners.
- **Red button**: shadcn's solid red; KokonutUI's hold-to-confirm button is
  pale red at rest and solid red once done.
- **Pressing** darkens one step. Only 5 of its controls also shrink to
  97%; "never a scale" says one file's comment.
- **Switch**: two sizes. The small one is 28 × 16 with a 12-point knob,
  emerald when on, zinc-300 off; the larger is 36 × 22, zinc-900 when
  on. The knob slides in 200 ms.
- **Checkbox**: 16 points, 5-point corners, a zinc-300 edge, zinc-900
  when ticked; the tick draws itself in 200 ms.
- **Focus ring**: 2 points of zinc-400, 2 points outside the control with
  the page's colour in the gap.
- **Tabs**: two kinds. A segmented control slides a white plate in a
  zinc-100 track; the "smooth tab" slides a dark pill with white words.
- **Menus and popups**: white, 12- or 16-point corners, a faint edge, a
  soft wide shadow; rows with 8-point corners, the picked row zinc-100.
- **Fields**: 12-point corners, a zinc-200 edge; focused, a zinc-400 edge
  and a faint 4-point halo; its search field shows no ring at all.
- **Progress**: a zinc-900 bar (white in Dark) that turns emerald when
  done.
- **Motion**: almost every timed motion uses one curve,
  cubic-bezier(0.23, 1, 0.32, 1), a strong ease-out ("the house curve"
  below), for 150 to 300 ms; things that slide use springs that settle
  with no visible bounce (tabs: stiffness 420, damping 38).
- **Blue it uses, which Sandhill won't take**: a blue main button in two
  controls, a sky-blue water slider, sky blue for "saving" and "retrying",
  a blue "Mail" tile, a blue hold button, a sky rating pill.

## 3. Where the blue is today, and what takes its place

The accent is `look::ACCENT`: 145 uses in 50 files. By kind, with what
replaces it under the recommended answers:

| Kind | Where | Today | Recommended |
|---|---|---|---|
| Main button | every main action outside the AI pane, the Guide's Run card | navy, white words | ink pill (Q1490, Q1491) |
| Focus ring | about 40 places: buttons, switches, boxes, fields, tabs, capsules, icon buttons | navy at 50% / 70%, 3 points | KokonutUI's 2-point ring with a 2-point gap, grey (Q1495) |
| Checkbox ticked | Welcome's rows, image tick boxes, Your samples, Your reads, GEO's list | navy box | ink box (Q1494) |
| Radio | Your samples, measure layouts, the design rows, images, import, the plot window's widths | hand-drawn in 5 files, navy | one radio, ink (Q1494) |
| The plot window | its Save button, its width radios, its ticks (the characters ☑ and ☐ in the accent), its focus ring | navy | Q1491, Q1494, Q1495 |
| Switch on | the one switch in Settings and the Guides | navy track | ink track (Q1493) |
| Slider fill | See-through, the image z-section | navy | ink, knob with an ink edge (Q1493) |
| Thin bars of counted work | the counting pages (Q927), compressing | navy | the work green (Q1499) |
| Amount meters | Storage, device usage, GEO download | navy (red when high) | ink (red when high stays) |
| Picked option cards | import's options, measure layouts, New Table's layouts, two-way layouts, the project icon picker, Git's rewrite fold | navy edge 2 points (the icon picker also a 12% tint) | KokonutUI's card: ink edge 1 point, faint tint (drawn under Q1490; no settled decision names it) |
| Selection tints | the Files tree, the data grids (2026-11-14 tint and block outline), Your samples rows, History's versions, Git diff picks and the commit box, drop areas, import's question | navy at 8–28% | ink at today's strengths (Q1500) |
| Frames | a notebook or Quarto cell picked, the measure grid's cell being edited (2 points), picked image thumbnails (2 points), the Guide step list's not-run ring and dot when shown | navy | ink (Q1501) |
| Lines | the column edge under the pointer and while dragged, the Signal list's edge while dragged, the samples table's drop bars as a column moves, a notebook cell's opening bar | navy | ink (Q1501) |
| Words in the accent | the quit card's Show details, import's link, the packages row, Git's log, commit details and head, Experiment design's source links and "Sandhill now suggests" | navy | the text colour, underlined (Q1509) |
| Dots | the device menu's attention dot and its rows' dot | navy | ink (Q1501) |
| Marks and charts | the AI context ring and its shares, the AI to-do ring, the Signal list's band, a blot's profile line, the qPCR grid's rows, the images report's choice, Experiment design's "work it out", Git's renamed and head marks | navy | ink (Q1501) |

Other blues that are not the accent:

| Blue | Where | Recommended |
|---|---|---|
| iOS blue `#007AFF` at 30% | text selected in replies, rendered documents, Help (nsh's default) | the Mac's own highlight colour, as fields and the editor already use (Q1502) |
| The Mac's highlight colour | fields and the editor | stays (Q1502) |
| Chart blues | Git's commit graph lanes and avatars | stay, content (Q1503) |
| Sky `#0284C7` / `#7DD3FC` | the AI pane's web mark (Q1478) | stays, content and inside the AI pane (Q1503) |
| Content blues | PubOmixR's down-regulated genes, the editor's blue syntax and terminal colours, the metro map's second line, R and Python file icons | stay (Q1503) |
| Navy | the crane icon, the app icon | stay, the brand's art |

## 4. The palettes (Q1490)

Every palette keeps KokonutUI's ink main button and the work green; they
differ in the colour of what is on or picked.

- **A. Ink, green for work** (recommended). On and picked are ink, like
  the main button; the green means work only (running, done, the thin
  bars). The calmest, and the closest to KokonutUI, whose controls are
  all ink and grey. The Guide's Run card then matches the AI pane's.
- **B. Ink and green**. On and picked are green (`#16A34A`, `#22C55E` in
  Dark; today's `#22C55E` is too pale on white, 2.3:1). Like KokonutUI's
  small switch. The cost: a green tick beside a green done mark reads as
  "done", and a green switch as "running".
- **C. Ink and violet**. On and picked are violet (`#7C3AED`, `#A78BFA`
  in Dark). Clear, but violet is the AI pane's "read" mark and close to
  the blue he asked to remove.
- **D. Today's navy**, for comparison.

Q1490 changes look.md's accent (2026-11-08) and Q1469's "the same card in
the Guide keeps the accent, and so do focus, links and the rest of
Sandhill". The gallery pictures for the palettes use KokonutUI's light
edges; the edges are asked in Q1491 and Q1494.

Contrast of the "on" fill against the page (white; Dark `#1E1E1E`), and
of the words on it:

| Palette | Light fill | Light words | Dark fill | Dark words |
|---|---|---|---|---|
| A ink `#171717` / `#FFFFFF` | 19.8:1 | 19.8:1 | 16.0:1 | 19.0:1 |
| B green `#16A34A` / `#22C55E` | 3.3:1 | 3.3:1 | 7.3:1 | 8.7:1 |
| C violet `#7C3AED` / `#A78BFA` | 5.7:1 | 5.7:1 | 6.1:1 | 7.3:1 |
| D navy `#142844` / `#8DACD5` | 14.8:1 | 14.8:1 | 7.1:1 | 6.4:1 |

B's white words on green are 3.3:1, enough for a mark but under 4.5:1
for words; its main button is ink in every palette, so no words sit on
green buttons.

## 5. The controls, one question each

Each question changes a settled decision unless it says otherwise; its
recommended answer is first.

**Q1491, buttons** (look.md, Q963 and Q999: one labelled button, plain
`#F5F5F5` / `#3A3A3A` with its edge, the main button navy at 90% and 80%
when pointed at and pressed).
- A: KokonutUI's pills with today's edge strength. The main button ink
  (pointed at `#262626`, pressed `#404040`; in Dark white, `#E5E5E5`,
  `#D4D4D4`), with the AI pane's highlight and contact shadow; the plain
  button white with today's control edge (1.7:1 against white) and a hair
  of shadow; the red button a red pill (`#DC2626`, white words 4.8:1).
  Colours change in 150 ms.
- B: the same with KokonutUI's lighter edge (zinc-200, 1.3:1).
- C: today's shapes, only the main button's colour changing.
Heights stay General's sizes; KokonutUI's 44-point bars are not taken.

**Q1492, pressing** (look.md, Q963: "Nothing shrinks when pressed"; A
changes nothing).
- A: a shade darker, as today and as KokonutUI's buttons almost always.
- B: also a little smaller, 97%, in 150 ms on the house curve (KokonutUI's
  few such buttons; the video's trial used 120 ms).

**Q1493, the switch** (look.md, Q965: Kit's small switch, 28 × 16 with a
12-point knob, navy when on, the knob navy on Dark's light blue, the off
track the text at 12%).
- A: the same size (KokonutUI's small switch is exactly 28 × 16), ink when
  on with a white knob (in Dark white with a near-black knob), off
  zinc-300 (`#D4D4D8`, 1.5:1; Dark zinc-600, 2.2:1; today's off track is
  1.3:1); the knob slides in 200 ms on the house curve. The See-through
  slider's rail stays the switch's off track (2026-12-16 B) and its knob
  takes an ink edge, as shadcn's slider.
- B: green when on, as KokonutUI's small switch (palette B's switch).
- C: today's.

**Q1494, checkboxes and radio buttons** (no settled decision changes:
look.md's "checkbox boxes are the text's size" and Q1001's focus ring on
the box stay).
- A: KokonutUI's box at today's size, the text's size so it still grows
  with General (KokonutUI's is 16 points, as drawn): corners about a third
  of the box, ink when ticked, its tick uncovered left to right in 200 ms
  (100 ms when unticked), with today's edge strength (ink at 40%, 2.7:1)
  so an empty box shows. One shared checkbox in place of the plot
  window's ☑ and ☐ characters. One shared radio in place of the six
  hand-drawn ones: a ring the text's size with an ink dot half as wide
  that grows in 200 ms.
- B: the same with KokonutUI's zinc-300 edge (1.5:1).
- C: today's box in the new colour.

**Q1495, the focus ring** (look.md, Q961: 3 points just outside the edge,
navy at 50% and 70%).
- A: KokonutUI's shape, 2 points with a 2-point gap, one shade darker
  than KokonutUI's grey in Light: zinc-500 `#71717B` in Light, zinc-400
  `#9F9FA9` in Dark. Against every surface it sits on: 4.4 to 4.8:1 in
  Light, 4.5 to 7.6:1 in Dark.
- B: KokonutUI's own zinc-400 in both: 2.4 to 2.6:1 in Light, under the
  3:1 a focus ring needs.
- C: today's shape, 3 points with no gap, in ink at 50% / 60%: 3.6 to
  3.7:1 in Light, 5.2 to 7.0:1 in Dark.
The ring with a gap reaches 4 points outside a control, one more than
today's; where a parent clips (a tab track, a capsule) the build checks
each of the 40 places.

**Q1496, tabs** (look.md, 2026-11-26: one raised pill behind a strip's
tabs slides to the picked tab; A changes nothing).
- A: keep it. Today's raised white plate in its grey track is already
  KokonutUI's segmented control.
- B: KokonutUI's smooth tab: the picked tab a dark pill with white words,
  in every strip (the panes, the title bar's capsules, the side columns).
  KokonutUI draws the pill as a clip over a second copy of the labels, so
  each label has the right colour all through the slide; the trial only
  changed the words' colour in 150 ms, and B would be built KokonutUI's
  way.

**Q1497, menus and popups** (look.md, Q960: one floating surface, white or
`#2C2C2C`, a hairline edge, 12-point corners, one soft shadow).
- A: the AI pane's KokonutUI popup everywhere: 16-point corners, its edge
  at 10%, KokonutUI's soft wide shadow; rows as today.
- B: keep the floating surface outside the AI pane.

**Q1498, text fields** (look.md, 2026-12-08 and 2026-12-16 A: fields'
edges grey at 29% and 60%, "so a field still reads as a place to type";
A changes nothing).
- A: keep today's field and edge (1.7:1), with Q1495's ring.
- B: KokonutUI's field: 12-point corners, a zinc-200 edge (1.3:1), focus
  shown by a darker edge and a faint halo in place of the ring.

**Q1499, thin bars** (window.md, Q927: the counting page's thin bar in the
accent).
- A: the work green, as the running mark and the metro map's done
  stations; amount meters (Storage, usage) take the ink.
- B: ink, as KokonutUI's upload bar.

**Q1500, selected rows** (editor-and-kernels.md: the data grids' 2026-11-14
tint and the block's accent outline; the Files tree, History and Git's
picks in the accent).
- A: ink tints at today's strengths (a selected row ink at 12% in Light,
  20% in Dark; a pointed-at row 6%, as today), the block outline ink.
  The selected row against the pointed-at one: 1.14:1 in Light, 1.60:1
  in Dark; against the page 1.30:1 and 1.88:1, where today's navy row is
  1.26:1 and 1.45:1.
- B: the palette's own colour at today's strengths (the same as A in
  palette A).
- C: KokonutUI's: a selected row is the same grey as a pointed-at one, so
  with the pointer on another row the selected one can't be told apart.

**Q1501, lines, frames and picked marks** (window.md: the column edge's
line while dragged, the factor drop line, Q1362; editor-and-kernels.md:
the cell map and the Signal tab "accent only for what is picked", the
Signal list's band). These rules say "the accent", so they follow Q1490;
the question matters only with palette B or C.
- A: ink, keeping green and violet for what is on or ticked.
- B: the palette's colour.

**Q1509, links** (look.md: "the accent is for the one main button, focus
and links", restated with Q1469: "so do focus, links and the rest of
Sandhill").
- A: the text colour, underlined, as rendered documents' links already
  are (nsh's theme: `#171717` / `#E5E5E5`, the line at 40%). Ink words
  without a line wouldn't read as links.
- B: the palette's colour with no line (ink in palette A).

**Q1502, selected text** (no settled decision).
- A: the Mac's own highlight colour everywhere (System Settings →
  Appearance → Highlight colour), as fields and the editor already use;
  replies, rendered documents and Help lose nsh's iOS blue. The Mac's
  default highlight is a light blue; its Graphite choice makes it grey in
  every app.
- B: a neutral ink tint in Sandhill's text views. The risk: grey selected
  text is what the Mac shows in a window that isn't in front.
- C: today's.

**Q1503, blue that is content** (Q1478: the AI pane's web mark sky blue;
A changes nothing).
- A: keep. The web mark is inside the AI pane, which he chose, and like
  the Git graph's lanes and the file icons' colours it says what a thing
  is, not that a control is on.
- B: change the web mark and the Git lanes to colours other than blue.

## 6. Motion: what nsh 0.10.0 can animate, and how

- **Style transitions**: a view's colours (background, edge, words),
  opacity, shadow, transform (move, scale, turn), clip shape and mask can
  change smoothly over a duration with an easing curve (CSS's curves, any
  cubic Bézier such as KokonutUI's house curve, or a spring). Only the
  views that animate are stepped; the rest cost nothing.
- **Motions**: a view can play keyframes on opacity, position, scale and
  turn, with delays, springs, a frame-rate cap and repeats. This is how a
  ring bursts out or a menu fades as it closes.
- **Layout**: a view can slide to where its layout moves it (the tab
  plate following the picked tab), and a list can animate its rows as
  they come and go (folds unfolding).
- **Leaving**: a view taken away can stay on screen while it fades out, so
  closing can fade.
- **What it can't do on the Mac**: blur (KokonutUI's words swap with a
  2-point blur; Sandhill's would fade and rise only), and drawing a path
  along its length (KokonutUI's ticks draw themselves; Sandhill's are
  uncovered left to right by a clip, which reads the same at this size).
- **Reduce Motion**: with the Mac's Reduce Motion on, nsh skips its style
  transitions and its motions, so everything lands at once. Sandhill's
  motion helper (`look::motion`) also skips them in the check aid's still
  mode; the build gates every new transition on that helper too, so the
  checks see them land at once. KokonutUI's own switch, tick and chevrons
  are plain CSS and ignore Reduce Motion; Sandhill's won't.

## 7. The one-shot motions (Q1504–Q1507)

Each starts on a click or a change and stops; none repeats. Videos of the
drawn ones are beside the questions page (`v-*.webm`, VP9, a few seconds,
recorded from the test app at 60 frames a second).

| Motion | KokonutUI | Sandhill today | Proposed | Video |
|---|---|---|---|---|
| Pressing a button | a shade darker, 150 ms | the shade changes at once | 150 ms | `v-press-colour`, `v-press-shrink` |
| A switch | knob slides 12 points, track colour, 200 ms | jumps | 200 ms, house curve | `v-switch` |
| A checkbox | fills in 150 ms, tick draws in 200 ms | jumps | fills 150 ms, tick uncovered 200 ms | `v-tick` |
| A radio button | (none) | jumps | dot grows 200 ms | `v-radio` |
| Tabs | plate slides on a spring (0.25 s) | plate slides on the soft spring | as today, or KokonutUI's spring (Q1505) | `v-tabs` (left today's, right KokonutUI's dark pill on 420/38) |
| A menu opens | fade, grow from 96%, 0.15 s | the same on the soft spring | unchanged | `v-menu` |
| A menu closes | fade, shrink to 96%, 0.1 s | at once | 0.1 s (Q1506) | `v-menu` |
| A section unfolds | height 0.25–0.3 s, words fade 0.2 s, 0.08 s late; chevron turns 200 ms | unfolds on the soft spring, words fade | chevron turns in 200 ms too | `v-fold` |
| A message or card appears | fade, rise 6 points, grow from 98%, 0.25 s | fade, rise 4 points, 0.2 s | unchanged | `v-message` |
| A to-do ticks off | disc grows from 90% and fades in, 200 ms; tick 0.25 s, 0.08 s late; one ring bursts out, 0.55 s; a line drawn through the words, 300 ms | the disc and tick appear | KokonutUI's, all four | `v-todo` |
| A notice arrives | from below on a spring | slides up 8 points | unchanged | — |
| A button's words change | old words leave upwards, new rise, 0.2 s, with blur | at once | rise and fade, no blur | not drawn |
| A thin bar moves | 200 ms | jumps | 200 ms | not drawn |

- **Q1504, which**: A, all of the list (recommended); B, only the
  controls (press, switch, box, radio, tabs); C, none new.
- **Q1505, timing** (look.md, 2026-11-26: about 0.2 s on one soft spring
  with no bounce). A: KokonutUI's: 150–300 ms on its house curve for
  small controls, its springs for what slides, none with a visible
  bounce (its springs settle within about 1% of their end; Sandhill keeps
  no bounce); the videos of the switch, tick, radio, press, chevron,
  to-do and the tabs' right strip show it. B: everything on today's one
  soft spring.
- **Q1506, closing** (look.md: "Closing doesn't fade yet"). A: menus,
  popups and cards fade and shrink to 96% in 0.1 s as they close. B: they
  go at once.
- **Q1507, numbers** (look.md: "Numbers don't count up"; A changes
  nothing). A: numbers change at once. B: KokonutUI's rolling digits,
  0.2 s each change. The running time changes every second; rolling would
  make the window draw for 0.2 s of every second.

## 8. A looping shimmer, measured (Q1508)

KokonutUI's to-do list sweeps a highlight across the words of the item
being worked on, every 1.8 s, for ever (indigo in KokonutUI; the trial
swept a neutral light band, the same motion without the blue). Sandhill's rule is that nothing
loops (look.md, Q1292–Q1295): a turning spinner had made the window draw
60 times a second (`docs/design/static-running-mark-plan.md`). So the
shimmer was built in the test app on the AI pane's "Working for …" line
and measured the same way as then.

- **How**: a release build of the trial; Glass off; the window 1650 × 962
  on the main display, in front, the screen unlocked; the AI pane with the
  Codex stand-in's "Take your time" turn, a step running for 5 minutes; a
  new home and test daemon for each run; the app's CPU from `ps` over 30
  seconds, two rounds; frames shown a second from nsh's own monitor, in a
  run of its own. The shimmer off and on, everything else the same.
- **The app's CPU, as a share of one core**:

  | | Round 1 | Round 2 |
  |---|---|---|
  | Nothing happening | 2.23% | 2.03% |
  | The turn working, still | 2.37% | 2.27% |
  | The turn working, shimmering | 6.20% | 5.80% |

- **Frames**: still, the window draws only when its clock ticks, once a
  second; shimmering, 60 frames a second, every frame, for the whole of
  the agent's turn, which can last many minutes.
- **The window server's share** is not given: other windows on the Mac
  were drawing during the runs (it read between 19.8% and 45.2% with
  nothing moving in Sandhill's window), so its readings don't measure the
  shimmer.
- **Q1508**: A, no loop, as settled (recommended); B, the shimmer while an
  agent works, at the cost above.

## 9. How the drawings were made

- A trial patch (not committed) switched the palette, the ring, the
  edges and the press from settings read at start, drew KokonutUI's
  switch, checkbox, radio, option cards and dark tabs, and opened a
  gallery window of every control, which the check aid could move.
- Pictures: the gallery in each palette, Light and Dark (`pal-*`); its
  rows cut out (`btn-*`, `tog-*`, `ring-*`, `tabs-*`, `menu-*`, `sel-*`);
  real screens in today's look and the palettes: Settings → General
  (`gen-*`), the counting page (`count-*`), Explore a Table
  (`explore-*`); KokonutUI's site (`kk-*`).
- Videos: the gallery's region of the main display recorded in Light
  while the check aid played each motion, converted to VP9, each with a
  poster picture (`v-*.jpg`); the press video cut in two and three small
  ones padded with white, so the page's Play button fits; a still of the
  working line (`still-working.jpg`).
- The shimmer's timing used the same trial, built for release.
- Not drawn: B and C's real screens beyond Settings → General; the
  button whose words change; a thin bar moving; the recommended pair of
  Q1496 A and Q1505 A (the white plate on KokonutUI's spring: the tabs
  video has the white plate on today's spring and the dark pill on
  KokonutUI's); the videos in Dark.

## 10. How it would be built (with the recommended answers)

1. **Colours**: the accent becomes ink in `look.rs` (one value, with the
   text on it); the focus ring's shape and colours; the thin bars green;
   selection tints, frames, lines, dots and marks ink; links underlined; the
   2026-11-14 tints' test (`selection_tints_keep_their_values`) takes the
   new values. Every one of the 145 uses is visited, not only the shared
   value.
2. **Controls**: the button pills; the switch; one checkbox and one radio
   for the app, replacing the six hand-drawn radios and the plot
   window's ☑ and ☐ characters; KokonutUI's option
   cards; the AI pane's popup for every menu and popup.
3. **Motion**: the house curve and KokonutUI's springs in `look::motion`;
   press, switch, box, radio, chevron, closing fades and the to-do card,
   each through `look::motion` so Reduce Motion and the check aid's still
   mode land them at once.
4. **Checks**: pictures of every changed screen in Light and Dark, with
   Glass, text sizes 12 and 18 and a narrow window; the focus ring in its
   40 places; the timing of the window with nothing moving, so the new
   motions are seen to stop.

## 11. What was not checked

- The Mac's own Reduce Motion was not turned on (it is his setting);
  nsh's code skips its transitions when it is, and the check aid's still
  mode was used instead.
- The window server's share during the shimmer (section 8).
- The 40 focus ring places one by one, and the real data grids and Files
  tree with the new tints (the gallery's table stands in for them).

## 12. The questions

| Tag | Question | Recommended |
|---|---|---|
| Q1490 | The palette | A, ink, green for work |
| Q1491 | Buttons | A, KokonutUI's pills, today's edge strength |
| Q1492 | Pressing | A, a shade darker only |
| Q1493 | The switch | A, ink, KokonutUI's slide |
| Q1494 | Checkboxes and radio buttons | A, KokonutUI's box, today's edge strength |
| Q1495 | The focus ring | A, KokonutUI's shape, one shade darker |
| Q1496 | Tabs | A, keep the white plate |
| Q1497 | Menus and popups | A, the AI pane's popup everywhere |
| Q1498 | Text fields | A, keep today's field |
| Q1499 | Thin bars | A, the work green |
| Q1500 | Selected rows | A, ink tints at today's strengths |
| Q1501 | Lines, frames and picked marks | A, ink |
| Q1502 | Selected text | A, the Mac's own highlight colour |
| Q1503 | Blue that is content | A, keep |
| Q1504 | Which motions | A, all of the list |
| Q1505 | Their timing | A, KokonutUI's curve and springs |
| Q1506 | Closing | A, a 0.1 s fade |
| Q1507 | Numbers | A, they change at once |
| Q1508 | A looping shimmer | A, no loop |
| Q1509 | Links | A, the text colour, underlined |

## 13. Answered and built

Juanjose's answers (2026-12-18), as the coordinator passed them on:
every recommendation except three.

| Tag | Answer |
|---|---|
| Q1490 | A, ink, green for work |
| Q1491 | A, KokonutUI's pills with today's edge strength |
| Q1492 | A, a shade darker only |
| Q1493 | A, ink, KokonutUI's slide |
| Q1494 | A, KokonutUI's box at the text's size, today's edge strength |
| Q1495 | A, KokonutUI's ring, one shade darker |
| Q1496 | **B**, KokonutUI's dark pill on every tab strip (panes, title bar, both side columns); back to A on 2026-12-19 |
| Q1497 | A, the AI pane's popup for every menu and popup |
| Q1498 | **B**, KokonutUI's text fields (the light edge, 1.3:1; a darker edge and a faint halo when focused) |
| Q1499 | A, the thin bars of work green |
| Q1500 | A, ink tints at today's strengths |
| Q1501 | A, ink |
| Q1502 | A, the Mac's own highlight colour |
| Q1503 | A, keep the blue that is content |
| Q1504 | A, all the one-shot motions |
| Q1505 | A, KokonutUI's curve and springs |
| Q1506 | A, closing fades in 0.1 s |
| Q1507 | A, numbers change at once |
| Q1508 | **B**, the shimmer while an agent works, knowing its cost (about 2.5 times the CPU, 60 drawings a second); still under Reduce Motion and the check aid's still mode, and only while the agent is working |
| Q1509 | A, links in the text colour, underlined |

The settled decisions they change are written into `docs/decisions/`
with the date and tag: `look.md` (the accent, selected text, fields,
tabs, menus and popups, buttons and pressing, the checkbox and radio,
the focus ring, the switch and thin bars, motion, closing, the one loop),
`window.md` (the column edge's line, the factor drop line, the counting
bar), `editor-and-kernels.md` (the data grid's block, the cell map's and
the Signal tab's picks, the Signal list's band) and `agents.md` (the
working line's shimmer).

Built in phases on 2026-12-18, each its own commit:

1. **Colours.** `look::ACCENT` is the ink (`#171717`, white in Dark),
   with `look::primary_text()` the white or ink on it, so every one of
   the accent's uses (the main button, ticked boxes, picked cards,
   selection tints, frames, lines, dots and marks) became ink; each was
   read. The focus ring is KokonutUI's (2 points, a 2-point gap,
   `#71717B`, `#9F9FA9` in Dark), and the AI model picker's keyboard
   rings take its grey too. `look::progress_bar` (the counting pages and
   compressing) fills in the work green; the amount meters (Storage,
   the device's usage, GEO's download) draw their own fill and are ink.
   Words one clicks take `look::link` (the text colour, underlined, the
   line at 40%): the quit card's Show details, import's links, a
   package's "update", Git's Older commits and Show all lines,
   Experiment design's sources and its Work It Out toggle. Words that
   only mark something (Git's head and short names, the branch's
   counts, "Sandhill now suggests") are ink with no line, so they don't
   look clickable. Selected text in replies, rendered documents, Help,
   outputs and the other selectable texts takes the Mac's own highlight
   colour (`look::text_highlight`, read from AppKit in both
   appearances), set on those texts rather than on the window, so text
   fields keep AppKit's own. The switch's knob lost its hard-coded navy.
2. **Controls.** `look::button_look` makes every labelled button a pill:
   the main one ink (`#262626` pointed at, `#404040` pressed; white,
   `#E5E5E5`, `#D4D4D4` in Dark) with the AI pane's highlight and
   contact shadow, the plain one white with the control edge and a hair
   of shadow (`#FAFAFA` and `#F4F4F5`; white at 6, 10 and 14% in Dark),
   the red one a red pill; colours change in 0.15 s and nothing shrinks.
   The switch is KokonutUI's small one, its knob sliding 12 points in
   0.2 s, off `#D4D4D8` (`#52525C`); the See-through slider's rail is
   that off track and its thumb has an ink edge. `look::controls` holds
   the one checkbox (tick, dash for "some") and the one radio, which
   replace the boxes of Welcome, the images, Your samples, Your reads,
   GEO's list and Git's squash, the plot window's ☑ and ☐, and the radios
   of Your samples, the measure layouts, the ready-made designs, the
   images' choices, import and the plot window's widths; and the picked
   option card (a point of ink and a 4% tint) for import, the measure,
   New Table and two-way layouts and the project icons. Every text field
   takes `FieldLook` (12-point corners, `#E4E4E7`; focused `#9F9FA9`
   with a 4-point halo at 5%, no ring), and the Signal tab's search its
   frame (`look::field_frame`). Menus (`look::menu`), the accounts menu,
   the Signal tab's list, the completion list, the hover box, the
   signature hint and the metro map's station popup take `look::popup_on`:
   16-point corners, the edge at 10% and the AI popup's soft shadow, on
   the floating surface's fill, so Dark's popups stay a step lighter than
   the editor (Q960). Cards, dialogs, notices and tooltips keep the
   floating surface.
3. **Tabs.** Every picked tab is KokonutUI's dark pill (Q1496 B). A tab
   that raises itself (General's System, Light and Dark, the Guide's,
   Signal's, Pipeline map's and a diff's tabs in the title bar, a
   terminal's, the devices', the agents' pages, the side panes', the
   plot window's) is ink with white words and icon, white with ink in
   Dark, its colours changing in 0.15 s; a × or folded mark on it is its
   words at 70% with its own wash. The four strips whose pill slides (the
   Console's header, the title bar's file tabs, both side columns' icon
   tabs and the model popup's agents) are built KokonutUI's way: the ink
   pill under the tabs follows the picked one on KokonutUI's spring
   (`motion::tab_slide`), the tabs' words stay grey, and a second copy of
   them in the pill's colours (`look::pill_words`) lies over the tabs,
   taking no pointer and passed by VoiceOver, clipped to the picked tab
   and moving on the same spring, so each word is white on the pill and
   grey off it all through a slide (checked frame by frame in recordings
   of the three window strips). The clip comes from where each tab is
   (`look::TabSpots`), the side columns' from their even shares, so it
   keeps to its tab as a column is dragged. The model popup's pill never
   showed (it followed refs made anew at each redraw); each agent now
   keeps one, with a test.

   Put back on 2026-12-19 (Q1496 A). Juanjose tried the dark pill in his
   rebuilt app and wrote "标签改成kokonutUI很奇怪，能否换到之前的风格" (the
   KokonutUI tabs look odd; can they go back to the earlier style). Every
   strip and every tab that raises itself is again the raised white plate
   in its grey track (`cap_on` under `look::raise`), as before this
   phase, in Light and Dark, with its words and icon in the text colour
   and its ×'s as before; the plate still slides to the picked tab, now on
   KokonutUI's spring (`motion::tab_slide`, Q1505 A): the recommended pair
   that section 9 says was not drawn. Taken out with the dark pill: the
   second copy of the words and its clip (`look::pill_words`,
   `look::TabSpots`), the pill's own colours for words, marks and ×'s,
   and a raised tab's colours changing in 0.15 s. Its before-and-after
   page, in Light and Dark with a clip of the plate sliding, is
   `docs/design/ui/kokonut-app-wide/white-plate/`.

   Checked against the original the same day. Juanjose asked
   "回滚后的标签为什么看起来跟原来的不一样" (why the tabs after the change back
   look different from the original), and the page above had compared
   them with the dark pill, not with the app before this work. So the
   app at `9ec05056` (the code before phase 1) and today's were
   photographed in the same places, in Light and Dark: the title bar's
   tabs and project capsules, the Console's header with two terminals,
   both side columns, the model popup, General's System, Light and Dark,
   and the Guide's tab in the title bar. Every one was the same pixel for
   pixel except the model popup, where the fix that made the white plate
   show had given it a plate it never had. That plate is taken out again
   (its refs too), so the popup's picked agent is named by its words and
   mark in the text colour, as then; the original's faint grey line at
   the track's left end in Light (most likely its plate drawn with no
   width) does not come back. With Glass on the tabs match too, within 2
   of 255 colour levels (what shows through the glass). Two
   things still differ, each another answer of his, so they stay: the
   plate's slide, on KokonutUI's spring (Q1505 A), takes about twice as
   long as the soft spring it had (filmed: 90% of the way in about
   0.17 s where it took 0.10, and 99% in about 0.26 s where it took
   0.15; nsh's own formula gives 0.17 and 0.09 s for 90%, and 0.36 and
   0.21 s to stay within a thousandth), and a tab's keyboard ring is
   KokonutUI's grey ring (Q1495 A). Outside the tabs, the Files list's picked row is a neutral
   grey where it was tinted navy (Q1490 A), and the buttons are
   KokonutUI's (Q1491 A, Q1492 A). The page with the original, today's
   and the fixed app side by side, and a clip of each slide, is
   `docs/design/ui/kokonut-app-wide/tabs-as-before/`.
4. **One-shot motions** (Q1504 A, Q1506 A). Fold chevrons turn where
   they swapped icons: a section's a quarter turn in 0.2 s on the house
   curve (`look::fold_chevron`, `look::turning`), the model pill's, Older
   models' and the Console's fold a half turn; a row the page makes again
   as it opens turns from where it was (`look::turned_at`). A thin bar's
   share moves in 0.2 s: its fill is the whole track with a moving clip
   (`look::progress_bar_of`), and a bar made again with each count moves
   on from where it stood (`look::progress_bar_at`). The Save card's and
   Save Original's words change in place, the new rising 6 points into
   place as the old rise out, in 0.2 s, without the blur
   (`window::button_saying`, `look::changing_words`); the button keeps
   the old words' width while they go and then narrows smoothly to the
   new (a spring on the button's own change: it and the buttons it
   pushes move, nothing else changing then does). Filmed before that
   was added, the old words were cut short to
   "Sa…" as "Saving…" came, and a save on This Mac, which ends in a few
   hundredths of a second, closed the card at that moment, so the card
   faded out reading "Sa…"; a screen test now holds the width. A to-do ticked off
   while the agent works ticks off as KokonutUI's: its disc grows from
   90% as it fades in, a line is drawn through its words in 0.3 s, its
   check is uncovered in 0.25 s from 0.08 s on, and one ring bursts to
   twice its size as it fades in 0.55 s, then it stands as any done item;
   one already done when its card is made, or when an ended turn is
   opened again, stands still. Menus, popups and cards fade out in 0.1 s
   as they close, drawn by the window but taking no click, and gone from
   the app at once, so the screen tests see them gone as before
   (`motion::closing_layout`, asked by `pops_in` and `rises_in` as what
   they made goes). Not built: the shrink to 96%, since nsh 0.10.0
   animates a view that goes by a fade or by a shrink to nothing, one or
   the other. The fade covers the whole change it closes with: what else
   that change removes fades with it, and a fold's spring asked in the
   same change gives way to it. Recorded at 60 frames a second from the
   test app's window: the menu and the model popup fading out, the
   chevrons turning, a to-do ticked off by the stand-in agent. Found on
   the way, as it was before this work: opening the model popup over a
   conversation with steps makes the conversation flash white for about
   0.15 s (probably its steps made again and fading in; not looked into).
5. **The shimmer** (Q1508 B). While an agent works, a band of the AI
   page's own colour, 75% in its middle and clear at its ends, sweeps
   across the "Working for …" words once every 1.8 s at a steady speed,
   clipped to the words, so they lighten under it in Light and dim under
   it in Dark: KokonutUI's sweep (section 8) in the page's own colour in
   place of its indigo (`look::motion::shimmering`). Read from the
   recordings, the band takes away about the same share of the words' ink
   in both (31% in Light, 28% in Dark, over a stretch of the words). Its width and sweep follow the text size
   (70 points, from 90 left of the words to 260 right of their start, at
   13). The turn's line is made again whenever a step arrives, so the
   band's place is worked out from the clock (`shimmer_frames`) and it
   goes on from where it was. It is there only while the turn is
   Working: waiting for you, done, stopped or failed, the line is made
   without it, and the loop ends with it. With Reduce Motion, read live,
   it goes at once; with the check aid's still mode it is not made. It
   takes no pointer and VoiceOver passes it by. Measured in the test app's
   window with nsh's own monitor and the stand-in agent's 8-second step:
   0 frames a second before the turn, 60 while it worked, and 0 again from
   the second the turn ended; with the Viewer in front of the AI pane
   during the turn, 0 too (the pane's line isn't drawn then). Stop ends
   the turn when the agent answers it: the line says Working, and
   shimmers, until then. A screen test checks that the band is
   inside the words' box, goes when the work stops and is never there
   with Reduce Motion; a unit test that its keyframes go on from where
   the sweep is at any moment, at one speed.
