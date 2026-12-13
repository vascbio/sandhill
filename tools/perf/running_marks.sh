#!/bin/sh
# What Sandhill's moving "working now" marks cost against still ones
# (docs/design/static-running-mark-plan.md): the working spinner and the
# metro map's travelling dots, each as today, then the same page with
# everything still and the running time ticking once a second (the check
# aid's `reduce-motion on`, which is how a still mark would draw), and the
# run page and the Pipeline map tab without their dots alone. The same
# way as the metro map's phase 0 (`docs/design/metro-map-plan.md`): the
# app's CPU and the window server's, as a share of one core, from `ps`;
# frames shown a second from nsh's own monitor in a second run; and two
# pictures of the window a quarter second apart, by its window id.
#
# Nothing here changes Sandhill: the pages are the check aid's made-up
# human Bulk RNA-seq analysis (lung fibroblasts, control and TGF-β;
# nothing runs). Everything runs in FOLDER's own home with its own test
# daemon; nothing of ~/.sandhill, an installed Sandhill or its sandhilld is
# read or used. Build first, as tools/perf/README.md says (the app and the
# daemon in app/target/release).
#
# Usage: tools/perf/running_marks.sh FOLDER          the check (the screen
#                                                    unlocked; about 12 minutes)
#        tools/perf/running_marks.sh FOLDER quick    15-second readings
#        tools/perf/running_marks.sh FOLDER locked   on a locked screen: only
#                                                    the app's own numbers and
#                                                    whether each state asks
#                                                    for frames mean anything
# FOLDER must be new. A window shows in front on the main display (the
# U28H75x) for the whole check, Glass off, 1650 x 962 points, in Dark,
# the right column hidden.
set -eu
S="$1"
MODE="${2:-full}"
R=$(cd "$(dirname "$0")/../.." && pwd)
BUILD="$R/app/target/release"
NO_DOTS="$R/tools/perf/running_marks_no_dots.json"
[ -e "$S" ] && { echo "$S exists: give a new folder" >&2; exit 1; }
LOCKED=0
if ioreg -n Root -d1 -a | grep -A1 IOConsoleLocked | grep -q true; then LOCKED=1; fi
if [ $LOCKED = 1 ] && [ "$MODE" != locked ]; then
    echo "the screen is locked: macOS then draws about 17 frames a second whatever the app does, so nothing would be measured; stopping (use 'locked' for a dry run)" >&2
    exit 1
fi
case "$MODE" in
    quick|locked) READ=15 SETTLE=4 FRAMES=6 ;;
    *) READ=45 SETTLE=6 FRAMES=8 ;;
esac

mkdir -p "$S/home/.sandhill/app" "$S/home/fibroblasts" "$S/state" "$S/checks" "$S/pictures"
echo '{"environmentSetupDeferred":true}' > "$S/home/.sandhill/app/gpui.json"
ln -s "$BUILD/sandhilld" "$S/.app-sandhilld"
ENV="PATH=/usr/bin:/bin:/usr/sbin:/sbin HOME=$S/home SANDHILL_TEST_KERNEL_ROOT=$S SANDHILL_TEST_DEFAULT_KERNEL=0 SANDHILL_TEST_PYTHON= PYTHONDONTWRITEBYTECODE=1 PYTHONNOUSERSITE=1"
# The display stays awake for the whole check; it stops by itself.
CAFF=""
if [ "$MODE" != locked ]; then caffeinate -d -t 1200 & CAFF=$!; fi
# shellcheck disable=SC2086
env -i $ENV "$S/.app-sandhilld" --state-dir "$S/state" serve > "$S/daemon.log" 2>&1 &
DAEMON=$!
WS=$(pgrep -x WindowServer | head -1)
APP=""
stop() { # PID: stopped if it is still this check's own app or daemon
    if [ -n "$1" ] && ps -p "$1" -o command= 2>/dev/null | grep -q -e "$S" -e "$BUILD/sandhill"; then kill "$1" 2>/dev/null; fi
    return 0
}
cleanup() { stop "$APP"; stop "$DAEMON"; if [ -n "$CAFF" ]; then kill "$CAFF" 2>/dev/null; fi; return 0; }
trap cleanup EXIT
trap 'exit 1' INT TERM
sleep 2

