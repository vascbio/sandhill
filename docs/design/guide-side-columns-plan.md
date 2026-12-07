# More room for the Guide's open step

A plan, with drawings, comparing ways to give the Guide's open step more
width, starting from Juanjose's idea of moving the step list into the
main window's left column and the step's notes into the right column.
Drawn on 2026-12-07. **Nothing here is built, and no settled decision
changes until Juanjose answers Q915 to Q921 (below).**

Drawings: `docs/design/ui/guide-side-columns/`. `drawings.html` holds
every drawing at its real size (Interface size 14, Glass off, the sizes
in `app/src/look.rs`); beside it each drawing is a picture in light and
dark (`<name>-light.png`, `<name>-dark.png`). The figures in them are
made-up human data (LNCaP cells, Vehicle and R1881, six samples).

## What Juanjose asked (2026-12-07)

> can we put the left column to the left side bar and right column to the
> right sidebar of the main window to gain more space for the middle
> column of the guide pane

He chose "draw a plan first, compare several ways" before anything is
built.

## In short

- **What takes the room today.** On a 1512-point window with the AI
  shown, the Guide gets the middle column, 1058 points. The step list
  takes 232 and the step's padding 24, leaving the step 802. The notes
  (checks and "What to look at") take 40% of that, 321, beside the
  results. The results get 469, so each figure is drawn 222 points wide.
- **Moving the steps into the left column gives no room by itself.** The
  left column is a fifth of the window: 302 points at 1512 and 512 at
  2560, wider than the 232-point step list. With Juanjose's idea the step
  itself gets narrower (802 to 732 at 1512, 1536 to 1256 at 2560). Its
  results still get wider (469 to 732 at 1512) only because the notes
  leave their side. Moving the notes below the results inside the Guide
  gives more (802) without touching either column.
- **On the 2560-point screen the step already has room.** What keeps
  the figures small there is the Guide's own rule: two figures to a row,
  each at most 280 points wide and the row at most 566. Every option
  stops at 269-point pictures unless that rule changes (Q916).
- **Recommended: option 4, "the Guide fits itself",** with figures that
  fill the room (Q916 A). The notes sit beside the results only when the
  results keep room for two figures at today's largest size (269 points;
  a 566-point row); otherwise they go below the results, with any
  warning moved to the top. The step list, the
  AI and the left column stay as they are. At 1512 with the AI shown the
  results go from 469 to 802 points and each figure from 222 to 385; at
  2560, from 910 to 1204 and from 269 to 552, with the notes still
  beside them.

## How the Guide shares its width today

From `app/src/quick/guided/view.rs` (`frame`, `step_body`) and
`app/src/layout.rs` (`column_widths_least`):

- **The columns.** The window is split 2 : 5 : 3. A guided project opens
  with the left column hidden, so the middle takes its room, and the
  right column on the AI. The narrowest widths are 180 points for the
  left column, 360 for the middle and 240 for the right.
- **The step list** is 232 points wide (`GUIDE_RAIL`). Each step shows its
  mark, number, name and a one-line result. When the middle is narrower
  than 760 points (`GUIDE_FOLD`), the list folds into a row of chips
  above the step. The chips take about 40 points of height and no width.
- **The step** has 12 points of padding on each side.
- **The notes** sit beside the results at 40% of the step's width when the
  step is at least 760 points wide (`GUIDE_RESULT_SPLIT`); otherwise they
  go below the results. The notes are the step's checks (warnings first,
  then the passed ones) and "What to look at".
- **The results** hold the number tiles, the figures and the tables.
  Figures sit two to a row (`plot_grid`): each takes 49% of a row that is
  at most 566 points, and the picture is drawn at most 280 points wide
  (`FIGURE_MAX_WIDTH`). In practice a picture is never wider than 269
  points. Explanations stop at 480 points (`GUIDE_PROSE`).
- **A figure's Options… panel** takes the place of the figures and the
  notes. It needs 870 points to draw its figure at full size (a 560-point
  figure beside a 280-point column of options).

