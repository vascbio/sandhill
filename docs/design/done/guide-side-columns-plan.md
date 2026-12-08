# More room for the Guide's open step

A plan, with drawings, for giving the Guide's open step more room. Drawn
on 2026-12-07 in two rounds. **Approved by Juanjose on 2026-12-07 (Q919,
Q920), with the immunofluorescence Guide added the same day; built
2026-12-07** (see "As built"). He turned down the first round's four layouts
the same day. The second round keeps the steps where they are, narrows
the Guide's right column to 30% with a fix that keeps the middle
column's text out of it, and lets the figures grow when the middle
column is wider. Both questions were on the Live page
`docs/design/ui/guide-side-columns/notes-column-page.html`, in Chinese,
light and dark. The decision is written in the Guide paragraph of
`docs/decisions/window.md`.

## Juanjose's answers (2026-12-07)

Both recommended answers:
- **Q919: A, 30%.** The right column is 30% of the step's width, with
  the fix for every width (below): it starts at the step's title,
  nothing in the middle column is drawn past its edge, and below a
  760-point step the notes go under the results. At 1512 with the AI
  shown, the middle column goes from 469 to 549 points and the right
  column from 321 to 241.
- **Q920: A, the figures grow:** two to a row, each as wide as the
  middle column allows, up to 560 points (today at most 280). With the
  30% column they are 261 points at 1512 with the AI shown (today 222),
  417 with the AI hidden and 513 at 2560 with the AI shown (today 269 at
  both).

## Juanjose's addition (2026-12-07)

> 免疫荧光向导的右边栏也改成 30%

The immunofluorescence Guide's right column is 30% too. Its notes are
no longer a fixed 300-point column: they follow the same rule as the
other Guides (30% of the step from the title down, under the results
below a 760-point step). Its comparison figures share the figure grid
and grow with it.

## Juanjose's answer to the first round (2026-12-07)

> 四种放法都不满意。主要有时候中间栏文字会跑到右边栏里，很不美观。让我看看缩小右边栏宽度是什么样子

None of the four layouts. The main problem is that text in the middle
column sometimes runs over into the right column, which looks ugly. He
asked to see a narrower right column.

So the steps stay in the step list at the left of the Guide, and nothing
moves into the window's side columns. In his words, the **right column**
is the Guide's notes column (a finished step's checks and What to look
at) and the **middle column** is the step's results.

## Why text runs into the right column

Found by reading the code; the app was not run.

**The cause: the opening lines are laid out across the whole step.** A
finished step's notes sit in a column of 40% of the step's width beside
its results, once the step is at least 760 points wide (`step_body`).
Above both columns sit the step's title, its explanation and a few
one-line messages, and those are laid out against the whole step, not
against the middle column. The explanation stops at 480 points
(`GUIDE_PROSE`); some lines have no limit. On a laptop with the AI shown,
the middle column under them is narrower than 480:

