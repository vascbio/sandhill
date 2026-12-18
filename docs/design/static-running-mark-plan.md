# Still marks for "working now": the spinner and the metro map's dot

A plan, with drawings, for showing that something is running without
anything moving. Drawn on 2026-12-13, **approved by Juanjose the same
day (every recommendation, Q1292–Q1296) and built the same day**, then
measured that evening with the screen unlocked at the time he named
(Q1296): section 2, "Measured on 2026-12-13 in the evening", and the page
`docs/design/ui/static-running-mark/measured.html`. See "Juanjose's
answers" and "Built" below. Its questions are Q1292–Q1296 on the Live page
`docs/design/ui/static-running-mark/static-running-mark-page.html`, in
Chinese, light and dark. The drawings are in the same folder, each as
`-light.png` and `-dark.png`, made by `build.py` there from
`drawings.html`. The data in them is made up: a human bulk RNA-seq
analysis of lung fibroblasts, control and TGF-β, four samples each, as
the check aid's made-up Guide.

It changed settled decisions, all in `docs/decisions/look.md` (Motion):
the working spinner (Juanjose, 2026-12-07, Q925–Q927), the metro map's
dot (2026-12-09, Q1092, Q1154), and "nothing loops but a working spinner
and the metro map's travelling dot". Section 9 lists every sentence that
changed, there and in `window.md` and `editor-and-kernels.md` (changed
on 2026-12-13 with the answers).

## Changed on 2026-12-18: a green dashed hollow circle, no cyan

Juanjose, with a picture of the Count the reads page in Dark:
"正在运行的青色半圆改成绿色的空心圆，和上面带钩的已完成图标一样颜色和大小，只不过是
空心的，另外用虚线画圆。地铁图里的药丸也不要用青色，青色和整体不搭配。" Then
"其它地方用青色的运行图标也都改了" and "地铁的药丸不用虚线". A small change he
asked for, so no plan; built the same day, `docs/decisions/look.md`
(Motion) has the settled words.

- **The mark** (`step.running`): the circle of `step.done`, hollow and
  drawn as six dashes, in the done mark's green (`Palette::running`, which
  is `ok`), at the done mark's size where one stands beside it (the
  Guide's step list, the AI's steps and the Jobs list now draw it at
  `look::icon`, as their ✓; tables and footers at `look::icon_small`,
  as theirs). Six dashes, not Lucide's eight, so they still show at a
  status dot's 7 points; Q1292's half fill is gone. It still never moves.
- **Every cyan sign of work** became the same green (14 more places): a
  status dot that meant starting, connecting or working is now the mark
  at the dot's size (`look::motion::running_dot`), since a green dot
  beside it means ready; "running 12s", a running cell's frame, Jobs'
  "Running", "Connecting" and Git's "…" are green.
- **The metro map** (Q1295): a working station keeps its thicker
  outline and its ring at 40%, now green and solid; no station is dashed
  and no cyan is left on any map. Q1293 holds by shape: ✓ and the dashed
  circle share the green.
- Cyan (`busy`) is left only where nothing runs: Git's changed files,
  unstaged count, tags and merge banner, and Storage's "in use".

## Juanjose's answers (2026-12-13)

Every recommendation, which approves the plan for building:

- **Q1292:** the half-filled circle as the still "running" mark (A).
- **Q1293:** running, waiting, done and failed stay apart by shape and
  colour, as now (A).
- **Q1294:** the running time ticks from 1 second, every time on screen
  on one shared clock (A).
- **Q1295:** no dot on the metro map, and a still ring around each
  working station (A).
- **Q1296:** the 15-minute measurement runs at a time he names (A); run
  on the evening of 2026-12-13 (section 2).

## Built (2026-12-13)

On the branch after local main had moved: the AI conversation pane now
draws the app's one spinner too (Q1298), in its conversation's row and
its running step, so the running mark stands in **22 places in 15
files**, all through `look::motion::spinner`, which keeps its name and
its test id `spinner` and draws the mark.

- **The mark** is the icon `step.running`, drawn for Sandhill in
  Lucide's stroke through the icon pipeline
  (`docs/design/ui/icons/vendor/sandhill/icons/step-running.svg`): the
  circle of `step.done` with its left half filled, with the same line at
  every size; in the busy colour, never moving.