What this gives today (the window's first size, 1470 points, behaves like
1512: results 452, figures 213):

| Window | Step | Results | Notes | Figure width | Options… figure |
|---|---|---|---|---|---|
| 2560, the AI shown | 1536 | 910 | 614 beside | 269 | 560 |
| 2560, the AI hidden | 2304 | 1370 | 922 beside | 269 | 560 |
| 1512, the AI shown | 802 | 469 | 321 beside | 222 | 492 |
| 1512, the AI hidden | 1256 | 742 | 502 beside | 269 | 560 |

Drawing: `today-light.png`, `today-dark.png`.

## The four options

The numbers below are for the case that decides between them: a
1512-point window (a 14-inch MacBook Pro) with the AI shown. "Figure
width" is given twice: with today's figure rule, then with Q916's
recommended rule, under which figures grow to fill the results. The full
tables are in "The numbers side by side".

### Option 1: steps in the left column, notes in the right column (Juanjose's idea)

- **Steps** becomes the first of the left column's tabs in guided
  projects, before Files, Variables, Git and Packages. Its rows are the
  step list's rows. Its icon could be the list with ticks that Sandhill
  already has, though the agents' plans use that one; a new icon may be
  better. The guided layout opens the left column on Steps instead of
  hiding it.
- **Notes** becomes a tab in the right column after the AI. It shows the
  open step's name, its checks and What to look at, and needs a new icon
  (drawn here with Lucide's clipboard-check).
- **The open step** gets the editor's whole width.

At 1512 with the AI shown: the left column takes 302, so the step is 732
(today 802) and so are its results (today 469). Figures are 269 wide
(351 if they grow). The Options… figure is 422 (today 492).

- **Another file in front** (a script, or the Data Explorer opened by
  Open Table): Steps and Notes stay in view. A press on a step brings the
  Guide back on that step. This is the one thing only options 1 and 2 do.
- **The left column hidden** (⌘B, a drag, Fill the Window): the steps
  are gone. The Guide needs its step list back while their column is
  hidden or shows another tab (Q919). Showing Files or Variables now
  hides the steps, which is the problem that moved the Guide out of the
  left column on 2026-11-22.
- **The right column hidden:** the notes need a place in the Guide, below
  the results.
- **A narrow window:** at 1000 points the left column takes 200 and the
  step gets 476 (today 676, with the chips). At 720, the narrowest
  window, the side columns give way together (154 and 205) and the step
  gets 337 (today 456).
- **Options… open:** the panel takes only the figures' place; the Notes
  tab still shows the notes. Its figure is 422 at 1512.
- **Explored tables' Guide** has no steps or notes, so it keeps the
  left column hidden and doesn't change (Q921).
- **The single-cell and Python Guides** use the same frame: the R
  single-cell steps go through `step_body`, and the Python Guide has its
  own copy of the notes rule (`with_notes`), which has to change too.
  Their lists are longer (up to 12 steps from FASTQ files), so the Steps
  tab scrolls as the list does today.
- **The AI column:** it gets a fourth tab, and the conversation is hidden
  while Notes is in front. If Notes came forward by itself when a step
  finished, it would be the kind of switch Plots made, which Juanjose
  removed on 2026-12-07. If it doesn't, a warning stays behind a tab
  unless the tab has a dot (Q920).
- **The left column's narrowest width:** five icon tabs need
  5 × (Interface size + 18) + 16 points: 176 at size 14 (still 180),
  181 at 15, 196 at 18. Today's four tabs stay under 180 at every size.
  The title bar's device capsule follows the left column's width (only
  its logo at 180, stepping aside under 154), so it needs a look too.

Drawing: `option-1-light.png`, `option-1-dark.png` (Notes picked).

### Option 2: steps in the left column, notes in the Guide

Steps as in option 1. The notes stay in the Guide, below the results,
with any warning at the top of the results (Q917).

At 1512 with the AI shown: the same widths as option 1 (step and results
732; figures 269, or 351 if they grow; Options… figure 422).

- **Another file in front, the left column hidden, a narrow window,
  Explored tables:** as in option 1.
- **The right column hidden:** only more room.
- **Options… open:** the panel takes the place of the figures and the
  notes, as today; its figure is 422 at 1512.
- **The single-cell and Python Guides:** as in option 1.
- **The AI column:** unchanged.

Drawing: `option-2-light.png`, `option-2-dark.png` (the warning at the
top; What to look at starts under the figures).

### Option 3: everything in the Guide, the step list folds to numbers

- **The step list folds** to 64 points: each step's mark and number,
  room enough for two-digit numbers. A step's name and one-line result
  show in its tooltip. › at the list's foot unfolds it and ‹ folds it,
  and the choice is kept for the project on this Mac. Below 760 points
  the chips stay, as today.
- **The notes** go below the results, with any warning at the top
  (Q917).

At 1512 with the AI shown: the step and its results are 970 (today 802
and 469). Figures are 269 wide (467 if they grow). The Options… figure is
at its full 560. This option gives the most room, but while folded the
names and one-line results are only in tooltips.

- **Another file in front, a column hidden, Fill the Window:** as today;
  a hidden column only gives more room.
- **A narrow window:** as today (the chips below 760).
- **Explored tables' Guide:** unchanged.
- **The single-cell and Python Guides:** the same fold. Their longer
  lists are shorter folded.
- **The AI column:** unchanged.
- **A variant:** the row of chips at every width instead of a folded
  list. It costs about 40 points of height and no width (the step would
  be 1034 at 1512) and keeps the names, but not the one-line results.
  The 9 to 12 chips of an analysis from FASTQ files don't fit in 1058
  points and would scroll sideways.

Drawing: `option-3-light.png`, `option-3-dark.png`.

### Option 4: the Guide fits itself (recommended)

- **The notes sit beside the results only when there is room:** the
  results must keep room for two figures at today's largest size (269
  points; a 566-point row) beside a notes column. That means a step at
  least 898 points wide. The test stays the same when figures grow
  (Q916 A), so the notes stay beside whenever today's figures fit. That
  costs some figure size: at 1512 with the AI hidden the notes sit beside
  and figures are 445 points; with the notes below they would be 552. The notes
  column is a fixed 320 points (like Explored tables' facts column)
  instead of 40%: at 2560 today's 40% is 614 points, more than its text
  uses.
- **Otherwise the notes go below the results,** with any warning moved
  to the top of the results, where it is seen before Continue (Q917).
- **The step list and its names stay,** folding into chips below 760, as
  today.
- **Figures fill the room** they are given (Q916).

At 1512 with the AI shown: the step stays 802, and its results go from
469 to 802. Figures are 269 wide (385 if they grow). The Options… figure
stays 492. At 2560 with the AI shown, the notes stay beside the results
at 320: the results go from 910 to 1204 and figures to 552.

- **Another file in front:** as today.
- **A column hidden:** more room, and the notes come back beside the
  results once there is room (1512 with the AI hidden: results 924,
  notes 320 beside them).
- **A narrow window:** as today.
- **Options… open:** as today (492 at 1512, 560 at 2560).
- **Explored tables' Guide:** unchanged.
- **The single-cell and Python Guides:** the same rule through one
  function: the R steps, the Python Guide's `with_notes`, and the reads
  pages (Your reads, Count the reads, Read quality), which put their
  checks beside their results by the same 760-point test today.
- **The AI column:** unchanged.

Drawings: `option-4-light.png`, `option-4-dark.png` (1512, the AI shown);
`option-4-end-light.png`, `option-4-end-dark.png` (the same step
scrolled to its end, What to look at and the passed checks under the
figures); `option-4-2560-light.png`, `option-4-2560-dark.png` (2560, the
AI shown, the notes beside the results).

## The numbers side by side

Points. "Step" is the room right of the step list, inside its padding.
"Results" is where the tiles, figures and tables go. "Figure width" is
the picture's width: today's rule, then Q916 A's (two to a row, each at
most 560). The guided layout hides the left column; options 1 and 2 show
it on Steps. The to-scale picture is `widths-light.png` and
`widths-dark.png`.