seconds() { # ps's cumulative CPU time in seconds
    ps -o time= -p "$1" | awk -F: '{ if (NF == 3) print $1*3600 + $2*60 + $3; else print $1*60 + $2 }'
}
say() { echo "$1" >> "$S/checks/commands"; }
MARKS=0
said() { # wait until the check aid has run every command so far: it runs
    # them in order, so the marker at the end answers last
    MARKS=$((MARKS + 1))
    say "wait 1"
    i=0
    while :; do
        c=$(grep -c '^did: wait 1$' "$S/checks/log" 2>/dev/null || true)
        [ "${c:-0}" -ge "$MARKS" ] && break
        sleep 0.5
        i=$((i + 1))
        if [ $i -ge 120 ]; then echo "   (the check aid hasn't answered for a minute; going on)" >&2; break; fi
    done
}
window_id() { # the app's largest window on screen, from the window server's list
    osascript -l JavaScript -e "ObjC.import('CoreGraphics');
var all = ObjC.deepUnwrap(ObjC.castRefToObject(\$.CGWindowListCopyWindowInfo(\$.kCGWindowListOptionOnScreenOnly, 0)));
var mine = all.filter(function (w) { return w.kCGWindowOwnerPID == $1 && w.kCGWindowLayer == 0; });
mine.sort(function (a, b) { return b.kCGWindowBounds.Width * b.kCGWindowBounds.Height - a.kCGWindowBounds.Width * a.kCGWindowBounds.Height; });
mine.length ? String(mine[0].kCGWindowNumber) : '';"
}
launch() { # EXTRA-ENV LOG
    : > "$S/checks/commands"
    rm -f "$S/checks/log"
    MARKS=0
    # shellcheck disable=SC2086
    env -i $ENV SANDHILL_CHECKS="$S/checks" SANDHILL_DAEMON="$S/.app-sandhilld" \
        SANDHILL_SOCKET="$S/state/sandhilld.sock" SANDHILL_STATE_DIR="$S/state" SANDHILL_GLASS=0 $1 \
        "$BUILD/sandhill" > "$2" 2>&1 &
    APP=$!
    # The project opens as a click on its row in Welcome does; its folder is
    # trusted, so the made-up Guide shows.
    say "wait 4000"; say "welcome open local $S/home/fibroblasts"; say "wait 4000"; say "trust"; say "wait 1000"
    # The right column hidden: with the AI shown, a 1650-point window leaves
    # the run page under 640 points, where the map gives way to one line.
    say "theme dark"; say "column right"; say "place-main 1650 962"; say "wait 500"; say "front"; say "wait 500"
    said
    WID=$(window_id "$APP")
}
# The states, each drawn anew after `reduce-motion` so its marks read it.
show() {
    case "$1" in
        base) say "reduce-motion off"; say "quick guided-map close"; say "quick guided-pipeline stopped"; say "quick guide" ;;
        guide) say "reduce-motion off"; say "quick guided-running"; say "quick guide" ;;
        guide-still) say "reduce-motion on"; say "quick guided-running"; say "quick guide" ;;
        page) say "reduce-motion off"; say "quick guided-pipeline running"; say "quick guide" ;;
        page-no-dots) say "reduce-motion off"; say "quick guided-pipeline-file $NO_DOTS"; say "quick guide" ;;
        page-still) say "reduce-motion on"; say "quick guided-pipeline running"; say "quick guide" ;;
        tab) say "reduce-motion off"; say "quick guided-pipeline running"; say "quick guided-map open" ;;
        tab-no-dots) say "reduce-motion off"; say "quick guided-pipeline-file $NO_DOTS"; say "quick guided-map open" ;;
        tab-still) say "reduce-motion on"; say "quick guided-pipeline running"; say "quick guided-map open" ;;
    esac
    say "wait 300"; say "front"
    said
    sleep "$SETTLE"
}
STATES="base guide guide-still page page-no-dots page-still tab tab-no-dots tab-still base"

echo "== run 1: CPU, Glass off, Dark, 1650 x 962 on the main display ($MODE; $READ s each)"
[ $LOCKED = 1 ] && echo "   THE SCREEN IS LOCKED: the window server's numbers mean nothing, and the app's are at the locked screen's rate"
launch "" "$S/app-1.log"
echo "   window $WID"
sleep 5
for st in $STATES; do
    show "$st"
    a=$(seconds "$APP"); w=$(seconds "$WS"); sleep "$READ"; b=$(seconds "$APP"); x=$(seconds "$WS")
    app=$(awk -v a="$a" -v b="$b" -v t="$READ" 'BEGIN { printf "%.2f", (b - a) / t * 100 }')
    ws=$(awk -v a="$w" -v b="$x" -v t="$READ" 'BEGIN { printf "%.1f", (b - a) / t * 100 }')
    pics=""
    if [ -n "$WID" ] && [ $LOCKED = 0 ]; then
        screencapture -x -o -l "$WID" "$S/pictures/$st-a.png"; sleep 0.25
        screencapture -x -o -l "$WID" "$S/pictures/$st-b.png"
        if cmp -s "$S/pictures/$st-a.png" "$S/pictures/$st-b.png"; then pics="still"; else pics="moving"; fi
    fi
    say "shot-views $st"
    printf "%-13s app %6s%%   window server %6s%%   %s\n" "$st" "$app" "$ws" "$pics" | tee -a "$S/cpu.txt"
done
say "quit"
wait "$APP" || true

echo "== run 2: frames shown a second (NSH_FPS=hidden)"
launch "NSH_FPS=hidden RUST_LOG=warn,nsh::fps=info" "$S/app-2.log"
now() { date -u +%Y-%m-%dT%H:%M:%S; }  # nsh logs in UTC
for st in $STATES; do
    show "$st"
    from=$(now); sleep "$FRAMES"; to=$(now)
    echo "$st $from $to" >> "$S/frames-windows.txt"
done
say "quit"
wait "$APP" || true
kill "$DAEMON"
[ -n "$CAFF" ] && kill "$CAFF" 2>/dev/null || true
# Each second's busiest window: the frames the monitor counted shown.
sed 's/\x1b\[[0-9;]*m//g' "$S/app-2.log" | grep "nsh::fps" > "$S/fps.log" || true
while read -r st from to; do
    f=$(awk -v a="$from" -v b="$to" '
        { t = substr($1, 1, 19) }
        t >= a && t <= b { for (i = 1; i <= NF; i++) if ($i ~ /^[0-9]+\/[0-9]+$/) { split($i, f, "/"); if (!(t in m) || f[1] + 0 > m[t]) m[t] = f[1] + 0; break } }
        END { n = 0; s = 0; for (k in m) { s += m[k]; n++ } if (n) printf "%.1f", s / n; else print "-" }' "$S/fps.log")
    printf "%-13s %s frames a second\n" "$st" "$f" | tee -a "$S/frames.txt"
done < "$S/frames-windows.txt"
echo "pictures in $S/pictures and $S/checks (shot-views)"
