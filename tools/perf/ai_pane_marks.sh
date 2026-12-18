#!/bin/sh
# What the AI pane after KokonutUI costs (docs/design/ai-pane-kokonut-plan.md,
# section 16): its trays, raised cards, shadows and gradients against the
# pane before them. The same way as running_marks.sh: the app's CPU and the
# window server's, as a share of one core, from `ps`; frames shown a second
# from nsh's own monitor in a second run; a picture of the window by its
# window id for each state. Run it once for a build from before the change
# and once after, with APP_BIN naming the app's program.
#
# The pane: the tests' Codex stand-in (app/tests/fixtures/fake-codex.py),
# whose turn fits DESeq2 on GEO's GSE52778 (human airway smooth muscle) with
# a to-do list and a failed command; then the same turn's work open and
# nothing happening ("idle"), and a reply streaming in a few words every
# 50 ms ("stream"); in Light, then in Dark. No real agent: the app's PATH
# holds only the stand-in and a stub claude. Each run has a new home and
# test daemon of its own under FOLDER; nothing of ~/.sandhill, an installed
# Sandhill or its sandhilld is read or used, and nothing is deleted.
#
# Usage: APP_BIN=PROGRAM tools/perf/ai_pane_marks.sh FOLDER          the
#            check (the screen unlocked; about 7 minutes)
#        APP_BIN=PROGRAM tools/perf/ai_pane_marks.sh FOLDER quick    15-second
#            readings
#        APP_BIN=PROGRAM tools/perf/ai_pane_marks.sh FOLDER try      a try of
#            the steps only: the window is never brought in front, so the Mac
#            can be in use meanwhile, and none of its numbers measures anything
# FOLDER must be new. A window shows in front on the main display for the
# whole check (not in `try`), Glass off, 1650 x 962 points, the AI pane in
# the right column. It never takes the keyboard, but the Mac should not be
# in use meanwhile: other windows drawing change the window server's share.
# DAEMON_BIN names the test daemon (app/target/release/sandhilld by default:
# build it as tools/perf/README.md says); use the same one for both builds.
set -eu
S="$1"
MODE="${2:-full}"
R=$(cd "$(dirname "$0")/../.." && pwd)
APP_BIN="${APP_BIN:-$R/app/target/release/sandhill}"
DAEMON_BIN="${DAEMON_BIN:-$R/app/target/release/sandhilld}"
STAND_IN="$R/app/tests/fixtures/fake-codex.py"
[ -e "$S" ] && { echo "$S exists: give a new folder" >&2; exit 1; }
[ -x "$APP_BIN" ] || { echo "no program at $APP_BIN" >&2; exit 1; }
[ -x "$DAEMON_BIN" ] || { echo "no daemon at $DAEMON_BIN" >&2; exit 1; }
if [ "$MODE" != try ] && ioreg -n Root -d1 -a | grep -A1 IOConsoleLocked | grep -q true; then
    echo "the screen is locked: macOS then draws the window no frames, so nothing would be measured; stopping (use 'try' to try the steps)" >&2
    exit 1
fi
case "$MODE" in
    quick) READ=15 SETTLE=4 FRAMES=6 ;;
    try) READ=5 SETTLE=2 FRAMES=3 ;;
    *) READ=40 SETTLE=6 FRAMES=6 ;;
esac
FRONT=front
if [ "$MODE" = try ]; then FRONT="wait 1"; fi
STATES="light-idle light-stream dark-idle dark-stream light-idle"