**2560-point window, the AI shown** (right column 768; left column 512
when shown)

| | Today | 1 | 2 | 3 | 4 |
|---|---|---|---|---|---|
| Step | 1536 | 1256 | 1256 | 1704 | 1536 |
| Results | 910 | 1256 | 1256 | 1704 | 1204 |
| Notes | 614 beside | Notes tab | below | below | 320 beside |
| Figure width | 269 / 438 | 269 / 552 | 269 / 552 | 269 / 552 | 269 / 552 |
| Options… figure | 560 | 560 | 560 | 560 | 560 |

**2560-point window, the AI hidden**

| | Today | 1 | 2 | 3 | 4 |
|---|---|---|---|---|---|
| Step | 2304 | 2024 | 2024 | 2472 | 2304 |
| Results | 1370 | 2024 | 2024 | 2472 | 1972 |
| Notes | 922 beside | below | below | below | 320 beside |
| Figure width | 269 / 552 | 269 / 552 | 269 / 552 | 269 / 552 | 269 / 552 |
| Options… figure | 560 | 560 | 560 | 560 | 560 |

**1512-point window, the AI shown** (right column 454; left column 302
when shown)

| | Today | 1 | 2 | 3 | 4 |
|---|---|---|---|---|---|
| Step | 802 | 732 | 732 | 970 | 802 |
| Results | 469 | 732 | 732 | 970 | 802 |
| Notes | 321 beside | Notes tab | below | below | below |
| Figure width | 222 / 222 | 269 / 351 | 269 / 351 | 269 / 467 | 269 / 385 |
| Options… figure | 492 | 422 | 422 | 560 | 492 |
| Step names in view | yes | yes, in the left column | yes, in the left column | numbers only | yes |
| The AI in view | yes | not while Notes is in front | yes | yes | yes |

