# Showing that something is running: the Guide and the Console

A plan, with drawings, for showing that the Guide or the Console is at
work and not stuck. Drawn on 2026-12-07. **Approved by Juanjose on
2026-12-07 (Q925–Q927); built 2026-12-07** (see "As built"). Its questions were on the Live
page `docs/design/ui/running-indicator/running-indicator-page.html`, in
Chinese, light and dark. The drawings are in the same folder, each as
`-light.png` and `-dark.png`, made from `drawings.html` there. The data
in them is made up: a human bulk RNA-seq analysis of lung fibroblasts,
control and TGF-β, four samples each. The decisions are written, dated,
in `docs/decisions/window.md`, `editor-and-kernels.md` and `look.md`.

## Juanjose's answers (2026-12-07)

Every recommended answer:
- **Q925: A + C.** The running step's spinner and "Running · 1m 12s" in
  the step list, the reads and images steps included; the footer with
  the spinner, the time so far, "last time" and Stop.
- **Q926: A + B.** The spinner in the prompt's place, "running 48s" after
  3 seconds and "took 1m 56s" at the end; the spinner and the time on
  the Console tab while the Terminal or Jobs is in front.
- **Q927: C.** Thin bars in the Guide's counted phases, and a bar of the
  samples done on the counting pages, replacing their "no bar".

Approving the plan also settles what it proposed without a question: the
fix in every option (no warning triangle on a running step), the
spinner's look and its one clock, the spinner before a notebook cell's
or chunk's "running 12s", the Kernels list keeping its still dot, and
the build items below.

## What Juanjose asked (2026-12-07)

> 向导分析在那里如何添加进度条或者运行动画，让用户知道正在运行而不是卡住了

Where and how to add a progress bar or a running animation in the Guide,
so people know it is running and not stuck.

> console里面输入命令时也可以加入动画

The Console could also show an animation while a typed command runs.

## What Sandhill shows today

Found by reading the code; the app was not run.

### The Guide's R and Python steps

- **Running looks like a problem.** While a step runs, the footer shows
  its busy line ("Finding changed genes…", "Checking the samples…",
  "Starting R…", "Waiting for R.", "Drawing the plot...") in the slot
  for problems, so it gets the warning triangle in the warning colour,
  the mark of a failed check (`footer_state` in
  `app/src/quick/guided/view.rs`: the busy line is one of its problem
  lines, and every problem is drawn with `warning` and `p.warn`).
  Nothing moves. Change…, Run Again and Continue are greyed, and there
  is no Stop.
- **Python steps show the script's latest line** ("Choosing a
  resolution: 9 of 14 tried…") in place of the busy line: any printed
  line with "…" (`guided_progress` in
  `app/src/quick/single_cell/python/run.rs`, `progress_line` in
  `python/mod.rs`). R steps keep one fixed line from start to end.
- **The step list doesn't change.** Another step can be opened while
  one runs (`guided_open` has no busy check), and then nothing says
  which step is running.
- **The end is a notice** in the corner for five seconds: "Find changed
  genes finished in 112 s" (`guided_run` in
  `app/src/quick/guided/run.rs`). It doesn't use the settled duration
  format ("1m 52s"), and the time isn't kept, so the next run can't say
  how long the last one took.
- **A step is a list of requests**, sent one after another to the
  daemon. Each is a visible run in the Guide's R or Python session, with
  "Sandhill" as its source, and each has a 10-minute limit
  (`RUN_TIMEOUT` in `crates/daemon/src/server/quick_calls.rs`). Past it
  the step stops with "This took too long; the R session may still be
  busy".

### The reads pages and the immunofluorescence Guide

These already have a running footer: a still busy dot, a line in the
settled time format ("Sample 5 of 12 · counting · 1h 12m so far · about
38m 20s left", or "… · 2m 10s so far"), Show Log, and Stop asked in the
footer's row (`top_line` in `app/src/quick/guided/reads/words.rs`,
`running_footer` in `app/src/quick/guided/images/view/mod.rs`). Their
step list names the sample being counted. Counting has words and a row
per sample, with "no bar" (`docs/decisions/window.md`). That stood
because Q221 was left unanswered, so the drawn answer was kept.

