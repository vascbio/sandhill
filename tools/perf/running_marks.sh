#!/bin/sh
# What Sandhill's moving "working now" marks cost against still ones
# (docs/design/static-running-mark-plan.md): the working spinner and the
# metro map's travelling dots, each as today, then the same page with
# everything still and the running time ticking (the check aid's
# `reduce-motion on`, which is how a still mark would draw), and the run
# page and the Pipeline map tab without their dots alone. The same way as
# the metro map's phase 0 (`docs/design/metro-map-plan.md`): the app's CPU
# and the window server's, as a share of one core, from `ps`; frames shown
# a second from nsh's own monitor in a second run; a picture of the window
# by its window id for each state.
#
# Nothing here changes Sandhill: the pages are the check aid's made-up
# human Bulk RNA-seq analysis (lung fibroblasts, control and TGF-β;
# nothing runs). Each run has a new home and test daemon of its own under
# FOLDER, so the second starts as the first did; nothing of ~/.sandhill,
# an installed Sandhill or its sandhilld is read or used, and nothing is
# deleted. Build first, as tools/perf/README.md says (the app and the
# daemon in app/target/release).
#
# Usage: tools/perf/running_marks.sh FOLDER          the check (the screen
#                                                    unlocked; about 15 minutes)
#        tools/perf/running_marks.sh FOLDER quick    15-second readings
#        tools/perf/running_marks.sh FOLDER locked   on a locked screen: a try
#                                                    of the steps only (a locked
#                                                    Mac draws the window no
#                                                    frames, so nothing is measured)
# FOLDER must be new. A window shows in front on the main display (the
# U28H75x) for the whole check, Glass off, 1650 x 962 points, in Dark,
# the right column hidden.
#
# Since 2026-12-13 (Q1292-Q1295) nothing moves in a build of today's
# Sandhill, so "as today" and "still" draw alike there: compare a build
# from before that change (main at 52da1c84 or earlier) with one after, by
# running the script once for each with APP_BIN naming the app's
# program (the test daemon stays app/target/release/sandhilld).
set -eu
S="$1"
MODE="${2:-full}"
R=$(cd "$(dirname "$0")/../.." && pwd)
BUILD="$R/app/target/release"
APP_BIN="${APP_BIN:-$BUILD/sandhill}"
NO_DOTS="$R/tools/perf/running_marks_no_dots.json"
[ -e "$S" ] && { echo "$S exists: give a new folder" >&2; exit 1; }
LOCKED=0
if ioreg -n Root -d1 -a | grep -A1 IOConsoleLocked | grep -q true; then LOCKED=1; fi
if [ $LOCKED = 1 ] && [ "$MODE" != locked ]; then
    echo "the screen is locked: macOS then draws the window no frames, so nothing would be measured; stopping (use 'locked' to try the steps)" >&2
    exit 1
fi
case "$MODE" in
    quick|locked) READ=15 SETTLE=4 FRAMES=6 ;;
    *) READ=40 SETTLE=6 FRAMES=6 ;;
esac
# The dots' own difference is small (about 0.4% of a core in the map's
# phase 1), so their pairs are read twice, alternately.
STATES="base guide guide-still page page-no-dots page page-no-dots page-still tab tab-no-dots tab tab-no-dots tab-still base"

mkdir -p "$S"
WS=$(pgrep -x WindowServer | head -1)
APP="" DAEMON="" CAFF=""
stop() { # PID: stopped if it is still this check's own app or daemon
    if [ -n "$1" ] && ps -p "$1" -o command= 2>/dev/null | grep -q -e "$S" -e "$APP_BIN" -e "$BUILD/sandhilld"; then kill "$1" 2>/dev/null; fi
    return 0
}
cleanup() { stop "$APP"; stop "$DAEMON"; if [ -n "$CAFF" ]; then kill "$CAFF" 2>/dev/null; fi; return 0; }
trap cleanup EXIT
trap 'exit 1' INT TERM
# The display stays awake for the whole check; it stops by itself.
if [ "$MODE" != locked ]; then caffeinate -d -t 1500 & CAFF=$!; fi

