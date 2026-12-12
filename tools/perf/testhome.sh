#!/bin/sh
# Makes a throwaway home for a test copy of Sandhill and prints the
# environment to start it with. Nothing of the real home is read or written.
#
#   eval "$(sh tools/perf/testhome.sh S BUILD)"
#
# S is a new scratch folder (made here); BUILD is the folder holding the
# release `sandhill` and `sandhilld` (app/target/release). The test daemon
# offers no personal Python or R kernels: only the test Python named in
# SANDHILL_TEST_PYTHON (the checkout's tests/.venv, when set before this
# runs) and the system's R.
set -eu
S=$1
BUILD=$2
mkdir -p "$S/home/.sandhill/app" "$S/state" "$S/checks"
# The first-run R and Python setup is put off, as "Not now" does.
[ -f "$S/home/.sandhill/app/gpui.json" ] ||
    printf '{"environmentSetupDeferred":true}\n' > "$S/home/.sandhill/app/gpui.json"
: > "$S/checks/commands"
ln -sf "$BUILD/sandhilld" "$S/.app-sandhilld"
cat <<OUT
export HOME='$S/home'
export SANDHILL_TEST_KERNEL_ROOT='$S'
export SANDHILL_TEST_DEFAULT_KERNEL=0
export SANDHILL_TEST_PYTHON='${SANDHILL_TEST_PYTHON:-}'
export PYTHONDONTWRITEBYTECODE=1
export PYTHONNOUSERSITE=1
export SANDHILL_CHECKS='$S/checks'
export SANDHILL_DAEMON='$S/.app-sandhilld'
export SANDHILL_SOCKET='$S/state/sandhilld.sock'
export SANDHILL_STATE_DIR='$S/state'
export SANDHILL_GLASS=1
OUT