| Window | Middle column | The right column starts at | The explanation (at most 480) | A line with no limit (about 545) |
|---|---|---|---|---|
| 1470 (the window's first size), the AI shown | 452 | 464 | up to 16 points into it | about 80 points into it |
| 1512, the AI shown | 469 | 481 | ends in the 12-point gap | about 65 points into it |
| 1512, the AI hidden | 742 | 754 | stays in the middle | stays in the middle |
| 2560, the AI shown | 910 | 922 | stays in the middle | stays in the middle |

Points from the left edge of the step's text. Dragging the AI column
wider has the same effect as a narrower window, down to a 760-point
step, where the middle column is 444.

**What sits above the split, place by place.** Seven places put notes
beside results:

- `step_body` (the bulk RNA-seq, ATAC-seq and single-cell R Guides): the
  explanation (at most 480); an error or a stopped run's line (480); a
  missing input's line (480) with its Locate… button after it, which
  lands past 480; and in a single-cell analysis started from FASTQ files,
  the Quality check's line "This step checks each cell. Read quality
  checks how the reads were counted and the cells found.", which has no
  limit. This last line is the one drawn on the Live page.
- The Python single-cell Guide (`with_notes`): the title, a stopped
  run's lines, the cutoff rules (480) and, with Change… open, the cutoff
  form.
- The reads pages (Count the reads, Read quality, the full pipeline,
  Find the peaks and ATAC-seq's Read quality): the title, the Quick and
  Full pills and the explanation (480).

**Inside the middle column, nothing was found to spill.** Text always
stays in its box: nsh wraps it, breaking a word that is too long for the
line, or cuts a one-line text with "…" (its own tests say so: only text
set not to wrap draws past its box, and the Guide sets none). Rows of
tiles and buttons wrap, figures shrink with the column (49% each), and
the reads pages' tables cut themselves at the column's edge. The widest
fixed pieces (a 240-point field, the Options… panel's 280-point column)
are narrower than 452. But the middle column doesn't clip, so a box
wider than it would be drawn over the notes.

## The fix, for every width

1. **The right column starts at the step's title.** The title and the
   opening lines go into the middle column and wrap at its width, so no
   line crosses into the right column. The warnings then sit at the top
   right, beside the title.
2. **The middle column clips**, so nothing can be drawn over the right
   column.
3. **Below 760 points of step width the notes go under the results**, as
   today (see "When the window is too narrow").

The immunofluorescence Guide laid out its notes another way: a fixed
300-point column that went under the results when they would be
narrower than 420 points (`images/view/mod.rs`, `split`). Juanjose's
addition the same day moved it to the same rule as the other Guides.

## The right column's width: four choices (A chosen)

Points. "Figures" is each picture's width with today's rule, then with
Q920's recommended rule (two to a row, each at most 560).

| | 1512, the AI shown | 1512, the AI hidden | 2560, the AI shown |
|---|---|---|---|
| **Today, 40%**: middle / right | 469 / 321 | 742 / 502 | 910 / 614 |
| figures | 222 / 222 | 269 / 356 | 269 / 438 |
| **A. 30%**: middle / right | 549 / 241 | 867 / 377 | 1063 / 461 |
| figures | 261 / 261 | 269 / 417 | 269 / 513 |
| **B. 25%**: middle / right | 589 / 201 | 930 / 314 | 1140 / 384 |
| figures | 269 / 281 | 269 / 448 | 269 / 551 |
| **C. A fixed 300**: middle / right | 490 / 300 | 944 / 300 | 1224 / 300 |
| figures | 232 / 232 | 269 / 455 | 269 / 552 |
| **D. 40%, with the fix only** | as today | as today | as today |

- **A. 30%.** On a laptop with the AI shown the middle column gains 80
  points and figures go from 222 to 261 wide, near today's limit. The
  right column is 241 points, about 37 characters a line.
- **B. 25%.** The widest middle column, but on a laptop with the AI shown
  the right column is 201 points: the warning's one line is cut much
  shorter (today's 321 already cuts it) and What to look at takes about
  7 lines. Keeping the right column at 220 or more needs the notes to go
  under the results below an 880-point step, which on a laptop with the
  AI shown is always.
- **C. A fixed 300**, the immunofluorescence Guide's rule (under the
  results when they would be narrower than 420): one rule for every
  Guide. It gains least on a laptop (21 points) and most on a wide
  screen, where the gain is blank unless figures grow.
- **D. 40%, with the fix only.** Today's widths; for if the overflow was
  the whole problem.

## When the window is too narrow

Below a step width of 760 points the notes go under the results, as
today. For A and D the rule stays. C's own rule (the middle column at
least 420) comes to 732 points, about the same. B needs 880, as above.
For example, a 1200-point window with the AI shown leaves a 584-point
step, and the warning and What to look at sit under the figures.

## Figures and the wider middle column

Figures are at most 280 points wide, and two to a row in a row of at
most 566, so in practice at most 269. A wider middle column is mostly
blank unless that rule changes:

- On a laptop with the AI shown, every choice stays close to the limit:
  A 261, B 269, C 232 (today 222).
- With the AI hidden or on a 2560-point window, every choice draws
  269-point figures. At 2560 with A, the middle column is 1063 points,
  two figures take 566, and about 500 points stay blank.

That was Q920. Juanjose chose its recommended answer, so with the 30%
column the figures are 417 points at 1512 with the AI hidden and 513 at
2560.

## What I recommended (both chosen)

**Q919: A, 30%, with the fix.**

- It gives the most on the window Juanjose uses most while keeping the
  right column readable: the middle column 549 points (today 469),
  figures 261 (today 222), the right column 241.
- B squeezes the right column to 201 on a laptop.
- C gains little on a laptop.
- D keeps today's widths.

**Q920: A, figures grow** (two to a row, each at most 560, the size the
Options… panel draws them), so the room the narrower column gives isn't
blank on wide windows.

## The questions (answered on 2026-12-07)

They were on the Live page
`docs/design/ui/guide-side-columns/notes-column-page.html`:

- **Q919: How wide should the Guide's right column be?**
  - **A (recommended, chosen): 30%.**
  - B: 25%.
  - C: A fixed 300 points.
  - D: Keep 40%, with the fix only.
- **Q920: When the middle column is wider, should the Guide's figures
  grow?**
  - **A (recommended, chosen): Yes, two to a row, each at most 560.**
  - B: More to a row, each at most 280.
  - C: As today.

Q920 replaced the first round's unanswered question about the figures.
The page also asked Juanjose to paste a screenshot if the screen where
he saw the overflow wasn't the one drawn.

## How it will be built

- **One function lays out a step beside its notes**, used by the seven
  places:
  - `step_body` in `app/src/quick/guided/view.rs`.
  - `with_notes` in `app/src/quick/single_cell/python/view.rs`.
  - The reads pages: `done` in `reads/view.rs`, `reads/quality.rs`,
    `reads/pipeline/view.rs`, `reads/pipeline/atac.rs` and
    `reads/atac/quality.rs`.

  It takes the step's opening lines into the middle column, gives the
  right column 30% of the step, clips the middle column, and puts the
  notes under the results below a 760-point step. With Juanjose's
  addition, the immunofluorescence Guide's `split` (a fixed 300 points
  until then) uses it too.
- **The reads pages' `wide` test** (today the 760-point
  `GUIDE_RESULT_SPLIT`) follows the same rule.
