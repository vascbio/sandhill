#!/bin/sh
# Tunes Sandhill's look without building again (docs/live-look.md):
#
#   tools/live-look.sh build           makes the program to tune with, and the
#                                      copy of look.rs to change
#   tools/live-look.sh open [FOLDER]   build, then a window of its own on it
#   tools/live-look.sh diff            what your copy changed
#   tools/live-look.sh keep            writes that into app/src/look.rs
#   tools/live-look.sh drop            puts your copy back
#
# All of it is in app/target/live-look, which git leaves alone: `edit/look.rs`
# is the copy, `sandhill` the program. Sandhill itself has none of this.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
source="$root/app/src"
work="$root/app/target/live-look"

# Even empty, it leaves the terminal's library out.
[ -n "${DOCS_RS:-}" ] || unset DOCS_RS

tool() { "$work/live-look" "$@"; }

build() {
  mkdir -p "$work"
  # Optimised: it reads the whole look at every save.
  (cd "$root" && cargo build --quiet --release -p live-look)
  # A program that runs is never written over: macOS would stop it.
  cp "$root/target/release/live-look" "$work/live-look.new"
  mv "$work/live-look.new" "$work/live-look"
  tool prepare "$source" "$work"
  (cd "$root/app" && cargo build --features live-look --bin sandhill)
  # Moved, so that `app/target/debug/sandhill` is never this one.
  mv "$root/app/target/debug/sandhill" "$work/sandhill"
  echo "Change the numbers in $work/edit/look.rs (and look/) and save."
}

# A home, a daemon and settings of its own. R, its packages and the programs on
# the PATH are still the Mac's: install nothing from that window.
open_window() {
  (cd "$root" && cargo build --quiet -p sandhill-daemon)
  mkdir -p "$work/home" "$work/state"
  folder=${1:-}
  [ -z "$folder" ] || folder=$(cd "$folder" && pwd)
  trap : INT # Ctrl-C ends the window, then goes on here.
  HOME="$work/home" SANDHILL_STATE_DIR="$work/state" \
    SANDHILL_SOCKET="$work/state/sandhilld.sock" \
    SANDHILL_DAEMON="$root/target/debug/sandhilld" \
    "$work/sandhill" ${folder:+"$folder"} || true
  # Its daemon outlives it, as Sandhill's does. Ended here, unless R, Python or
  # a terminal was left running in it: the next `open` finds them again.
  for daemon in $(pgrep -f "sandhilld --state-dir $work/state"); do
    if pgrep -P "$daemon" >/dev/null; then
      echo "Something still runs in this window's daemon (process $daemon)."
    else
      kill "$daemon"
    fi
  done
}

case "${1:-}" in
build) build ;;
open)
  build
  open_window "${2:-}"
  ;;
diff) tool diff "$source" "$work" ;;
keep) tool keep "$source" "$work" ;;
drop) tool drop "$work" ;;
*)
  sed -n '2,14s/^# \{0,1\}//p' "$0"
  exit 1
  ;;
esac