- **The time** (`look::motion::time_since`) shows from 1 second
  (`RUNNING_AFTER_MS`) whatever Reduce Motion says, in whole seconds
  ("1.0s" first, then "2.0s" … "9.0s", "10s"; `seconds_counted`): it
  ticks on the wall clock's whole seconds and a run starts at any moment,
  so its tenths would otherwise stay the same at every tick and the
  rounding past 10 seconds would skip one ("9.6s", "11s"); "took" keeps 3
  seconds (`TOOK_AFTER_MS`, Q932). Every time counts on **one clock**
  (`look::motion::second`): one timer for the app at the wall clock's
  whole seconds, counted by the bindings that read it, which stops at
  the first tick that finds none. The notebook cells', the Quarto
  chunks' and the agent's turn clocks moved onto it; the Jobs list had
  none (its times come with each job's state).
- **The short waits** (`look::motion::wait_time_since`, from 3 seconds):
  the Signal tab's waiting mark and Save as Figure's line, Copy the
  Tracks' "Reading what to copy…" and Explore a Table's "Working the
  result out again…" (not its typing line, which isn't work). Each
  wait's start is kept in a signal (`look::motion::since_when`), so the
  page drawn again meanwhile doesn't start it again.
- **The metro map**: its dots and their layer are gone from the run
  page, the quick count's small map and the Pipeline map tab, with
  `travelling_dot`, the trip's keyframes and the path flattening that
  fed them; a working station has a ring in the busy colour at 40%, 3
  points out and 2 wide, while the run works (as a failed one has a red
  ring); the legend's Running mark has the ring, and the tab's legend
  says "the fill is the share of samples done; a ring around it".
- **The notebook's "Opening…" line** stands still across the pane's
  top, with no timer.
- **Reduce Motion** stays as it was for everything else that moves
  (menus, popups, cards, notices, the steps unfolding); the running mark,
  the times and the map no longer read it, since they never move.
- **Tests:** the 1-second rule, the clock's whole seconds (a property
  test that a time says exactly one second more at each tick, never
  skipping or repeating one, from "1.0s"), the mark's icon, a running time drawing
  once a second and its clock stopping once no time shows, the map's
  ring only while the run works, and **nothing loops**: the batches
  that draw the Guide's running footer (with and without Reduce Motion)
  and the run page's map start no animation that never ends, with a
  control that a view turning as the spinner did is caught.
- **Not changed:** the Kernels list's dot, the AI tab's dot, the thin
  bars of counted work; the AI allowance line still refreshes every 30
  seconds and a PDF preview still polls its page every 0.15 seconds
  (neither draws unless something changed).
- **Proof:** before and after pictures of each kind of place, light and
  dark, on the Live page
  `docs/design/ui/static-running-mark/proof.html` (Chinese; pictures in
  `proof/`), taken with the check aid's `shot-views` because the screen
  was locked, each build with a new test home, its own test daemon, the
  tests' Python as its only kernel and the tests' fake Codex.
- **Full test runs** (once at the end, the test daemon in place and the
  tests' Python): the workspace 1,540 passed, 0 failed, 14 ignored (no
  `crates/` change since); the app 1,290 passed, 0 failed, 1 ignored.
- **The measurement** (Q1296) ran on the evening of 2026-12-13 at
  Juanjose's time, the screen unlocked. On the new build
  `running_marks.sh`'s "as today" and "still" states draw the same, so
  it compared the build before this change (built from main at
  52da1c84, kept as `app/target/release/sandhill-before-still-marks`)
  with the one after, through the script's `APP_BIN`: section 2,
  "Measured on 2026-12-13 in the evening". The program from before was
  deleted afterwards.

## What Juanjose asked (2026-12-13)

> 能否用静态图，但是用不同图标或者不同颜色

Could the moving parts that show work in progress be still pictures
instead, told apart by different icons or different colours? He asked
after hearing what they cost: the spinner costs Sandhill 3.6% of one
core, but because it draws 60 frames a second, macOS's window server
spends about 40% of a core more redrawing the window; the metro map's
dots, at 30 frames a second, cost Sandhill 1.6% and the window server
about 20% more.

> 地铁图的移动小点能否取消

And whether the metro map's travelling dots can be removed. That is the
direction for the map: the first option for it below has no dot, and
Q1295 asks him to confirm it.

## In short

- **The cost is the motion, not the picture.** Anything that keeps
  moving makes the window draw again on every refresh of the screen,
  60 times a second, and the window server pays for each of those
  frames whatever moved: six spinners cost it about as much as one,
  since they all draw 60 times a second; the dots, which draw 30 times,
  about half as much.