- **The figures (Q920 A)** are held at 280 points in three places, all
  read from `FIGURE_MAX_WIDTH` in `app/src/guide/figures.rs`: the
  thumbnail's own width there, the row in `plot_grid`
  (`app/src/quick/guided/view.rs`, two figures and the gap) and the
  ATAC-seq charts in `reads/atac/figures.rs`. All three take 560.
  `plot_grid` is shared, so the figures of the immunofluorescence
  Guide's comparison and of the reads pages' comparison grow too. The
  saved pictures need to stay sharp at 560 points, the size the
  Options… panel already draws them.
- **Tests:** the rule as a plain function of the step's width, at 1470,
  1512 and 2560, with and without the AI.
- **Docs:** the decision is already in the Guide paragraph of
  `docs/decisions/window.md`; the build changes it only where it builds
  something different.

## As built (2026-12-07)

- **One function, `beside_notes`** in `app/src/quick/guided/view.rs`,
  lays out a finished step beside its notes. It puts the step's title
  and opening lines with the results in the middle column, which clips,
  and gives the notes 30% of the step (`GUIDE_NOTES_SHARE`) from the
  title down; below a 760-point step (`notes_beside`) the notes go under
  the results. What a caller adds after it (a reads page's table, the
  pipeline's kept files, the QuPath card) stays under both columns.
  `Shown::step_width` and `Shown::notes_beside` hold the width rule that
  was repeated in about ten places.
- **Where it is used:** `step_body` (the R Guides), the Python Guide's
  `with_notes`, the five reads pages, and the immunofluorescence
  Guide's `split` (Find the cells, Positive cells, Positive areas and
  Compare groups), whose pages now pass their title and opening lines
  in. Their notes now list warnings first, before what passed, as the
  other Guides' do (decided the same day as part of the same rule; a
  passed line had come first in all four).
- **Figures:** `FIGURE_MAX_WIDTH` is 560 (`app/src/guide/figures.rs`);
  `plot_grid` and the ATAC-seq charts read it. Two to a row, each 49% of
  a row of at most 1126 points less its cell's padding, so the widest
  picture is about 544 points (a 2560-point window with the AI hidden).
- **Sharpness:** a picture 544 points wide needs 1088 pixels on a
  Retina screen. The figures R draws from saved tables are 1600 pixels
  wide or more (200 dpi), the bulk read-quality pictures at least 1200,
  Python's at 300 dpi at least 1890, the immunofluorescence SuperPlots
  1500, and the ATAC-seq charts are drawn as SVG. The narrowest are the
  single-cell barcode rank and library pictures, 1100 pixels, still
  enough; no size was changed.