seconds() { # ps's cumulative CPU time in seconds
    ps -o time= -p "$1" | awk -F: '{ if (NF == 3) print $1*3600 + $2*60 + $3; else print $1*60 + $2 }'
}
say() { echo "$1" >> "$H/checks/commands"; }
MARKS=0
said() { # wait until the check aid has run every command so far: it runs
    # them in order, so the marker at the end answers last
    MARKS=$((MARKS + 1))
    say "wait 1"
    i=0
    while :; do
        c=$(grep -c '^did: wait 1$' "$H/checks/log" 2>/dev/null || true)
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
start() { # RUN EXTRA-ENV: a new home, its daemon and the app, the project open
    H="$S/$1"
    mkdir -p "$H/home/.sandhill/app" "$H/home/fibroblasts" "$H/state" "$H/checks" "$H/pictures"
    echo '{"environmentSetupDeferred":true}' > "$H/home/.sandhill/app/gpui.json"
    : > "$H/checks/commands"
    ln -s "$BUILD/sandhilld" "$H/.app-sandhilld"
    ENV="PATH=/usr/bin:/bin:/usr/sbin:/sbin HOME=$H/home SANDHILL_TEST_KERNEL_ROOT=$H SANDHILL_TEST_DEFAULT_KERNEL=0 SANDHILL_TEST_PYTHON= PYTHONDONTWRITEBYTECODE=1 PYTHONNOUSERSITE=1"
    # shellcheck disable=SC2086
    env -i $ENV "$H/.app-sandhilld" --state-dir "$H/state" serve > "$H/daemon.log" 2>&1 &
    DAEMON=$!
    sleep 2
    MARKS=0
    # shellcheck disable=SC2086
    env -i $ENV SANDHILL_CHECKS="$H/checks" SANDHILL_DAEMON="$H/.app-sandhilld" \
        SANDHILL_SOCKET="$H/state/sandhilld.sock" SANDHILL_STATE_DIR="$H/state" SANDHILL_GLASS=0 $2 \
        "$APP_BIN" > "$H/app.log" 2>&1 &
    APP=$!
    # The project opens as a click on its row in Welcome does; its folder is
    # trusted, so the made-up Guide shows. The right column hidden: with the
    # AI shown, a 1650-point window leaves the run page under 640 points,
    # where the map gives way to one line. A new home starts with it shown,
    # so the toggle hides it in both runs.
    say "wait 4000"; say "welcome open local $H/home/fibroblasts"; say "wait 4000"; say "trust"; say "wait 1000"
    say "theme dark"; say "column right"; say "place-main 1650 962"; say "wait 500"; say "front"; say "wait 500"
    said
    WID=$(window_id "$APP")
}
finish() { # the app quits, its daemon stops
    say "quit"
    wait "$APP" || true
    APP=""
    stop "$DAEMON"
    DAEMON=""
}
# Each state is drawn anew after `reduce-motion`, so its marks read it.
show() {
    case "$1" in
        base) say "reduce-motion off"; say "quick guided-map close"; say "quick guided-pipeline stopped"; say "quick guide" ;;
        guide) say "reduce-motion off"; say "quick guided-running"; say "quick guide" ;;
        guide-still) say "reduce-motion on"; say "quick guided-running"; say "quick guide" ;;
        page) say "reduce-motion off"; say "quick guided-map close"; say "quick guided-pipeline running"; say "quick guide" ;;
        page-no-dots) say "reduce-motion off"; say "quick guided-map close"; say "quick guided-pipeline-file $NO_DOTS"; say "quick guide" ;;
        page-still) say "reduce-motion on"; say "quick guided-map close"; say "quick guided-pipeline running"; say "quick guide" ;;
        tab) say "reduce-motion off"; say "quick guided-pipeline running"; say "quick guided-map open" ;;
        tab-no-dots) say "reduce-motion off"; say "quick guided-pipeline-file $NO_DOTS"; say "quick guided-map open" ;;
        tab-still) say "reduce-motion on"; say "quick guided-pipeline running"; say "quick guided-map open" ;;
    esac
    say "wait 300"; say "front"
    said
    sleep "$SETTLE"
}