### The Console

- While code runs, a still busy dot (7 points, the busy colour) stands
  in the prompt mark's place (`marks_column` in
  `app/src/panes/bottom/console.rs`; Juanjose, 2026-12-03,
  `docs/decisions/editor-and-kernels.md`). Typing ahead works and Enter
  queues. There is no time while it runs and nothing at the end.
- The minimized Console, the guided layout's default, shows its tab bar
  and the prompt line, so the dot shows there too. That includes while a
  Guide step runs, since the Guide's code runs in that session.
- The kernel picker's dot in the Console's header is green for a live
  session and turns the busy colour only while the session starts. The
  Console tab has no mark.
- The device menu's Kernels list puts a 6-point busy dot after a busy
  kernel's name, read every 5 seconds while the menu is open
  (`app/src/panes/kernels/mod.rs`).
- The daemon records when each run started and finished (`SessionRun`'s
  `started_ms` and `finished_ms`), but the Console keeps only whether a
  run is still pending.

### Notebook cells and Quarto chunks

Their run line already says "waiting", then "running 12s" in the busy
colour, counting each second. At the end it says "took 1m 56s", or
"failed after 12s" in red. The cell's edge takes the busy colour while
it runs (`status_text` in `app/src/cells.rs`;
`app/src/quarto_page/results.rs`).

### Motion

`docs/decisions/look.md` (Motion, 2026-11-26) allows one loop, "a
working spinner", and with the Mac's Reduce Motion on "everything lands
at once". No spinner exists yet: "working now" is a still busy dot
everywhere.

An aside: the notebook's "Opening…" bar (`opening` in
`app/src/cells.rs`, 2026-11-11) loops along the pane's top for up to a
minute and doesn't check Reduce Motion. It is older than the motion
rule.

## The spinner

- **The ring.** 12 points across (the small icon size): the ring at 25%
  of the busy colour, a quarter of it in the full busy colour, turning
  once a second at an even speed. In the Console's prompt mark it is 9
  points across.
- **One clock.** Every spinner on screen turns on the same clock, so
  several move together and read as one signal.
- **Reduce Motion.** The spinner stands still, and any time beside it
  shows from the first second.
- **One look for running.** It also replaces the still busy dot in the
  running footers the reads and images pages already have, so "running"
  looks the same everywhere.
- **Where it isn't used.** The Kernels list keeps its still dot: it reads
  every 5 seconds, so a turning mark would look fresher than it is.

## The fix in every option

