#!/bin/zsh
# Measures the table of docs/design/performance-plan.md again, in one go,
# on a release build, in a new throwaway home. Human data only.
#
#   zsh tools/perf/run_all.sh SCRATCH
#
# SCRATCH is a new folder for the throwaway home and the records. Set:
#   SANDHILL_TEST_PYTHON  the checkout's test Python (tests/.venv/bin/python)
#   PERF_ARK_KERNEL       a kernel.json that starts the system's Ark
#   PERF_COUNTS, PERF_SAMPLES   a human count table and its sample sheet
#                         (the airway study: GeneID, treatment,
#                         dexamethasone, untreated)
#   PERF_PBMC3K           PBMC3k's Cell Ranger matrix folder
#   PERF_NOTEBOOK_PROJECT (optional) a project folder holding airway.ipynb,
#                         whose cells 2 to 4 print 1,000, 10,000 and all
#                         lines of the count table
# Every daemon and kernel it starts is stopped again by its process id.
# A new project folder is trusted first (the check aid's `trust`), or its
# cells would not run.
set -u
REPO=${0:A:h:h:h}
S=$1
BUILD=$REPO/app/target/release
TOOLS=$REPO/tools/perf
[ -x $BUILD/sandhill ] && [ -x $BUILD/sandhilld ] || { echo "build the release app and sandhilld first (tools/perf/README.md)"; exit 2; }
mkdir -p $S
swiftc -O $TOOLS/launchtime.swift -o $S/launchtime 2>/dev/null || { echo "swiftc is needed for launchtime"; exit 2; }
eval "$(sh $TOOLS/testhome.sh $S $BUILD)"
export SANDHILL_TEST_DEFAULT_KERNEL=1
mkdir -p $S/home/Library/Jupyter/kernels/ark
cp $PERF_ARK_KERNEL $S/home/Library/Jupyter/kernels/ark/kernel.json
"$S/.app-sandhilld" --state-dir "$S/state" serve > $S/daemon.log 2>&1 &
DAEMON=$!
/bin/sleep 1.5
SOCK=$S/state/sandhilld.sock
PY=(/usr/bin/python3 -I)

echo "== launch to the Welcome window, 10 times (ms to the window on screen)"
for i in 1 2 3 4 5 6 7 8 9 10; do
  C=$S/welcome-$i; mkdir -p $C; : > $C/commands
  SANDHILL_CHECKS=$C $S/launchtime --quit-after 1200 --watch $C/log $BUILD/sandhill | sed 's/.*onscreen=\([0-9]*\).*/\1/'
done | tr '\n' ' '; echo

echo "== kernels: start, a trivial run, long printing"
mkdir -p $S/proj
$PY $TOOLS/kernels.py $SOCK $S/proj python3 ark

echo "== Bulk RNA-seq steps, 3 rounds"
$PY $TOOLS/bulk_steps.py $SOCK ark $PERF_COUNTS $PERF_SAMPLES GeneID treatment dexamethasone untreated 3

echo "== the data explorer's reads"
$PY $TOOLS/tables.py $SOCK $S/proj $PERF_COUNTS

echo "== the request floor"
$PY $TOOLS/floor_gate.py $SOCK ark $PERF_COUNTS $PERF_SAMPLES

echo "== the single-cell Quality check, as it was and as it is, with a new connection every 2 s"
mkdir -p $S/sc
$PY $TOOLS/quality_gate.py $SOCK ark $S/sc pbmc3k $S/out $PERF_PBMC3K

if [ -n "${PERF_NOTEBOOK_PROJECT:-}" ]; then
  echo "== the notebook's long outputs in the app (the window's stalls, from Sandhill's own meter)"
  cp -R $PERF_NOTEBOOK_PROJECT $S/home/notebook-project
  C=$S/notebook; mkdir -p $C
  printf 'size 1650 962\nwait 2000\ntrust\nwait 2000\nopen airway.ipynb\nwait 3000\nrun 1\nwait 6000\ntimings\nrun 2\nwait 4000\ntimings\nrun 3\nwait 8000\ntimings\nrun 4\nwait 20000\ntimings\nquit\n' > $C/commands
  SANDHILL_CHECKS=$C $S/launchtime --quit-after 60000 --watch $C/log $BUILD/sandhill $S/home/notebook-project > /dev/null
  grep -E 'did: run|timings: .*stall' $C/log
fi

echo "== stopping what was started"
for pid in $(ps -eo pid,command | grep "$S/state/kernels" | grep -v grep | awk '{print $1}'); do kill $pid; done
kill $DAEMON
# The app starts a daemon of its own in the same home when the first has gone.
for pid in $(ps -eo pid,command | grep "$S/state" | grep -v grep | awk '{print $1}'); do kill $pid; done
echo "== done"
