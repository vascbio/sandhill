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

## Sandhill's own meters

Since phase 0 (2026-12-12) Sandhill keeps its own record:

- sandhilld's `timings` call (`calltime.py SOCKET --show timings`) returns
  where each of the latest Guide and Explore requests' time went:
  `checked`, `set up`, `ran`, `read back`, `recorded`, and the total.
- In the app, the check aid's `timings` command logs those and the
  window's stalls (the engine held for over 50 ms) since it was last
  asked. The stall watch runs only with `SANDHILL_CHECKS` or
  `SANDHILL_METERS` set.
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