- **So the dots alone are cheap to remove but save little.** On the run
  page and in the Pipeline map tab, spinners turn beside the dots, so
  the window draws 60 frames a second with or without them. Removing
  only the dots saves about 0.4% of one core in Sandhill (measured in
  the map's phase 1) and, by phase 0's numbers, little in the window
  server (inferred then; measured on 2026-12-13 in the evening, the dots
  alone cost Sandhill 0.5 to 1.5% and the window server nothing beyond
  its noise). The saving comes when the spinners stand still too.
- **Recommended:** one still mark for "running" in every place the
  spinner turns today: a circle half filled in the busy colour (Q1292);
  the other states keep their shapes and colours (Q1293); the running
  time stays and ticks once a second, from 1 second, every time on the
  page on one clock so the window draws once a second (Q1294); the metro
  map without its travelling dot, a working station ringed in the busy
  colour as a failed one is ringed in red (Q1295). The notebook's
  "Opening…" bar stands still too, so nothing in Sandhill loops.
- **Measured after building** (2026-12-13 in the evening, the screen
  unlocked, Q1296): with every mark still, the Guide, the run page and
  the Pipeline map tab cost Sandhill 1.2–1.4% of one core where the
  moving marks cost 7.2–9.9%; the window no longer asks for frames
  where it drew 58–60 a second, and changes once a second where a time
  shows; and the window server stays within 3% of its rest
  where the moving marks added 17–21% (section 2, "Measured on
  2026-12-13 in the evening"). During the day the screen was locked, so
  nothing measured then counted; section 2 also keeps the numbers
  measured unlocked on 2026-12-09 and the estimates made from them.

## 1. Where Sandhill shows "working now" today

Found by reading `app/src/`: the working spinner is drawn in 20 places
in 14 files, all through one helper, `look::motion::spinner`. "A time"
means words beside it that count each second.

| Where | What moves | A time beside it? | Code |
| --- | --- | --- | --- |
| The Guide's step list: the running step's mark | the spinner | "Running · 1m 12s" (none in the narrow step list, which shows marks only) | `quick/guided/view.rs:1409` |
| The Guide's footer | the spinner | "· 1m 12s so far" from 3 seconds, then "· last time 1m 52s" | `quick/guided/view.rs:3385` |
| The Console's prompt mark | the spinner, 9 points | "running 48s" from 3 seconds (none for the Guide's own runs, whose footer has it) | `panes/bottom/console.rs:1905` |
| The Console tab, while the Terminal or Jobs is in front | the spinner | the time | `window.rs:1701` |
| A notebook cell's run line | the spinner | "running 12s" | `cells.rs:685` |
| A Quarto chunk's results line | the spinner | "running 12s" | `quarto_page/results.rs:347` |
| The reads pages' footers (the quick count, the single-cell count, Find the peaks) | the spinner | "1h 12m so far · about 38m left" | `quick/guided/reads/view.rs:929` |
| The reads pages' sample rows: Checking, Trimming, Counting, Finding cells | the spinner | no; the footer has it | `quick/guided/reads/view.rs:1628`, `:1649` |
| The immunofluorescence Guide's running footer and rows (`Mark::Busy`) | the spinner | the footer has it | `quick/guided/images/view/mod.rs:541` |
| The full pipeline page's setting-up lines (Nextflow, the genome, the index) | the spinner | some say a size or a time | `quick/guided/reads/pipeline/view.rs:274` |
| The full pipeline page's rows: each sample's step | the spinner | no; the top line has it | `quick/guided/reads/pipeline/view.rs:1205` |
| The work folder being deleted | the spinner | "· 2m 10s so far" | `quick/guided/reads/pipeline/view.rs:2069` |
| A metro station's popup: a sample running or being tried again | the spinner | each row's time | `quick/guided/reads/metro_stations.rs:921` |
| The Pipeline map tab's bar | the spinner | the top line's time | `panes/pipeline_map.rs:479` |
| The metro map, on the run page and in the Pipeline map tab | a dot travelling into each working station, 30 frames a second | — | `quick/guided/reads/metro.rs:1004`, `look::motion::travelling_dot` |
| The Signal tab, waiting for a place's tracks | the spinner, after a third of a second | no | `panes/signal/ui.rs:337` |
| The Signal tab, saving a figure | the spinner | no | `panes/signal/ui.rs:1360` |
| Copy the Tracks to This Mac: "Reading what to copy…" | the spinner | no | `panes/signal/copy.rs:757` |
| The Jobs list: a running job | the spinner | its time, CPU and memory | `panes/bottom/jobs.rs:454` |
| Explore a Table (statistics): its working lines | the spinner | no | `quick/measure/view/mod.rs:1352` |
| A notebook while it opens: "Opening…" | a bar sliding along the pane's top, 20 steps a second, for up to a minute | no | `cells.rs:153` |

**Already still, and staying so:** the Kernels list's busy dot (read
every 5 seconds), the file tree's kernel dot while a kernel starts, the
AI tab's dot while a conversation works, the kernel picker's dot; the
agent's "Working for 1m 12s" (a time with no mark); the thin bars of
counted work.

