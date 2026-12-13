#!/usr/bin/python3 -I
"""A project opening at launch: when the app connects and when its first
requests are answered, from the start of the program.

    eval "$(sh tools/perf/testhome.sh "$S" BUILD)"; start the test sandhilld (README)
    /usr/bin/python3 -I tools/perf/project_open.py LAUNCHTIME BUILD/sandhill PROJECT [RUNS]

LAUNCHTIME is `launchtime.swift` compiled. PROJECT is a project folder
inside the throwaway home, already trusted there (open it once with the
check aid's `trust` first). Each run starts the app on the project with
`attachtap.py` between it and the test sandhilld, lets it run for 2.5 s
and ends it. For each run it prints, in milliseconds from the program's
start: the window on screen, the app's first message to sandhilld, the
folder's list answered, and the last answer to the requests the app sent
in its first second. The tap adds a Python start (about 30 ms) to the
connection in every run, before and after alike.
"""
import glob
import os
import re
import statistics
import subprocess
import sys
import tempfile


def main():
    launchtime, app, project = sys.argv[1:4]
    runs = int(sys.argv[4]) if len(sys.argv) > 4 else 5
    here = os.path.dirname(os.path.abspath(__file__))
    real = os.path.realpath(os.environ["SANDHILL_DAEMON"])
    rows = []
    for _ in range(runs):
        tap = tempfile.mkdtemp(prefix="tap-", dir=os.environ["SANDHILL_STATE_DIR"])
        checks = tempfile.mkdtemp(prefix="checks-", dir=os.environ["SANDHILL_STATE_DIR"])
        open(os.path.join(checks, "commands"), "w").close()
        env = dict(os.environ, SANDHILL_DAEMON=os.path.join(here, "attachtap.py"),
                   SANDHILL_PERF_REAL=real, SANDHILL_PERF_TAP=tap, SANDHILL_CHECKS=checks)
        out = subprocess.run([launchtime, "--quit-after", "2500", app, project],
                             env=env, capture_output=True, text=True).stdout
        start = float(re.search(r"start=([0-9.]+)", out).group(1)) * 1000
        onscreen = float(re.search(r"onscreen=([0-9.]+)", out).group(1))
        sent, first, listed, last = {}, None, None, None
        for path in glob.glob(os.path.join(tap, "tap-*.tsv")):
            for line in open(path):
                at, direction, ident, what = line.rstrip("\n").split("\t")[:4]
                at = float(at) - start
                if direction == ">":
                    first = at if first is None else min(first, at)
                    sent[(path, ident)] = (at, what)
                elif direction == "<" and what.startswith("response") and (path, ident) in sent:
                    asked, method = sent[(path, ident)]
                    if method == "list_dir":
                        listed = at if listed is None else min(listed, at)
                    if asked <= 1000:
                        last = at if last is None else max(last, at)
        rows.append((onscreen, first, listed, last))
        show = lambda v: "none" if v is None else f"{v:.0f}"
        print(f"window on screen {onscreen:.0f} ms | first message {show(first)} | "
              f"folder listed {show(listed)} | every first request answered {show(last)}")
    for name, i in (("window on screen", 0), ("first message", 1), ("folder listed", 2),
                    ("every first request answered", 3)):
        values = [r[i] for r in rows if r[i] is not None]
        if values:
            print(f"{name}: median {statistics.median(values):.0f} ms "
                  f"({min(values):.0f} to {max(values):.0f}, {len(values)} runs)")


if __name__ == "__main__":
    main()