echo "== run 1: CPU, Glass off, Dark, 1650 x 962 on the main display ($MODE; $READ s each)"
[ $LOCKED = 1 ] && echo "   THE SCREEN IS LOCKED: a try of the steps; none of these numbers measures anything"
start run1 ""
echo "   window $WID"
sleep 5
n=0
for st in $STATES; do
    n=$((n + 1))
    show "$st"
    a=$(seconds "$APP"); w=$(seconds "$WS"); sleep "$READ"; b=$(seconds "$APP"); x=$(seconds "$WS")
    app=$(awk -v a="$a" -v b="$b" -v t="$READ" 'BEGIN { printf "%.2f", (b - a) / t * 100 }')
    ws=$(awk -v a="$w" -v b="$x" -v t="$READ" 'BEGIN { printf "%.1f", (b - a) / t * 100 }')
    if [ -n "$WID" ] && [ $LOCKED = 0 ]; then screencapture -x -o -l "$WID" "$H/pictures/$n-$st.png"; fi
    say "shot-views $n-$st"
    printf "%-13s app %6s%%   window server %6s%%\n" "$st" "$app" "$ws" | tee -a "$S/cpu.txt"
done
finish

echo "== run 2: frames shown a second (NSH_FPS=hidden), a new home"
start run2 "NSH_FPS=hidden RUST_LOG=warn,nsh::fps=info"
now() { date -u +%Y-%m-%dT%H:%M:%S; }  # nsh logs in UTC
n=0
for st in $STATES; do
    n=$((n + 1))
    show "$st"
    from=$(now); sleep "$FRAMES"; to=$(now)
    say "shot-views $n-$st"
    echo "$st $from $to" >> "$S/frames-windows.txt"
done
finish
if [ -n "$CAFF" ]; then kill "$CAFF" 2>/dev/null || true; CAFF=""; fi

# Each second's busiest window: the frames the monitor counted shown.
sed 's/\x1b\[[0-9;]*m//g' "$S/run2/app.log" | grep "nsh::fps" > "$S/fps.log" || true
while read -r st from to; do
    f=$(awk -v a="$from" -v b="$to" '
        { t = substr($1, 1, 19) }
        t >= a && t <= b { for (i = 1; i <= NF; i++) if ($i ~ /^[0-9]+\/[0-9]+$/) { split($i, f, "/"); if (!(t in m) || f[1] + 0 > m[t]) m[t] = f[1] + 0; break } }
        END { n = 0; s = 0; for (k in m) { s += m[k]; n++ } if (n) printf "%.1f", s / n; else print "-" }' "$S/fps.log")
    printf "%-13s %s frames a second\n" "$st" "$f" | tee -a "$S/frames.txt"
done < "$S/frames-windows.txt"

echo "== each state, its readings averaged"
awk '{ s = $1; a[s] += $3 + 0; w[s] += $6 + 0; n[s]++; if (!(s in seen)) { seen[s] = 1; order[++k] = s } }
     END {
       for (i = 1; i <= k; i++) { s = order[i]; printf "%-13s app %6.2f%%   window server %6.1f%%   (%d)\n", s, a[s] / n[s], w[s] / n[s], n[s] }
       printf "the dots alone, on the run page:  app %+.2f%%   window server %+.1f%%\n", a["page"] / n["page"] - a["page-no-dots"] / n["page-no-dots"], w["page"] / n["page"] - w["page-no-dots"] / n["page-no-dots"]
       printf "the dots alone, in the map tab:   app %+.2f%%   window server %+.1f%%\n", a["tab"] / n["tab"] - a["tab-no-dots"] / n["tab-no-dots"], w["tab"] / n["tab"] - w["tab-no-dots"] / n["tab-no-dots"]
     }' "$S/cpu.txt" | tee "$S/summary.txt"
echo "pictures: $S/run1/pictures (the window, unlocked only) and $S/run1/checks, $S/run2/checks (the app's own, shot-views)"