**The places with no time beside the spinner** are short waits (the
Signal tab's tracks and figure, Reading what to copy, Explore a Table's
working lines) and rows whose page has the time in its footer or top
line (sample rows, the pipeline's rows, the images rows). With a still
mark these would show no sign of life, so Q1294's recommendation gives
the short waits a time of their own after 3 seconds ("Reading what to
copy… 12s"); the rows keep relying on their footer's time.

**Several clocks.** Every running time ticks on its own one-second
timer today (`look::motion::time_since`, the notebook cells' and Quarto's
own, the agent's, the Jobs list's), started whenever it appeared. While
the spinner turns it doesn't matter: the window draws 60 frames a second
anyway. With still marks, three times on one page would make the window
draw three times a second at uneven moments, so the plan puts every time
on one shared clock (section 10).

## 2. What it costs

### Measured on 2026-12-09, the screen unlocked

From the metro map's phase 0 (`docs/design/metro-map-plan.md`, "The
second cost check"): the release build, a 1650 × 962 window in front on
the U28H75x, Glass off, 3 minutes a reading, CPU as a share of one core
above the same window with nothing moving (Sandhill 0.35%, the window
server 2.8%).

| What moves | Sandhill | Window server | Frames a second |
| --- | --- | --- | --- |
| One working spinner | +3.61% | +40.4% | 59.1 |
| Eight travelling dots (nsh views, 30 a second), as built | +1.57% | +19.9% | 28.9 of 30 |
| The dots drawn on a canvas at 60 a second (not built) | +10.10% | +33.4% | 59.1 |

And from its phase 1 (the run page, one minute a reading): the page
with its spinners and no map, 3.93% and 4.02% of one core; with the map
and its six dots, 4.38%: **the dots add about 0.4%** where spinners
already turn. The window server wasn't read then; by phase 0's finding
that its cost follows the frames drawn, and the page draws 60 a second
either way, removing the dots there would save it little. That was
reasoning from the numbers; measured on 2026-12-13 in the evening
(below), the dots alone made no difference to the window server beyond
its noise.

### What phase 0's numbers say

- **The window server's cost follows the frames, not what moves**: about
  +35 to +40% at 60 frames a second, +18 to +20% at 30, +12% at 20.
  Each frame of the 1650 × 962 window costs it about 0.6% of a core
  for each frame a second.
- **So a still mark with a time that ticks once a second** should cost
  the window server about one frame a second, roughly +0.6% of a core,
  and Sandhill well under 0.1% (the spinner's 3.61% over 59 frames is
  0.06% a frame). These were **estimates**; measured that evening
  (below), Sandhill came within 0.2% of rest and the window server
  within 3%, in its noise.
- **Stopping only the dots** on a page where a spinner turns saves
  Sandhill about 0.4% and the window server almost nothing.

### Measured during the day, 2026-12-13: nothing that counts (locked)

The screen was locked from the start to the end of this work
(`IOConsoleLocked` was Yes). A locked Mac shows the window no frames, so
the script was only tried, in its `locked` mode with 15-second readings
(three tries; the last, after the fixes below, is the one reported):

- Sandhill read 0.7 to 1.6% of one core and the window server 0 to 1.3%,
  in no order: the spinner turning or not, the dots or not, made no
  difference. That is the check aid reading its command file four times
  a second, and noise. nsh's monitor counted 0 to 0.6 frames shown a
  second in every state (a turning spinner, unlocked, shows 59).
- What the tries did prove: the project opens through Welcome, and each
  state draws what it should. The app's own pictures of each state
  (`shot-views`, which draw on a locked screen) show the Guide with its
  two spinners, the run page with its map and dots (picture
  `today-page-dark.jpg`), the same run with no station working (no dot,
  the rows' spinners as before), the Pipeline map tab, and each again
  still.
- Found on the way: with the AI column shown, a 1650-point window leaves
  the run page under 640 points, where the map gives way to "The map
  needs a wider window to be read here."; the script now hides the right
  column first. And the check aid answers a `quick` command with two log
  lines, so the script waits on a marker of its own instead of counting
  lines.

So nothing was measured then; the cost check needed the screen unlocked
(run in the evening, below).

### The check

`tools/perf/running_marks.sh FOLDER` (with `tools/perf/running_marks_no_dots.json`):
the release app and its own test daemon, the window 1650 × 962 in front
on the main display with the right column hidden (else the run page has
no room for its map), Glass off, Dark, the made-up pages of the check
aid (nothing runs, no R or Python). Each state is read for 40 seconds,
Sandhill's CPU and the window server's from `ps`, with a picture of the
window by its id; then everything again with nsh's monitor for the
frames shown, which say whether the window moved. Each of the two runs
has a new throwaway home and daemon of its own, so the second starts as
the first did. The pairs with and without the dots are read twice,
alternately, since their difference (about 0.4% for Sandhill) is the
smallest the check looks for; the script prints each state's average.
About 15 minutes, the display kept awake by `caffeinate`, which stops by
itself. It refuses to measure on a locked screen.

| State | What it shows |
| --- | --- |
| `base` | the run page stopped: nothing moves (the zero, read first and last) |
| `guide` / `guide-still` | the Guide while Find changed genes runs: two spinners and two times, as today / every mark still, the times ticking |
| `page` / `page-no-dots` / `page-still` | the full pipeline's run page with its map: as today / the same run with no station working, so no dot but the spinners turn / everything still |
| `tab` / `tab-no-dots` / `tab-still` | the Pipeline map tab: the same three |

"Still" is the check aid's `reduce-motion on` with the page drawn again:
the spinner stands still and the time shows from the first second, as
Reduce Motion does, which is how a still mark would draw. The dots'
own saving is `page` − `page-no-dots` and `tab` − `tab-no-dots`; the
still marks' saving is `guide` − `guide-still`, `page` − `page-still`,
`tab` − `tab-still`.

Two things to know when reading it. The Guide's still state keeps two
times ticking (the step list's and the footer's), each on its own timer,
so it should draw about twice a second, not once: the "several clocks" of
section 1. And the made-up run page's times don't tick (its "1h 12m so
far" is the made-up state's), so its still state should draw nothing at
all; a real run's page draws again whenever a new state comes, every few
seconds.

### Measured on 2026-12-13 in the evening, the screen unlocked (Q1296)

At the time Juanjose named, the screen unlocked and the U28H75x free,
`running_marks.sh` ran twice with no gap between: the program from
before this change (main at 52da1c84, its spinners turning and its dots
travelling, through `APP_BIN`) from 19:01 to 19:17, then today's (main
at a0f55bfb, `app/target/release/sandhill`) from 19:17 to 19:33. The
same test daemon, a new throwaway home for each run, the made-up human
pages, 40 seconds a reading. The screen's lock was read every 2 seconds
and stayed unlocked from the first reading to the last, so every
reading counts. Besides the still marks, the second build differs from
the first only by the AI pane's notifications, which these pages don't
draw.

**Sandhill, as a share of one core** (pairs averaged; `base` read first
and last):

| State | Before, moving | Before, still (Reduce Motion) | After |
| --- | ---: | ---: | ---: |
| The Guide, Find changed genes running | 7.40% | 2.45% | 1.38% |
| The run page with its map | 9.87% | 1.50% | 1.19% |
| The Pipeline map tab | 7.22% | 1.38% | 1.18% |
| Nothing moving (`base`) | 1.66% | | 1.21% |

**Frames shown a second** (nsh's monitor, 6 seconds a state): before,
59.0 on the Guide, 58.3 and 59.0 on the run page, 60.0 and 59.5 in the
tab, and 0 in every still state; after, 0 in every state. The Guide's
time still changes once a second: nsh counts one commit a second there
in both builds (the note above expected two in the build from before,
one for each of its two timers; nsh counted one). The made-up run
page's and tab's times are in minutes, so nothing there changes each
second.

**The window server, above its own run's `base`:**

| State | Before, moving | After |
| --- | ---: | ---: |
| The Guide | +21.1% | +2.9% |
| The run page | +17.3% | +0.8% |
| The Pipeline map tab | +17.6% | +0.6% |
| `base` itself | 27.4% | 37.6% |

- Its rest rose from 27.4% to 37.6% between the runs: while the new
  build was measured, other programs were busier (a WebKit GPU process
  and a web content process at about 10% of a core each, an audio
  service, and at moments system services such as duetexpertd at up to
  85%). So the two runs' raw numbers aren't compared, only each run
  against its own `base`.
- The new Guide's +2.9% (and +2.6% for the same still page read again)
  came while Notification Center was busy too (29% of a core at one
  point). The old build's Guide under Reduce Motion also changed its time
  each second and read −0.4%, so the change once a second costs less than
  the noise (phase 0's numbers make it about 0.6%). Every still state of
  the old build was within ±1.2% of its `base`.
- On 2026-12-09, on a quiet Mac (2.8% at rest), a spinner added +40.4%;
  today, with the server at 27–38% from other programs, +17 to +21%.
  Either way the still marks remove nearly all of it.

**The dots alone** (the old build): +1.51% for Sandhill on the run page
and +0.52% in the tab; without them the window still drew 58–59 frames a
second, since the spinners turned, and the window server's difference
(+6.2% on the page, −3.0% in the tab) was within its noise. As this
section reasoned, the dots alone save little; the saving comes with the
spinners. In the new build the states with and without a working
station read the same.

**So:** with every mark still, the Guide, the run page and the Pipeline
map tab cost Sandhill what the window costs with nothing on it (within
0.2% of `base`), the window no longer asks for frames (it changes once a
second where a time shows, and not at all elsewhere), and the window
server stays within 3% of its own rest. The numbers, with the window as it was
measured, are on the page
`docs/design/ui/static-running-mark/measured.html`, in Chinese. The
program from before was deleted afterwards.

## 3. The still mark (Q1292)

One mark in place of the spinner, everywhere it turns today, at the
spinner's sizes (12 points; 9 in the Console's prompt) and in the busy
colour (#06B6D4, #22D3EE in Dark). Drawing `marks` shows every candidate
beside the marks of the other states; each option's drawing shows the
same places with its mark: the step list, a notebook cell's run line,
the quick count's rows, the Guide's footer and the minimized Console;
drawing `places` shows A in the other places (the Console tab, the
counting page's footer, the full pipeline's rows, the Pipeline map
tab's bar, the Jobs list). Apple's SF Symbols are not among the
candidates: nothing in Sandhill or nsh can draw them today, so they
would need new code; the candidates are shapes Sandhill already draws
or icons through its own pipeline.

- **A (recommended): a half-filled circle.** The circle of `step.done`
  (✓ done) and `step.failed` (✕ failed), its left half filled: one
  family of round marks, empty for "not yet", half for "running", ✓ and
  ✕ for the ends. Task boards use it for "in progress", so it reads as
  "under way" without moving. Against it: it can be read as "half
  done", which it doesn't mean; the counted work keeps its bar and "9 of
  14" for that. Drawn for Sandhill in Lucide's stroke, as `stop` was.
  Drawing `mark-half`.
- **B: the spinner standing still** (its ring with a quarter filled):
  what Reduce Motion shows today, nothing new to make. Against it: a
  spinner that has stopped is what a frozen app looks like, the opposite
  of what it should say. Drawing `mark-quarter`.
- **C: an hourglass**, Lucide's (it would be pinned through the icon
  pipeline at the revision it already pins). Says "wait" at once.
  Against it: thin at 12 points and smaller still at 9; it says "wait",
  which is the Waiting rows' word, not "working". Drawing
  `mark-hourglass`.
- **D: a filled dot**, the still busy dot of before 2026-12-07. The
  smallest. Against it: it is what Juanjose replaced with the spinner
  because it looked like nothing was happening; the step list's picked
  step that hasn't run is a ring with a dot inside, told apart from it
  only by colour. Drawing `mark-dot`.
- **Not offered: a play mark** (▶, the catalog's `run`). It is the Run
  button on every cell, chunk and step, so a ▶ beside a running step
  would look like something to press. It is in drawing `marks` only.

## 4. Colours: how running, waiting, done and failed stay apart (Q1293)

Today: done is ✓ in green, failed ✕ in red, a problem the triangle in
yellow, out of date ↻ in grey, not run an empty grey ring, a waiting row
the word "Waiting" in grey, and running the spinner in the busy colour.
Without motion, shape and colour together have to carry "running".

- **A (recommended): a shape and a colour for each state.** Everything
  as today with the still mark of Q1292 in the busy colour; the words
  keep their colours (the Console's time is already in the busy colour).
  Each state differs in shape as well as colour, so colour-blind readers
  and Light's pale cyan are covered. Drawing `colour-shape`.
- **B: one dot, a colour for each state** (green, cyan, grey, red). The
  most literal reading of "different colours". Against it: states told
  by colour alone, which the look rules avoid (the metro plan's
  colour-blind rule); done and failed lose the ✓ and ✕ used everywhere.
  Drawing `colour-only`.
- **C: as A, with more colour on the running row**: a 2-point line in
  the busy colour at its edge (as a notebook cell's edge takes the busy
  colour while it runs), and its words and time in the busy colour.
  Easier to find in a long list. Against it: the busy colour as text is
  pale on white in Light (#06B6D4 on white is about 2.4 to 1, under the
  4.5 to 1 small text needs), and it adds a third mark to one row.
  Drawing `colour-edge`.

## 5. The time: the sign that it isn't stuck (Q1294)

A still mark can't tell "working" from "stuck". Neither, in fact, can a
spinner: it turns on Sandhill's own clock, so it says only that
Sandhill's window is alive, not that R, Python or the pipeline is
getting anywhere. The running time says the same and more: it counts,
and beside "last time 1m 52s" it says whether this run is taking
longer than the last. It redraws only its own words, once a second.
So the time stays, and becomes the sign of life. Drawings show the
minimized Console during a command of 1m 56s, at 0.5 seconds, 2
seconds, 48 seconds and after it ends.

- **A (recommended): from 1 second.** The mark shows at once; the time
  from 1 second ("running 1.0s", then each second); "took 1m 56s" at the
  end, for runs of 3 seconds or more as Q932 settled. Nothing flashes
  for the many commands that end in under a second, and a run never
  shows a still mark alone for more than a second. Drawing `time-1s`.
- **B: from 3 seconds, as today while the spinner turns.** The mark
  alone for the first 3 seconds, the same as today otherwise. Drawing
  `time-3s`.
- **C: only at the end.** No time while it runs, so the window draws
  nothing at all until it ends: the cheapest. Against it: a long run
  shows the same still picture for minutes, which is exactly what looks
  stuck. Drawing `time-end`.

Today, with Reduce Motion, the time shows at once (from 0 seconds), so
a quick command flashes "running 0.0s"; A's 1 second avoids that.

With A or B, the short waits that have no time today (the Signal tab's
tracks and figure, Reading what to copy, Explore a Table's working
lines) get one after 3 seconds ("Reading what to copy… 12s"): they are
usually quick, but a slow server can make them long. The rows keep
relying on their footer's or top line's time.

## 6. The metro map without its dot (Q1295)

Today a working station has the busy outline, a green fill as high as
its samples done ("STAR 5/8"), and a dot travelling along the stretch of
line into it, 30 frames a second. The metro plan's colour-blind rule
says no state is told by colour alone: running had the dot and a
different outline. Without the dot, running needs another cue that
isn't colour. The drawings show the part of the map around STAR and
Salmon at the run page's scale (the map 1,100 points wide); drawing
`map-ring-page` shows A on the whole map, with its legend.

- **A (recommended, and what Juanjose asked): no dot; a still ring in
  the busy colour around each working station**, as a failed station
  has a red ring. Its outline and fill stay. The legend's Running shows
  the ringed station. Nothing on the map moves. Drawings `map-ring`,
  `map-ring-page`.
- **B: keep the dot, standing still** 60% of the way along its stretch:
  what Reduce Motion shows today. Against it: a dot that doesn't move
  looks like a station or a mark of something, not like work. Drawing
  `map-still`.
- **C: keep the travelling dot, as today.** Drawing `map-moving` (here
  a third of the way along).

**What removing the dots saves, plainly:** on the run page and in the
Pipeline map tab, spinners turn beside the map (the step list, the
footer, the rows, the tab's bar), so the window draws 60 frames a
second with the dots or without them. Removing only the dots saves
Sandhill about 0.4% of one core (measured in the map's phase 1) and,
by phase 0's finding that the window server's cost follows the frames
drawn, the window server little (inferred, not yet measured).
With every mark still as well (Q1292), the whole page draws about once
a second. The check (Q1296) measures both on the page and in the tab.

## 7. Reduce Motion

**Its path can be reused, and is most of the work.** With Reduce Motion
(or the check aid's `reduce-motion on`) today:
- `look::motion::spinner` returns its ring without playing the turn (B's
  look);
- `look::motion::travelling_dot` stands still 60% along its stretch
  (the map's B);
- `look::motion::time_since` shows the time from the first second;
- the notebook's "Opening…" bar stands still across the pane's top
  (`cells::opening_bar`).

So "still" is already built and drawn on every page; the cost check uses
it to measure the still marks. The change is to make these loops still
always, whatever Reduce Motion says, and to draw the mark chosen in
Q1292 in place of the ring. Reduce Motion then changes nothing about
them; it keeps stilling everything else that moves (menus, popups,
cards, notices, the steps unfolding).

## 8. The notebook's "Opening…" bar

A third of the pane's width slides along its top, 20 steps a second,
for up to a minute while a document opens: the one other loop. With
every running mark still, the plan stills it too: its Reduce Motion
look, a thin line across the pane's top beside "Opening…". Then nothing
in Sandhill loops. Approving the plan settles this without a question.

## 9. Settled decisions this changes

If Juanjose picks the recommendations:

- **`docs/decisions/look.md`, Motion:**
  - "Numbers don't count up, nothing loops but a working spinner and the
    metro map's travelling dot, menus the Mac draws itself are left
    alone, and with the Mac's Reduce Motion on everything lands at once"
    becomes "nothing loops", the rest unchanged.
  - The metro map's dot paragraph (Q1092, Q1154) is replaced: a working
    station keeps its busy outline and fill and has a still ring in the
    busy colour around it, as a failed one has a red ring; no dot.
  - The working spinner paragraph (Q925–Q927) becomes "the running
    mark": a circle half filled in the busy colour, 12 points (9 in the
    Console's prompt mark), never moving; any time beside it shows from
    1 second and counts each second, every time on screen on one clock;
    it stands wherever something is working now, as the spinner did; the
    Kernels list keeps its still dot.
  - The failsafe paragraph is unchanged.
- **`docs/decisions/window.md`:** "the working spinner" in the Guide's
  running step and footer (around line 457) becomes "the running mark";
  "after 3 seconds, the time so far" becomes "from 1 second"; the metro
  map's "a working station has the busy outline and a dot travelling
  into it" (around line 650) becomes "…and a still ring in the busy
  colour around it".
- **`docs/decisions/editor-and-kernels.md`:** the Console's "the working
  spinner stands in the prompt mark's place and, after 3 seconds,
  'running 48s'…" becomes "the running mark… from 1 second"; the Console
  tab "carries the running mark and the time"; the Signal tab's "the
  working spinner turns beside the place after a third of a second"
  becomes "the running mark shows beside the place after a third of a
  second, with the time after 3 seconds".
- "took" for runs of 3 seconds or more (Q932) stays.

## 10. How it would be built (after Juanjose's answers)

- **`look::motion`**: `spinner(size)` keeps its name and its 20 callers
  but draws the chosen mark (`running_mark_svg`, replacing
  `spinner_svg`) and never plays a motion; `spin`, `turn_at` and the
  marks' share of the one clock go. `travelling_dot`, `trip_frames`,
  `dot_phase` and `DOT_*` go.
- **One clock for the times**: `time_since` subscribes to one shared
  one-second tick (one timer for the app, aligned to the wall clock's
  seconds) instead of a timer each; the notebook cells' and Quarto's
  clocks (`cells.rs:641`, `quarto_page/results.rs:240`), the agent's
  (`agents/view.rs:1239`) and the Jobs list's move onto it too. Shown
  from 1 second, whatever Reduce Motion says. `TIME_AFTER_MS` is split
  in two: the running time's 1 second, and "took"'s 3 seconds, which
  `shows_took` keeps (Q932).
- **The short waits** get the time after 3 seconds: the Signal tab's
  waiting and saving, Reading what to copy, Explore a Table's working
  lines.
- **The metro map** (`quick/guided/reads/metro.rs`): `dots()` and its
  layer go from the page, the tab and the quick count's small map; a
  working station gets its ring in `draw`; the legend's Running mark
  shows it, and the tab's legend line "the fill is the share of samples
  done; a dot travels in" ends "…; a ring around it" instead.
- **The "Opening…" bar** (`cells.rs`): its still line always.
- **Tests**: the time rule (1 second, the one clock: a property test, as
  for the old rule), the running mark's SVG, the map's ring for a
  working station (drawn without a window, as the map's tests are), and
  that no view in the made-up running pages plays a looping motion.
- **Measured again after building**, unlocked, with the same script: the
  Guide, the run page and the tab should then draw about once a second.
  Done on 2026-12-13 in the evening (section 2): none of them draws a
  frame; the Guide's time changes once a second, and the made-up run
  page's and tab's times, in minutes, not at all.

## 11. Questions for Juanjose

On the Live page, in Chinese, with the drawings:

- **Q1292. Which still mark for "running"?** A (recommended): a
  half-filled circle; B: the spinner standing still; C: an hourglass;
  D: a filled dot.
- **Q1293. How do running, waiting, done and failed stay apart?** A
  (recommended): a shape and a colour each, as today with the still mark;
  B: one dot in four colours; C: as A with a busy line and busy words on
  the running row.
- **Q1294. The running time?** A (recommended): from 1 second, ticking
  each second on one clock; B: from 3 seconds, as now; C: only at the
  end.
- **Q1295. The metro map's travelling dots: remove them?** A
  (recommended): no dot, a still busy ring around each working station;
  B: the dot standing still; C: keep the travelling dot.
- **Q1296. When may the 15-minute check run, with the screen unlocked?**
  A (recommended): a time Juanjose names, away from the Mac with the
  screen unlocked (lunch, a meeting); the display kept awake by the
  script, the window in front on the U28H75x, closed after. B: while he
  works, in a corner of the U28H75x (his own windows over it would spoil
  the window server's numbers). C: skip it, decide on phase 0's numbers,
  and measure only after building.

## Drawings

In `docs/design/ui/static-running-mark/`, each as `-light.png` and
`-dark.png`, at Interface size 14 and code size 14, Glass off, made by
`build.py` (`/usr/bin/python3 -I build.py --png`, with a headless
Chromium named in `CHROME` and a fresh `PROFILES` folder):

- `marks`: every candidate at 12 and 9 points beside the other states.
- `mark-half`, `mark-quarter`, `mark-hourglass`, `mark-dot`: Q1292's
  options in the step list, a notebook cell, the quick count's rows, the
  Guide's footer and the minimized Console.
- `places`: A in the other places: the Console tab while the Terminal is
  in front, a counting page's footer, the Pipeline map tab's bar, the
  full pipeline's rows and the Jobs list.
- `colour-shape`, `colour-only`, `colour-edge`: Q1293's options.
- `time-1s`, `time-3s`, `time-end`: Q1294's options, the minimized
  Console at 0.5 seconds, 2 seconds, 48 seconds and after the end.
- `map-ring`, `map-still`, `map-moving`: Q1295's options, the map around
  STAR and Salmon at the run page's scale; `map-ring-page`: A on the
  whole map, 1,100 points wide, with its legend.
- `today-page-dark.jpg`: not a drawing but the test copy's own picture
  of today's run page (the check aid's `shot-views`, made-up data, Dark,
  the window 1650 points wide with the right column hidden): the
  spinners in the step list, the rows and the footer, and the dots on
  the map.

The map is drawn from the app's own map file
(`crates/daemon/assets/quick/metro/nf-core-rnaseq.json`) as
`quick/guided/reads/metro.rs` draws it, with the made-up run of the
check aid's `quick guided-pipeline running`. The other mockups reuse the
style sheet and icons of `docs/design/ui/running-indicator/drawings.html`.
The half-filled circle is drawn for Sandhill in Lucide's stroke; the
hourglass is Lucide's own at the revision the icon pipeline pins
(`docs/design/ui/icons/vendor/libraries.json`), drawn here only; it would
be pinned through the pipeline if chosen.
