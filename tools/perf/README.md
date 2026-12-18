# Timing scripts

The scripts behind `docs/design/performance-plan.md` (2026-12-11). They
change nothing in Sandhill: they time a release build from outside, in a
throwaway home folder with its own test sandhilld. Human data only.

Build first, into the app's one build folder:

```sh
(cd app && GHOSTTY_VT_FROM_SOURCE=1 cargo build --locked --release)
cargo build --locked --release -p sandhill-daemon --target-dir app/target
```

Don't build `sandhill-cli` into the same folder: its program is also
called `sandhill` and would replace the app's.

## A throwaway home and its test daemon

```sh
export SANDHILL_TEST_PYTHON="$(git worktree list --porcelain | sed -n '1s/^worktree //p')/tests/.venv/bin/python"
eval "$(sh tools/perf/testhome.sh "$S" "$PWD/app/target/release")"   # S: a new scratch folder
export SANDHILL_TEST_DEFAULT_KERNEL=1                                 # offer the test Python kernel
"$S/.app-sandhilld" --state-dir "$S/state" serve &                    # note its pid; stop it by pid
```

For an R kernel, put a `kernel.json` that starts the system's Ark in
`$S/home/Library/Jupyter/kernels/ark/`. Kernels outlive the daemon: stop
them by pid too when done.

## The scripts

Run the Python ones with `/usr/bin/python3 -I` (never a personal Python).

- `launchtime.swift`: starts a program and prints the milliseconds to its
  first window (`swiftc -O launchtime.swift -o launchtime`).
- `attachtap.py`: stands in for sandhilld (`SANDHILL_DAEMON`) and records
  every message between the app and the daemon with its time, size and
  how long its answer took.
- `calltime.py SOCKET METHOD [PARAMS]`: times one call, repeated.
- `kernels.py SOCKET CWD KERNEL...`: kernel starts, a trivial run, and
  printing 1,000 to 100,000 lines.
- `bulk_steps.py`: the Bulk RNA-seq steps' requests (load, quality, the
  figures, DESeq2) on a count table and its sample sheet.
- `single_cell_steps.py`: the single-cell Guide's reading, Quality check
  and Clusters on Cell Ranger matrices.
- `single_cell_report.py`: the single-cell Guide's report. It runs the
  whole Guide on Cell Ranger matrices as the app does (with a sample
  sheet of two conditions, also Compare conditions and Pathways), keeps
  the record the app keeps, writes the report and makes its HTML page as
  many times as asked. Making the page needs Quarto. It also says
  whether making the page changed any file under `results/`, and how
  many of the saved figures are in the page as the very same bytes.
- `report_same.py BEFORE.html AFTER.html`: whether two report pages hold
  the same words, numbers and tables, leaving out the folded code, the
  note near the top and the names under the figures.
- `compare_clustered.R A.rds B.rds`: two clustered single-cell objects
  compared stage by stage (layers, variable genes, each reduction, the
  graphs, the clusters), and the matrix library this R finds first. It
  found why a second run of Clusters differed from the Guide's.
- `tables.py`: the data explorer's reads (written for the airway table:
  its row counts are in the script).
- `quality_gate.py`: the Quality check's gate. It runs the check as it
  was (`options(sandhill.quality.as_it_is = TRUE)`) and as it is, on the
  same matrices, catches scop's whole per-cell table each time, and
  compares the two with `identical`. Meanwhile it opens a new connection
  every two seconds, which is the lock's gate.
- `floor_gate.py`: the request floor's gate: the sample sheet's request
  60 times, with the daemon's own record of each stage.
- `daemonclient.py`: the small client the others share.
- `server_run.py`: phase 2's pipeline runs. It makes a throwaway home in
  a test folder on a Linux server (the pinned tools, the tools' images
  and the reference sources copied from the Sandhill already there, which
  is only read), makes a Bulk ATAC-seq analysis from a folder of reads
  through a test sandhilld, as the Guide does, prints the review and
  starts it. `--work` is Change…'s work folder, `--cores` its Cores to
  use. The server's ssh name comes from `SANDHILL_PERF_HOST`.
- `pipeline_trace.py TRACE [TRACE...]`: where a pipeline run's time went,
  from Nextflow's own trace: each kind of step, how many ran at once,
  what they asked for and used, what they read and wrote. Several traces
  are set side by side.
- `adding_up.R QUICK_R QUANT_SF ANNOTATION OUT [RUNS]`: the quick
  count's adding up (transcripts to genes) by itself, on one Salmon
  result, with the SHA-256 of its three tables, so two copies of
  `quick.R` can be timed and compared.