mkdir -p "$S"
WS=$(pgrep -x WindowServer | head -1)
APP="" DAEMON="" CAFF=""
stop() { # PID: stopped if it is still this check's own app or daemon
    if [ -n "$1" ] && ps -p "$1" -o command= 2>/dev/null | grep -q -e "$S" -e "$APP_BIN"; then kill "$1" 2>/dev/null; fi
    return 0
}
leftovers() { # the run's conversation: the agent's terminal host, its bridge
    # and the stand-in outlive the daemon by design; each is stopped by its pid
    [ -n "${H:-}" ] || return 0
    for pid in $(ps -axo pid=,command= | awk -v h="$H/" 'index($0, h) && $2 !~ /(^|\/)(awk|ps)$/ { print $1 }'); do
        kill "$pid" 2>/dev/null || true
    done
    return 0
}
cleanup() { stop "$APP"; stop "$DAEMON"; leftovers; if [ -n "$CAFF" ]; then kill "$CAFF" 2>/dev/null; fi; return 0; }
trap cleanup EXIT
trap 'exit 1' INT TERM
# The display stays awake for the whole check; it stops by itself.
if [ "$MODE" != try ]; then caffeinate -d -t 1200 & CAFF=$!; fi

seconds() { # ps's cumulative CPU time in seconds, to the hundredth: awk's
    # plain print keeps six digits, whole seconds for the window server
    ps -o time= -p "$1" | awk -F: '{ if (NF == 3) printf "%.2f\n", $1*3600 + $2*60 + $3; else printf "%.2f\n", $1*60 + $2 }'
}
say() { echo "$1" >> "$H/checks/commands"; }
MARKS=0
said() { # wait until the check aid has run every command so far
    MARKS=$((MARKS + 1))
    say "wait 1"
    i=0
    while :; do
        c=$(grep -c '^did: wait 1$' "$H/checks/log" 2>/dev/null || true)
        [ "${c:-0}" -ge "$MARKS" ] && break
        sleep 0.5
        i=$((i + 1))
        if [ $i -ge 240 ]; then echo "   (the check aid hasn't answered for two minutes; going on)" >&2; break; fi
    done
}
quiet() { # wait until the conversation's turn has ended (at most 90 s)
    i=0
    while [ $i -lt 90 ]; do
        say "agent status"
        said
        tail -n 4 "$H/checks/log" | grep -q "busy false" && return 0
        sleep 1
        i=$((i + 1))
    done
}
window_id() { # the app's largest window on screen, from the window server's list
    osascript -l JavaScript -e "ObjC.import('CoreGraphics');
var all = ObjC.deepUnwrap(ObjC.castRefToObject(\$.CGWindowListCopyWindowInfo(\$.kCGWindowListOptionOnScreenOnly, 0)));
var mine = all.filter(function (w) { return w.kCGWindowOwnerPID == $1 && w.kCGWindowLayer == 0; });
mine.sort(function (a, b) { return b.kCGWindowBounds.Width * b.kCGWindowBounds.Height - a.kCGWindowBounds.Width * a.kCGWindowBounds.Height; });
mine.length ? String(mine[0].kCGWindowNumber) : '';"
}
start() { # RUN EXTRA-ENV REPLY: a new home, its daemon and the app, the project open
    H="$S/$1"
    P="$H/home/airway"
    mkdir -p "$H/home/.sandhill/app" "$P/.sandhill" "$H/state" "$H/checks" "$H/pictures" "$H/bin"
    printf 'sample,cell,dex\nSRR1039508,N61311,untrt\nSRR1039509,N61311,trt\n' > "$P/samples.csv"
    printf 'library(DESeq2)\ndds <- DESeq(dds)\n' > "$P/fit.R"
    printf '# Dexamethasone against untreated\ndds <- DESeqDataSet(se, design = ~ dex)\n' > "$P/analysis.qmd"
    # The project's settings asked already, by its path as given and as
    # macOS resolves it (/tmp is /private/tmp).
    REAL=$(cd "$P" && pwd -P)
    printf '{"environmentSetupDeferred":true,"settingsAsked":["%s","%s"]}' "$P" "$REAL" > "$H/home/.sandhill/app/gpui.json"
    cp "$STAND_IN" "$H/bin/codex.py"
    printf '#!/bin/sh\nexec /usr/bin/python3 -IB "%s" "$@"\n' "$H/bin/codex.py" > "$H/bin/codex"
    printf '#!/bin/sh\nprintf "1.0.0 (test CLI)\\n"\n' > "$H/bin/claude"
    chmod 700 "$H/bin/codex" "$H/bin/claude"
    : > "$H/checks/commands"
    ln -s "$DAEMON_BIN" "$H/.app-sandhilld"
    # The streaming reply lasts a little longer than a reading ($3 seconds).
    ENV="PATH=$H/bin:/usr/bin:/bin:/usr/sbin:/sbin HOME=$H/home CODEX_HOME=$H/home/codex CLAUDE_CONFIG_DIR=$H/home/claude SANDHILL_TEST_KERNEL_ROOT=$H SANDHILL_TEST_DEFAULT_KERNEL=0 SANDHILL_TEST_PYTHON= PYTHONDONTWRITEBYTECODE=1 PYTHONNOUSERSITE=1 FAKE_CODEX_REPLY_SECONDS=$3"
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
    say "wait 4000"; say "welcome open local $P"; say "wait 4000"; say "trust"; say "wait 1000"
    say "theme light"; say "place-main 1650 962"; say "tab ai"; say "wait 1500"
    # The turn with its to-do list and failed command, its work open.
    say "agent draft Fit DESeq2 and shrink the fold changes"; say "agent send"; say "wait 3000"
    said
    quiet
    say "agent work open"; say "agent scroll-to 5000"; say "wait 500"; say "$FRONT"; say "wait 500"
    said
    WID=$(window_id "$APP")
}
finish() { # the app quits, its daemon stops
    say "quit"
    wait "$APP" || true
    APP=""
    stop "$DAEMON"
    DAEMON=""
    sleep 1
    leftovers
}
show() {
    case "$1" in
        *-idle) quiet; say "theme ${1%-idle}"; say "agent scroll-to 5000" ;;
        *-stream) quiet; say "theme ${1%-stream}"; say "agent draft Stream a long reply"; say "agent send" ;;
    esac
    say "wait 300"; say "$FRONT"
    said
    sleep "$SETTLE"
}