- **Tests:** `app/src/quick/guided/notes_column_tests.rs` draws the
  layout without a window at the steps of 1470 and 1512 points with the
  AI shown, 1512 with it hidden, 2560 with and without the AI, and at 759
  and 760 points, through both `beside_notes` and the immunofluorescence
  `split`. It checks the 30% column, the notes beside the title, the
  long single-cell line and Locate… inside the middle column, the switch
  at 760, and each figure's width. `every_step_lists_its_warnings_first`
  in `app/src/quick/guided/images/tests/cells.rs` checks the
  immunofluorescence steps' warnings come first.

## Drawings

- `docs/design/ui/guide-side-columns/notes-column-page.html`, the Live
  page for Q919 and Q920. Its mockups are at Interface size 14, Glass
  off, in light and dark through the page's switch:
  - Today at 1512 (the AI shown and hidden) and 2560.
  - The narrow window.
  - Each choice at the three sizes.
  - Q920's to-scale sketches.

  The two wide drawings of each set are scaled to fit the page. The data
  is made up (a human single-cell analysis of four samples, ctrl and
  stim).
- The first round's drawings: `drawings.html` and the `today`,
  `option-*` and `widths` pictures in the same folder (below).

## The first round (turned down on 2026-12-07)

The first round compared four layouts: the steps and notes moved into
the window's side columns (Juanjose's idea), the steps alone moved there,
a step list that folds to numbers, and a Guide that puts its notes under
the results until there is room beside them. Juanjose turned down all
four (above). Its questions are closed. The layout question was answered
"none of the four". The figures question was asked again as Q920. The
others no longer apply.

### What Juanjose asked (2026-12-07)

> can we put the left column to the left side bar and right column to the
> right sidebar of the main window to gain more space for the middle
> column of the guide pane

He chose "draw a plan first, compare several ways" before anything is
built.

### In short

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
  stops at 269-point pictures unless that rule changes (the figures question).
- **Recommended: option 4, "the Guide fits itself",** with figures that
  fill the room (the figures question A). The notes sit beside the results only when the
  results keep room for two figures at today's largest size (269 points;
  a 566-point row); otherwise they go below the results, with any
  warning moved to the top. The step list, the
  AI and the left column stay as they are. At 1512 with the AI shown the
  results go from 469 to 802 points and each figure from 222 to 385; at
  2560, from 910 to 1204 and from 269 to 552, with the notes still
  beside them.

### How the Guide shares its width today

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

### The four options

The numbers below are for the case that decides between them: a
1512-point window (a 14-inch MacBook Pro) with the AI shown. "Figure
width" is given twice: with today's figure rule, then with the figures question's
recommended rule, under which figures grow to fill the results. The full
tables are in "The numbers side by side".

#### Option 1: steps in the left column, notes in the right column (Juanjose's idea)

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
  hidden or shows another tab (the hidden-column question). Showing Files or Variables now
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
  left column hidden and doesn't change (the Explored tables question).
- **The single-cell and Python Guides** use the same frame: the R
  single-cell steps go through `step_body`, and the Python Guide has its
  own copy of the notes rule (`with_notes`), which has to change too.
  Their lists are longer (up to 12 steps from FASTQ files), so the Steps
  tab scrolls as the list does today.
- **The AI column:** it gets a fourth tab, and the conversation is hidden
  while Notes is in front. If Notes came forward by itself when a step
  finished, it would be the kind of switch Plots made, which Juanjose
  removed on 2026-12-07. If it doesn't, a warning stays behind a tab
  unless the tab has a dot (the Notes tab question).
- **The left column's narrowest width:** five icon tabs need
  5 × (Interface size + 18) + 16 points: 176 at size 14 (still 180),
  181 at 15, 196 at 18. Today's four tabs stay under 180 at every size.
  The title bar's device capsule follows the left column's width (only
  its logo at 180, stepping aside under 154), so it needs a look too.

Drawing: `option-1-light.png`, `option-1-dark.png` (Notes picked).

#### Option 2: steps in the left column, notes in the Guide

Steps as in option 1. The notes stay in the Guide, below the results,
with any warning at the top of the results (the notes question).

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

#### Option 3: everything in the Guide, the step list folds to numbers

- **The step list folds** to 64 points: each step's mark and number,
  room enough for two-digit numbers. A step's name and one-line result
  show in its tooltip. › at the list's foot unfolds it and ‹ folds it,
  and the choice is kept for the project on this Mac. Below 760 points
  the chips stay, as today.
- **The notes** go below the results, with any warning at the top
  (the notes question).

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