- `long_outputs.py APP PROJECT [R_KERNEL]`: phase 3's long outputs in
  the app. A notebook's cells print 1,000, 10,000 and 39,377 lines and
  the Console 20,000 from R; for each, the window's longest hold in the
  two seconds after (from the app's own meter) and the memory the app
  gained. Then the notebook is opened again with the outputs saved in
  it. Each run needs a new throwaway home: the test daemon remembers a
  cell's outputs, and a cell that prints the same text again lays
  nothing out.
- `python_floor.py SOCKET KERNEL PARENT MATRIX`: the Python Guide's
  request floor: a Python single-cell analysis's sample sheet asked for
  60 times, with the daemon's record of each stage (`set up` is where
  the Guide's Python code was sent with every request).
- `project_open.py LAUNCHTIME APP PROJECT [RUNS]`: a project opening at
  launch, with `attachtap.py` between the app and the daemon: from the
  program's start, the window on screen, the app's first message, the
  folder's list answered and the last answer to the requests of its
  first second.
- `running_marks.sh FOLDER [quick|locked]`: what the moving "working
  now" marks cost against still ones
  (`docs/design/static-running-mark-plan.md`): the working spinner and
  the metro map's dots on the check aid's made-up Guide, run page and
  Pipeline map tab, each as today, without the dots
  (`running_marks_no_dots.json`, the same made-up run with no station
  working) and all still (`reduce-motion on`), the pairs with and
  without the dots read twice, alternately; Sandhill's CPU and the
  window server's from `ps`, the frames shown from nsh's monitor, a
  picture of the window by its id, and each state's average. Each of its
  two runs makes a new throwaway home and test daemon of its own. About
  15 minutes with the screen unlocked; it refuses a locked screen, where
  `locked` only tries the steps (nothing is drawn then). Since the still
  marks were built (2026-12-13) nothing moves in today's build, so run
  it once on a build from before them and once after, `APP_BIN` naming
  each app's program. Run that way on 2026-12-13 in the evening, about
  16 minutes a build: the numbers are in the plan's section 2.
- `ai_pane_marks.sh FOLDER [quick]`: what the AI pane after KokonutUI
  costs (`docs/design/ai-pane-kokonut-plan.md`, section 16): the tests'
  Codex stand-in's turn with its to-do list and a failed command, its
  work open and nothing happening, then a reply streaming in, in Light
  and in Dark; Sandhill's CPU and the window server's from `ps`, the
  frames shown from nsh's monitor and a picture of the window by its id,
  as `running_marks.sh`. Run it once with `APP_BIN` naming a build from
  before the change and once after, both with the same `DAEMON_BIN`.
  About 7 minutes a build with the screen unlocked; it refuses a locked
  screen, and `try` only tries the steps (the window never in front, so
  the Mac can be in use; nothing measured). No real agent: the app's PATH
  holds only the stand-in. Not run: Juanjose chose to skip the timing
  (Q1481, 2026-12-18).

## Sandhill's own meters

Since phase 0 (2026-12-12) Sandhill keeps its own record:

- sandhilld's `timings` call (`calltime.py SOCKET --show timings`) returns
  where each of the latest Guide and Explore requests' time went:
  `checked`, `set up`, `ran`, `read back`, `recorded`, and the total.
- In the app, the check aid's `timings` command logs those and the
  window's stalls (the engine held for over 50 ms) since it was last
  asked, with the longest hold of any length (phase 3's gates are 30 ms).
  The stall watch runs only with `SANDHILL_CHECKS` or `SANDHILL_METERS`
  set. The meter also picks up late wakes while the engine is idle.
  On 2026-12-14 the traced delays came from nsh's message receiver
  yielding to macOS. Read a step's holds soon after it.
- The check aid's `selected` logs what Copy would take now (its length,
  its lines, a sum, its first and last lines) through a pasteboard of its
  own, never the clipboard; `select-all` is the Edit menu's Select All
  and `mouse-click X Y N` presses N times in a row at one place.
- Each pipeline run's Nextflow trace now also has `%cpu`, `rchar`,
  `wchar`, `read_bytes` and `write_bytes` for every step.

In the app, drive the window with the check aid (`SANDHILL_CHECKS`, see
`app/src/checks.rs`) and add `NSH_FPS=hidden` for nsh's own record of
frames and of the engine's work. With the Mac's screen locked macOS
draws about 17 frames a second whatever the app does, so frame rates
mean nothing then; the engine's times still do.

## Data used on 2026-12-11

- GSE52778 (airway): NCBI's count table for the series from GEO, cut to
  the eight untreated and dexamethasone samples.
- 10x's PBMC3k and Kang 2018 (GSE96583) as Cell Ranger matrices.