echo "== run 1: CPU, Glass off, 1650 x 962 on the main display ($MODE; $READ s each; $APP_BIN)"
[ "$MODE" = try ] && echo "   A TRY OF THE STEPS: the window is not in front; none of these numbers measures anything"
start run1 "" $((SETTLE + READ + 8))
echo "   window $WID"
sleep 5
n=0
for st in $STATES; do
    n=$((n + 1))
    show "$st"
    a=$(seconds "$APP"); w=$(seconds "$WS"); sleep "$READ"; b=$(seconds "$APP"); x=$(seconds "$WS")
    app=$(awk -v a="$a" -v b="$b" -v t="$READ" 'BEGIN { printf "%.2f", (b - a) / t * 100 }')
    ws=$(awk -v a="$w" -v b="$x" -v t="$READ" 'BEGIN { printf "%.1f", (b - a) / t * 100 }')
    if [ -n "$WID" ] && [ "$MODE" != try ]; then screencapture -x -o -l "$WID" "$H/pictures/$n-$st.png"; fi
    say "shot-views $n-$st"
    printf "%-13s app %6s%%   window server %6s%%\n" "$st" "$app" "$ws" | tee -a "$S/cpu.txt"
done
finish

echo "== run 2: frames shown a second (NSH_FPS=hidden), a new home"
start run2 "NSH_FPS=hidden RUST_LOG=warn,nsh::fps=info" $((SETTLE + FRAMES + 6))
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
     END { for (i = 1; i <= k; i++) { s = order[i]; printf "%-13s app %6.2f%%   window server %6.1f%%   (%d)\n", s, a[s] / n[s], w[s] / n[s], n[s] } }' "$S/cpu.txt" | tee "$S/summary.txt"
echo "pictures: $S/run1/pictures (the window) and $S/run1/checks, $S/run2/checks (the app's own, shot-views)"