**1512-point window, the AI hidden**

| | Today | 1 | 2 | 3 | 4 |
|---|---|---|---|---|---|
| Step | 1256 | 1186 | 1186 | 1424 | 1256 |
| Results | 742 | 1186 | 1186 | 1424 | 924 |
| Notes | 502 beside | below | below | below | 320 beside |
| Figure width | 269 / 355 | 269 / 552 | 269 / 552 | 269 / 552 | 269 / 445 |
| Options… figure | 560 | 560 | 560 | 560 | 560 |

Two things the tables show:

- **With today's figure rule, every option draws the same 269-point
  figures**, at both window sizes. The extra width is mostly blank unless
  the figures may grow (Q916).
- **Figures that grow help most at 2560 even with no layout change**
  (today 269, then 438); **at 1512 they help only once the notes stop
  taking the side** (today 222 either way).

## What I recommend, and why

**Option 4, with figures that fill the room (Q916 A)**, for four reasons:

1. **It gives the step its room where it is short.** At 1512 with the AI
   shown, the results go from 469 to 802 points and each figure from 222
   to 385 wide, about three times the area. Options 1 and 2 give 732 and
   351.
2. **Nothing moves to another column.** The step names and their
   results stay in the list, the warning moves to the top of the step,
   the AI stays in its column, and Files and Variables stay one tab away
   in the left column. What to look at moves under the figures at 1512,
   a scroll away, and stays beside them at 2560. With options 1 and 2,
   Steps and Files share one column, one at a time; with option 1, Notes
   and the AI share another.
3. **It keeps what is settled.** No settled decision changes (see below),
   and it works the same in every Guide (bulk RNA-seq, ATAC-seq,
   single-cell in R and Python, immunofluorescence, Explored tables).
4. **It is the smallest change.** One rule replaces the width test the
   Guide repeats in about ten places, and the figure grid gets a larger
   limit.

What option 1 does that option 4 doesn't: the steps stay in view while a
script or a table is in front, and the notes stay beside a table opened
from the step. If Juanjose wants that, option 1 works best with the left
column opening at the step list's width, 232 points, instead of a fifth
of the window (Q918). The step then keeps today's 802 points at 1512 and
gains the notes' room, as option 4 does.