#### Option 4: the Guide fits itself (recommended)

- **The notes sit beside the results only when there is room:** the
  results must keep room for two figures at today's largest size (269
  points; a 566-point row) beside a notes column. That means a step at
  least 898 points wide. The test stays the same when figures grow
  (the figures question A), so the notes stay beside whenever today's figures fit. That
  costs some figure size: at 1512 with the AI hidden the notes sit beside
  and figures are 445 points; with the notes below they would be 552. The notes
  column is a fixed 320 points (like Explored tables' facts column)
  instead of 40%: at 2560 today's 40% is 614 points, more than its text
  uses.
- **Otherwise the notes go below the results,** with any warning moved
  to the top of the results, where it is seen before Continue (the notes question).
- **The step list and its names stay,** folding into chips below 760, as
  today.
- **Figures fill the room** they are given (the figures question).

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

### The numbers side by side

Points. "Step" is the room right of the step list, inside its padding.
"Results" is where the tiles, figures and tables go. "Figure width" is
the picture's width: today's rule, then the figures question A's (two to a row, each at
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
  the figures may grow (the figures question).
- **Figures that grow help most at 2560 even with no layout change**
  (today 269, then 438); **at 1512 they help only once the notes stop
  taking the side** (today 222 either way).

### What I recommend, and why

**Option 4, with figures that fill the room (the figures question A)**, for four reasons:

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
of the window (the left column question). The step then keeps today's 802 points at 1512 and
gains the notes' room, as option 4 does.

### Settled decisions each option changes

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
  only if Notes never comes forward by itself (the Notes tab question).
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

### How it would be built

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
3. Apply the figures question's figure rule in `plot_grid`, `FIGURE_MAX_WIDTH`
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
when the Steps tab isn't showing (the hidden-column question). **Option 1** also adds Notes to
`RightTab` (a new icon through `docs/design/ui/icons/catalog.json` and
`build.py`), its pane, and its dot (the Notes tab question).

**Checks on screen** (once built and only if Juanjose asks): with human
data only, as always: a bulk RNA-seq analysis, a single-cell one and
an ATAC-seq one, at 1512 and 2560, light and dark, with a figure's
Options… open.

### Its questions (closed on 2026-12-07)

The left column question and the hidden-column question mattered only
for options 1 and 2, and the Notes tab question only for
option 1.

- **The layout question: Which layout?**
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
- **The figures question: When the step has room, how large are its figures?**
  - **A (recommended): two to a row, as wide as the room allows, each at
    most 560 points,** the size the Options… panel draws them. At 2560
    with the AI shown they become 552 wide with option 4, and 438 even
    with no layout change (today 269).
  - B: as many to a row as fit, each at most 280 (three to a row from
    about 880 points, four from about 1170).
  - C: as today, two to a row at most 280.
- **The notes question: Where do the notes go when they are not beside the results?**
  - **A (recommended): any warning at the top of the results; What to
    look at and the passed checks below them.** The warning is seen
    before Continue.
  - B: all of them below the results, as a narrow Guide does today.
  - C: all of them above the results, under the step's explanation.
  - D: folded into one line ("What to look at · 1 check passed") that
    opens in place; warnings always shown.
- **The left column question: With Steps in the left column, how wide does it open in a
  guided project?**
  - **A (recommended): 232 points, the step list's width,** so the step
    keeps today's width and gains the notes' room.
  - B: a fifth of the window, like every project (302 at 1512, 512 at
    2560).
- **The hidden-column question: With Steps in the left column, what does the Guide show while
  that column is hidden or shows another tab?**
  - **A (recommended): today's step list comes back in the Guide,** so
    the steps are always one press away.
  - B: the row of chips above the step.
  - C: nothing; Continue moves on, and ⌘B shows the steps again.
- **The Notes tab question: With Notes beside the AI, does it come forward by itself?**
  - **A (recommended): never by itself.** A dot on its tab says the open
    step has a warning, like the AI tab's dot.
  - B: it comes forward when a finished step opens, hiding the
    conversation.
- **The Explored tables question: Explored tables' Guide?**
  - **A (recommended): unchanged.** Its tables and What we know stay
    beside what can be made, folding under 760 points as today. It has
    no steps or notes.
  - B: it follows the chosen option: with options 1 and 2 its tables and
    What we know move to the left column's Steps tab.

### Its drawings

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