The footer's busy line stops using the warning triangle. It gets the
busy mark (the spinner, or with option C off, today's still busy dot),
and the warning triangle stays for problems. This covers "Starting R…",
"Waiting for R.", "Drawing the plot..." and the Python progress lines
too.

Drawing: `guide-fix`.

## Q925: the Guide, which places (A + C chosen)

- **A (recommended, chosen): the step list.** The running step's mark turns, and
  its line says "Running · 1m 12s". It follows the step that runs (the
  Guide's `running` record), not "busy": a plot drawn again, gene
  symbols added or the workbook saved belong to no step and don't show
  there. It also follows the steps with their own running state, which
  don't use that record: Count the reads, the full pipeline, Find the
  peaks and the images steps. Those run longest, for hours, and their
  line in the list already names the sample being counted. It is the
  only sign of which step runs while another is open. Alone it has no
  Stop. Drawing: `guide-a-rail`.
- **B: a line under the step's title.** The spinner, "Running · 1m 12s"
  and Stop. The last run's results are dimmed, with "The last run's
  results, until this run replaces them." Against it: it repeats the
  footer, and dimming makes results that are still right harder to read
  while you wait. Drawing: `guide-b-title`.
- **C (recommended, chosen): the footer.**
  - The spinner, then "Finding changed genes… · 1m 12s so far". For a
    step that ran before, "· last time 1m 52s" follows in grey.
  - The time appears after 3 seconds and counts each second, in
    fixed-width digits and the settled format. Python's progress lines
    keep their place, with the time after them.
  - Stop shows while a step runs, asked in the footer's row ("Stop
    finding changed genes? It will need to run again.", Cancel, then the
    red Stop), as the reads and images pages do. "Stopping…" shows until
    R or Python answers.
  - Then "Stopped after 1m 12s. Run it again to continue.", with the
    step out of date.
  - Work that belongs to no step gets the spinner and the time, but no
    Stop.

  Drawing: `guide-c-footer`.

**A + C together** (drawings `guide-1512`, `guide-1512-hidden`,
`guide-2560`): while a Guide step runs, up to three spinners turn at once
(the step list, the footer, and the minimized Console's prompt), all on
one clock. The Console shows no time for the Guide's own runs (source
"Sandhill"), since the footer has it.

**Stop: what is known and what to check when building.**

- Known from the code:
  - The Console's Interrupt sends `Call::Interrupt` to a session.
  - A step's requests run in the Guide's session.
  - Today a request that ends in an error ends the step with that error.
- To check when building:
  - An interrupted run comes back as an error, so it has to be told
    apart and shown as "Stopped".
  - R's compiled code may not stop at once, hence "Stopping…".
  - Files the step wrote before the stop, such as its figures in
    `results/figures/`, may already be new. So the step is marked out of
    date, and the Guide never says the last results were kept.

**The 10-minute limit stays.** With a timer, people will see it reach
10m before the error. Raising the limit is a separate question.

## Q926: the Console (A + B chosen)

- **A (recommended, chosen): at the prompt.**
  - The spinner stands in the prompt mark's place, instead of today's
    still dot.
  - After 3 seconds, "running 48s" appears at the right end of the
    prompt line in the busy colour, counting.
  - When the run ends, the mark comes back and the right end says "took
    1m 56s" in grey until you type. The run's first line in the
    transcript keeps "· took 1m 56s" after its source. A failure says
    "failed after 12s" in red.
  - This shows minimized too, where only the prompt line is left. It
    changes the settled "the busy dot stands in the prompt's place"
    (2026-12-03).

  Drawing: `console-a` (open and running; minimized and running;
  minimized and finished).
- **B (recommended, chosen): on the Console tab.** The spinner goes before
  "Console" and the time after it, so they show while the Terminal or
  Jobs is in front. With A, the tab shows them only then, so two
  spinners never sit together. It matters only with the panel open: the
  minimized panel always shows the Console tab's prompt. Drawing:
  `console-b`.
- **C: a line under the running code**, as in a notebook cell: the
  spinner, "running 48s" and Interrupt. At the end, "took 1m 56s" stays
  under the output. The prompt keeps today's dot. Nothing of it shows
  minimized. Drawing: `console-c`.

**When the time shows:** after 3 seconds, since most commands finish in
under one, and from the first second with Reduce Motion on. These are
recommended defaults, which Juanjose can change in his note.

**A note on notebooks and Quarto chunks:** give them the same spinner
before "running 12s", and let the Console borrow their words ("running",
"took", "failed after"). Then everything running in Sandhill looks the
same.

## Q927: bars where the work can be counted (C chosen)

**The rule.** A bar counts one named phase ("Choosing a resolution: 9 of
14") and goes when that phase ends. It never shows a whole step's
percentage. Find clusters, for example, tries 14 resolutions on the real
data and 14 on shuffled data, then runs Leiden, draws the UMAP, scores
the cell cycle and saves. A bar for the first phase would be full long
before the step ends.

**What can be counted today, with no script change:**

- Pathways in the bulk Guides: one pair of requests per comparison
  (load, then enrich), so the app counts them itself.
- Find clusters' resolution search (Python), which already prints "N of
  14 tried", once for each phase.
- Figures drawn again after Options… ("Drawing the figures again: 2 of
  5…").
- Counting reads, by sample.
- Downloads, by size.

**Countable with a script change:**

- Reading each sample. The single-cell R Guide reads every sample in one
  request (`QuickRequest::ScRead`). The Python Quality check prints each
  sample's name, but not "of N".
- Finding doublets in each sample (Python).

**Not countable:** Find changed genes (DESeq2's fit), Normalise, Marker
genes and the Report. These show the time so far and "last time".

**What the scripts would send.** One line on standard output for each
unit done, such as `SANDHILL_QUICK_PROGRESS 9 14 Choosing a resolution`.
The `SANDHILL_QUICK_` prefix is already kept out of the progress line.
The app would follow R's printed lines too, not only Python's.

**"Last time"** needs a new field in the step's record: how long its last
finished run took. First runs and analyses saved before it show nothing.

**The choices**, which exclude each other because each adds to the one
before:

- **A: words only**, as the counting pages are today. Drawing: `bars-a`.
- **B: a bar in the Guide's counted phases.** It is 4 points high in the
  accent, like the compress and extract card's bar, between the phase's
  name and its count. The counting pages keep words only. Drawing:
  `bars-b`.
- **C (recommended, chosen): B, and the counting pages too**, counted by samples
  done, under the top line. This replaces their settled "no bar". The
  longest waits (hours) are there, and counting by sample is honest.
  Drawing: `bars-c`.

## What I recommended (all chosen)

**Q925: A + C.**

- The footer is always in view, and Stop belongs with the step's state.
- The step list is the only place that shows which step runs while
  another is open.
- B repeats C and dims results that are still right.

**Q926: A + B.**

- The prompt is where Juanjose looks after typing, and it shows
  minimized.
- The tab covers the Terminal or Jobs in front.
- C is lost when the Console is minimized.

**Q927: C.**

- Juanjose asked for a progress bar by name.
- Each bar counts one phase in equal units (comparisons, tries,
  samples), so it stays honest.
- The counting pages hold the longest waits.

## Settled decisions this changes

Each is now written, dated 2026-12-07, in its file:

- `docs/decisions/editor-and-kernels.md`: "While code runs, the busy dot
  stands in the prompt's place" (2026-12-03) is replaced by the spinner,
  the time at the line's end, "took" at the end and the Console tab's
  spinner (Q926 A + B).
- `docs/decisions/window.md`:
  - The Guide's footer ("the open step on the right with a bar at its
    bottom (its state, Change…, Continue)") gains Stop while a step
    runs, and a new paragraph after the figures says what a running step
    shows (Q925 A + C, with the phase bars of Q927).
  - The quick count's "a row per sample, with no bar" (left by Q221's
    unanswered question) and the full pipeline's "no bar" both become a
    bar of the samples done (Q927 C).
- `docs/decisions/look.md`, Motion: no rule changes, since the spinner
  is the one loop it allows. Its look, its one clock, Reduce Motion and
  where it replaces the still dot are written after that rule.

## How it will be built

- **The spinner** in `app/src/look.rs`: one helper, its size by role, on
  a shared clock, and still under Reduce Motion (`look::motion`).
- **Three fixes that come with it:**
  1. **No warning triangle on a running step.** `footer_state` treats the
     busy line (a step, Starting R…, Waiting for R., a Python progress
     line) as running, not as a problem. The triangle stays for problems.
  2. **The end notice in the settled format:** "Find changed genes
     finished in 1m 52s" through `crate::units::duration`, not "112 s".
  3. **The notebook's "Opening…" bar follows Reduce Motion**, the settled
     motion rule. With Reduce Motion on, its thin line stands still across
     the pane's top while "Opening…" shows, and nothing slides.
- **The Guide**:
  - The footer shows the spinner, the time, "last time" and Stop, which
    asks in its row and sends `Call::Interrupt` to the Guide's session.
    An interrupted run is told apart from a failed one and shown as
    "Stopped".
  - `step_row` draws the running step from the `running` record, and
    the reads and images steps from their own running state.
  - The reads and images pages' running footers (`running_footer`,
    `Mark::Busy`, and the reads footers) take the spinner in place of
    the still dot.
  - The step's record (`crates/proto/src/guided.rs`) keeps its last run
    time.
- **Progress lines**: the scripts print `SANDHILL_QUICK_PROGRESS` lines,
  and the app reads them from R and Python alike. The new line reader
  gets a property test, as CLAUDE.md's rule for parsers asks.
- **The Console**: `Run` keeps `started_ms` and `finished_ms`. The
  prompt mark becomes the spinner, the prompt line gets its time and
  "took", and the Console tab gets its spinner.
- **Notebook cells and Quarto chunks**: the spinner before "running".
- **Bars**: one helper, the compress card's bar. It is used in the
  Guide's footer for counted phases, and under the top line of every
  counting page that counts samples: Count the reads (the quick count
  and the full pipeline), the single-cell count and Find the peaks.
- **Tests**: the footer's state while running, stopping and stopped;
  the time's format; the progress line reader.
- **Checks on screen**, once built and only if Juanjose asks: with human
  data only. A bulk RNA-seq Find changed genes and a Python Find
  clusters, at 1512 and 2560, light and dark, with Reduce Motion on and
  off.

## Drawings

In `docs/design/ui/running-indicator/`, each as `-light.png` and
`-dark.png`, at Interface size 14 and code size 14, Glass off:

- `today`: the Guide while Find changed genes runs again, today, at 1512
  with the AI shown (middle column 1058 points).
- `guide-1512`, `guide-1512-hidden`, `guide-2560`: A + C together at
  1512 with the AI shown (1058), with it hidden (1512), and at 2560 with
  the AI shown (1792).

Every Guide drawing has the right column at 30% from the step's title
and figures up to 560 points, as built on 2026-12-07
(`docs/design/done/guide-side-columns-plan.md`).
- `guide-fix`: the footer with the busy mark instead of the warning
  triangle.
- `guide-a-rail`, `guide-b-title`, `guide-c-footer`: Q925's three
  places. The footer drawing shows a step running, Stop asked, stopping,
  stopped, and R starting.
- `console-a`, `console-b`, `console-c`: Q926's three ways.
- `bars-a`, `bars-b`, `bars-c`: Q927's three choices.

`drawings.html` is their source. Open it with `#guide-1512-light` (or any
drawing's name and `-light` or `-dark`) to see one drawing alone. The
Live page draws the same mockups, with spinners that turn.

## As built (2026-12-07)

- **The spinner** is `look::motion::spinner(size)`: an SVG ring
  (`spinner_svg`, the busy colour at 25% with a quarter in full) turned
  by a linear, endless Rotate motion that starts at `turn_at(now)` on one
  process-wide clock, so every spinner shows the same angle; with Reduce
  Motion it isn't played and stands still. Its sizes are roles:
  `look::icon_small` (12) and the new `look::icon_prompt` (the code size
  − 5, 9 at 14) in the Console's prompt mark. `look::motion::time_since`
  is the running time beside it: it counts each second in fixed-width
  digits, from 3 seconds (`shows_time`, `running_time`), or at once with
  Reduce Motion. `look::progress_bar` (with `bar_share`) is the compress
  card's thin bar, which the card now uses too.
- **The Guide** (`app/src/quick/guided/running.rs`): `Quick::work` says
  what runs and since when; a step's next run (its figures after its
  tables) keeps the step's start, so the time and the end notice cover
  the whole step. `footer_state` keeps what runs apart from problems: the
  spinner, never the triangle, for a step, Starting R…, Waiting for R.
  and Python's progress lines. The footer shows the time so far, "last
  time" (the new `GuidedStep::last_run_ms` in `crates/proto`, saved when
  a step's own Run finishes, not after its figures are drawn again
  after Change…) and Stop; while something runs it offers nothing
  else, as drawn. Work of no step (a plot drawn again, gene symbols, R
  starting) has the spinner and time, no Stop. With R or Python not set up,
  "Waiting for R." keeps the warning triangle: nothing is starting. The Report step turns in
  the step list while it is written, without Stop (the daemon writes
  it, which an interrupt can't reach). `step_row` turns the running
  step's mark and says "Running · 1m 12s"; the reads, pipeline and images
  jobs keep their own line with the spinner (`rail_run`).
- **Stop** asks in the footer's row (Cancel, then the red Stop; Escape
  is Cancel), sends `Call::Interrupt` to the Guide's session and shows
  "Stopping…". What the code shows (no step was stopped on a real R or
  Python kernel in this work):
  - An interrupted request comes back as a failure, as the plan
    expected: R's run ends with an error, Python's comes back as a
    problem with KeyboardInterrupt's (empty) message, or the reply is
    missing. The app tells them apart by its own Stopping state, not by
    the words, so R and Python take the same path. The next request of
    the step never starts (checked before each), and a step's next run
    (its figures) doesn't start either.
  - The scripts write each table and figure to a temporary file and
    rename it, so no single file is left half written, but a step
    writes several one after another, and a few `.rds` files are saved
    in place. So a stopped step can have some files new and others old.
    It is marked out of date with the steps after it, for every kind of
    analysis, and its page says so: "You stopped this step after 1m 12s,
    before it finished. Some of its files may already be new and others
    not, so run it again before using its results." Nothing says the
    last results were kept. Its footer says "Stopped after 1m 12s. Run
    it again to continue."
  - How long R takes to stop was not measured: no R ran in this work
    (Juanjose's R and its libraries were left alone). R checks for an
    interrupt in its interpreter loop and in many base routines, so most
    steps stop within a moment; compiled code that doesn't check, such
    as DESeq2's model fit, stops only when that call returns. That is
    what "Stopping…" covers. The 10-minute limit stays.
- **The Console** keeps each run's start, end and outcome from the
  daemon's events. The prompt mark is the spinner while code runs
  (`Running::of`: the oldest run going that isn't the Guide's, whose
  runs turn the spinner without a time); "running 48s" shows at the
  line's end from 3 seconds; when it ends, "took 1m 56s" (grey) or
  "failed after 12s" (red) shows there until something is typed, and
  after the run's first line. "took" shows only for a run of 3 seconds
  or more, the same 3 seconds as "running" (`look::motion::shows_took`;
  Juanjose, 2026-12-07, Q932); "failed after" shows for every failed
  run, however short. The Console tab carries the spinner and the time
  while the Terminal or Jobs is in front.
- **Counted phases**: `SANDHILL_QUICK_PROGRESS <done> <total> <name>`
  lines are read from R's and Python's output alike
  (`running::progress_phase`, with a property test); the Python clusters
  search prints them for "Choosing a resolution" and "Checking shuffled
  data". The app counts the bulk Guides' Pathways by comparisons (two or
  more) and the figures drawn again after Options… by figures. A phase's
  bar goes when a line of another phase comes. Not done: the single-cell
  samples read in one request, Python's per-sample quality and doublets
  lines (they need "of N" in the scripts) and downloads by size.
- **Bars on the counting pages**: under the top line, the samples done
  (4 of 12 while sample 5 is counted): the quick count, the full
  pipeline (and so Find the peaks), and the single-cell count.
- **The reads and images pages**: their running footers and lines take
  the spinner in place of the still busy dot (the images' `Mark::Busy`,
  the reads' `busy_line`, the sample rows' Checking and Counting); the
  quick count's running footer had the warning triangle, which now shows
  only when a sample failed meanwhile. The Jobs list's running job turns
  too; the Kernels list and the tree's kernel dots keep their still dot
  (they say a kernel's state, read now and then).
- **Notebook cells and Quarto chunks** show the spinner before "running
  12s" (`cells::spins`, not while waiting). The notebook's "Opening…"
  bar stands still across the pane's top with Reduce Motion
  (`cells::opening_bar`). The end notice says "Find changed genes
  finished in 1m 52s" (`run::finished_notice`).
- **Tests**: the time rule and the one clock (property tests in
  `look::motion`), the bar's share (`look::bar_tests`), the progress
  line reader and the counted phases (`guided::running`), the stopped
  step's words (`guided::stopped`), the footer while running, asked,
  stopping, stopped, failed and for work of no step, and a phase's bar
  (`guided::running_tests`, drawn without a window), the counting page's
  bar and spinner (`reads::tests`), the cells' spinner and Opening… bar,
  and the Console with a real Python kernel (`app/tests/console_running.rs`).
- **Pictures**: the check aid's `quick guided-running` and `quick
  guided-counting` make up the drawings' human bulk RNA-seq Guide (lung
  fibroblasts, control and TGF-β) while Find changed genes runs or the
  quick count counts, so the Guide can be pictured on a Mac without R;
  nothing runs. The Console pictures are of a real Python kernel.