## Settled decisions each option changes

From `docs/decisions/window.md` unless said otherwise.

- **"The Guide uses the editor's width (Juanjose, 2026-11-22 …): … a
  column of steps on the left with each step's mark and one-line result,
  and the open step on the right …"**: options 1 and 2 move the column
  of steps out of the Guide; option 3 folds it to marks and numbers.
- **"The left column starts hidden in the guided layout (Juanjose,
  2026-11-23: the Guide shows the plots; the title bar's sidebar button
  shows it), with the editor taking its room"**: options 1 and 2 open it
  on Steps.
- **"Left: Files, Variables, Git and Packages as icon tabs at its top,
  one shown at a time (question 322 …)"**: options 1 and 2 add Steps in
  guided projects.
- **"Right: the AI, the Viewer and Help as icon tabs (question 324;
  Plots was the second until Juanjose removed it, 2026-12-07, question
  847)"**: option 1 adds Notes. "The right column opens on the AI" stays
  only if Notes never comes forward by itself (Q920).
- **"The narrowest widths are 180 points for the left column …"
  (question 358)**: with options 1 and 2, five tabs need 181 to 196
  points at Interface sizes 15 to 18.
- **"… a narrow editor folds the steps into a row of chips. Explored
  tables' Guide uses the same frame."**: options 1 and 2 change where the
  steps are; option 3 adds the folded list above 760 points.
