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
- `tables.py`: the data explorer's reads (written for the airway table:
  its row counts are in the script).
- `daemonclient.py`: the small client the others share.

In the app, drive the window with the check aid (`SANDHILL_CHECKS`, see
`app/src/checks.rs`) and add `NSH_FPS=hidden` for nsh's own record of
frames and of the engine's work. With the Mac's screen locked macOS
draws about 17 frames a second whatever the app does, so frame rates
mean nothing then; the engine's times still do.

## Data used on 2026-12-11

- GSE52778 (airway): NCBI's count table for the series from GEO, cut to
  the eight untreated and dexamethasone samples.
- 10x's PBMC3k and Kang 2018 (GSE96583) as Cell Ranger matrices.