- **The reason the Guide left the left column** (Juanjose, 2026-11-22,
  `docs/design/guide-in-editor-plan.md`: "Variables should stay visible in
  the left column"): options 1 and 2 bring part of the Guide back there,
  where Steps and Variables are shown one at a time.
- **Option 4** changes none. The notes' place and the figures' size are
  not settled lines. The approved `docs/design/guide-editor-plan.md`
  asked for "warnings and checks … at the top of the step, where they are
  seen before Continue", which option 4 does for warnings.

## How it would be built

**Every option** changes the Guide's width test, which today is repeated
in about ten places (`rail = if narrow { 0 } else { GUIDE_RAIL }` and
`editor - rail - 2 × 12 >= GUIDE_RESULT_SPLIT`):

- `app/src/quick/guided/view.rs`: `Shown::narrow`, `frame` (the list or
  the chips), `step_body` (the notes, and the Your samples table while
  cells are counted), `bulk_samples_while_counting`, `samples_table`,
  and the reads pages' `wide` in `atac_quality`, `count_page`,
  `pipeline_page` and `quality_page_body`.
- `app/src/quick/single_cell/view.rs`: the samples table's width.
- `app/src/quick/single_cell/python/view.rs`: `with_notes` and the
  samples table's width.
- `app/src/quick/view/mod.rs`: `GUIDE_FOLD` and Explored tables' Guide.
- `app/src/quick/guided/reads/tests.rs`: a test that reads the fold.

They would all use two functions on `Shown`, the step's width and whether
the notes sit beside the results, so the rule lives in one place.

**Option 4:**

1. Add the notes' width (320) and the room for two figures (566).
2. Move the warnings to the top of the results when the notes are below.
   `guide_checks` already splits warnings from passed checks.
3. Apply Q916's figure rule in `plot_grid`, `FIGURE_MAX_WIDTH`
   (`app/src/guide/figures.rs`) and the ATAC-seq figures
   (`reads/atac/figures.rs`).
4. Test the rule as a plain function of the editor's width: 2560 and
   1512, with and without the AI, at the narrowest window and at
   Interface sizes 12 and 18.
5. Write the new rule into the Guide paragraph of `window.md`.

**Option 3** adds the folded list to `frame` and `step_row`, its ›
button, tooltips, and a field in the project's saved panes
(`app/src/guide/layout.rs`).

**Options 1 and 2** add a Steps tab to `LeftTab`, shown only in guided
projects while the Guide is shown. They change `panes.rs` (its name, icon
and pane), `window.rs` (the left column's tabs) and `left_min()` (five
tabs). The guided layout in `guide/layout.rs` opens on Steps, and saved
projects read the new tab. The Guide's `frame` draws its step list only
when the Steps tab isn't showing (Q919). **Option 1** also adds Notes to
`RightTab` (a new icon through `docs/design/ui/icons/catalog.json` and
`build.py`), its pane, and its dot (Q920).

**Checks on screen** (once built and only if Juanjose asks): with human
data only, as always: a bulk RNA-seq analysis, a single-cell one and
an ATAC-seq one, at 1512 and 2560, light and dark, with a figure's
Options… open.

## Questions for Juanjose

Q918 and Q919 matter only if he picks option 1 or 2, and Q920 only for
option 1.

- **Q915: Which layout?**
  - **A (recommended): option 4,** the Guide fits itself: the notes sit
    beside the results only while two figures of today's largest size
    (269 points) fit beside them. At 1512 with the AI shown, results 802
    and figures 385; nothing moves to another column.
  - B: option 3, the step list folds to numbers. The most room (results
    970, figures 467), but names are only in tooltips while folded.
  - C: option 2, Steps in the left column, notes below the results
    (results 732, figures 351).
  - D: option 1, Juanjose's idea: Steps in the left column, Notes beside
    the AI (results 732, figures 351; the AI hidden while Notes is in
    front).
- **Q916: When the step has room, how large are its figures?**
  - **A (recommended): two to a row, as wide as the room allows, each at
    most 560 points,** the size the Options… panel draws them. At 2560
    with the AI shown they become 552 wide with option 4, and 438 even
    with no layout change (today 269).
  - B: as many to a row as fit, each at most 280 (three to a row from
    about 880 points, four from about 1170).
  - C: as today, two to a row at most 280.
- **Q917: Where do the notes go when they are not beside the results?**
  - **A (recommended): any warning at the top of the results; What to
    look at and the passed checks below them.** The warning is seen
    before Continue.
  - B: all of them below the results, as a narrow Guide does today.
  - C: all of them above the results, under the step's explanation.
  - D: folded into one line ("What to look at · 1 check passed") that
    opens in place; warnings always shown.
- **Q918: With Steps in the left column, how wide does it open in a
  guided project?**
  - **A (recommended): 232 points, the step list's width,** so the step
    keeps today's width and gains the notes' room.
  - B: a fifth of the window, like every project (302 at 1512, 512 at
    2560).
- **Q919: With Steps in the left column, what does the Guide show while
  that column is hidden or shows another tab?**
  - **A (recommended): today's step list comes back in the Guide,** so
    the steps are always one press away.
  - B: the row of chips above the step.
  - C: nothing; Continue moves on, and ⌘B shows the steps again.
- **Q920: With Notes beside the AI, does it come forward by itself?**
  - **A (recommended): never by itself.** A dot on its tab says the open
    step has a warning, like the AI tab's dot.
  - B: it comes forward when a finished step opens, hiding the
    conversation.
- **Q921: Explored tables' Guide?**
  - **A (recommended): unchanged.** Its tables and What we know stay
    beside what can be made, folding under 760 points as today. It has
    no steps or notes.
  - B: it follows the chosen option: with options 1 and 2 its tables and
    What we know move to the left column's Steps tab.

## Drawings

In `docs/design/ui/guide-side-columns/`, each as `-light.png` and
`-dark.png`:

- `today`: the Guide today, 1512 points, the AI shown.
- `option-1`: Steps in the left column, Notes picked in the right.
- `option-2`: Steps in the left column, the notes below the results.
- `option-3`: the step list folded to numbers.
- `option-4`: the Guide fitting itself at 1512 points.
- `option-4-end`: the same step scrolled to its end.
- `option-4-2560`: option 4 on a 2560-point window.
- `widths`: every option's columns to scale, at 2560 and 1512, with and
  without the AI.

`drawings.html` is their source. Open it with `#option-4-light` (or any
drawing's name and `-light` or `-dark`) to see one drawing alone.
