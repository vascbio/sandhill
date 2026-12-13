#!/usr/bin/python3 -I
"""Long outputs in the app: the window's longest stall and the memory each adds.

    eval "$(sh tools/perf/testhome.sh "$S" BUILD)"; start the test sandhilld (README)
    /usr/bin/python3 -I tools/perf/long_outputs.py BUILD/sandhill PROJECT [R_KERNEL]

PROJECT is a copy of a project folder inside the throwaway home, holding
`airway.ipynb` (its code cells 2 to 4 print 1,000, 10,000 and all 39,377
lines of the airway count table) and `data/airway_counts.tsv`. With
R_KERNEL (the name of an R kernel the test daemon offers, `ark`) the
Console then prints the table's first 20,000 lines from R.

The notebook's saved outputs are taken out first (the app saves them with
the file, and a cell that prints the same text again costs nothing), so
each run starts the same. At the end the notebook is opened once more with
the three outputs saved in it, which lays all of them out at once.

The app is driven by its own check aid (`SANDHILL_CHECKS`, set by
testhome.sh): each step is one command, the stalls come from the app's own
meter (`timings`), and the memory is the app's resident size as `ps` gives
it, read before the step and after its output has settled. The stalls of
a step are those of the two seconds after its command.
"""
import json
import os
import subprocess
import sys
import time


# The seconds an output is given to arrive and be drawn before the stalls
# are read: the kernel prints 39,377 lines in about 0.1 s. The window is
# kept short because the app, doing nothing, now and then shows a hold of
# 20 to 40 ms of its own (once in six 20-second stretches on 2026-12-13).
ARRIVES = 2.0


def without_outputs(notebook):
    with open(notebook) as f:
        nb = json.load(f)
    for cell in nb["cells"]:
        if cell["cell_type"] == "code":
            cell["outputs"], cell["execution_count"] = [], None
    with open(notebook, "w") as f:
        json.dump(nb, f, indent=1)


class App:
    def __init__(self, app, project):
        checks = os.environ["SANDHILL_CHECKS"]
        self.commands, self.log = os.path.join(checks, "commands"), os.path.join(checks, "log")
        open(self.commands, "w").close()
        if os.path.exists(self.log):
            os.remove(self.log)
        env = dict(os.environ, SANDHILL_METERS="1")
        self.proc = subprocess.Popen([app, project], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def lines(self):
        try:
            return open(self.log).read().splitlines()
        except FileNotFoundError:
            return []

    def send(self, command, wait=0.0):
        seen = len(self.lines())
        with open(self.commands, "a") as f:
            f.write(command + "\n")
        end = time.time() + 60
        while time.time() < end and not any(command.split()[0] in l for l in self.lines()[seen:]):
            time.sleep(0.05)
        time.sleep(wait)
        return self.lines()[seen:]

    def rss(self):
        out = subprocess.run(["/bin/ps", "-o", "rss=", "-p", str(self.proc.pid)], capture_output=True, text=True)
        return int(out.stdout.strip() or 0) / 1024

    def stall(self):
        got = self.send("timings", 0.5)
        return next((l.split("timings: ", 1)[1] for l in got if "stall" in l), "no record")

    def quit(self):
        self.send("quit", 1)
        try:
            self.proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            self.proc.terminate()


def main():
    app, project = sys.argv[1:3]
    r_kernel = sys.argv[3] if len(sys.argv) > 3 else None
    without_outputs(os.path.join(project, "airway.ipynb"))
    a = App(app, project)
    send, rss, stall = a.send, a.rss, a.stall
    try:
        send("size 1650 962", 2)
        send("trust", 2)
        send("open airway.ipynb", 3)
        send("run 1", 6)
        stall()
        print(f"the app with the notebook open: {rss():.0f} MB")
        for cell, what, wait in ((2, "1,000 lines", 3), (3, "10,000 lines", 6), (4, "39,377 lines", 18)):
            before = rss()
            send(f"run {cell}", ARRIVES)
            held = stall()
            time.sleep(wait)
            print(f"cell printing {what}: {held}; memory {before:.0f} -> {rss():.0f} MB ({rss() - before:+.0f})")
        if r_kernel:
            send("bottom console", 0.5)
            send(f"console-start {r_kernel}", 6)
            table = os.path.join(project, "data", "airway_counts.tsv")
            send(f'console-run x <- readLines("{table}")', 3)
            stall()
            before = rss()
            send("console-run writeLines(x[1:20000])", ARRIVES)
            held = stall()
            time.sleep(10)
            print(f"the Console printing 20,000 lines from R: {held}; memory {before:.0f} -> {rss():.0f} MB ({rss() - before:+.0f})")
        send("save", 2)
    finally:
        a.quit()
    # Again, with the outputs saved in the file: all laid out as it opens.
    a = App(app, project)
    try:
        # The app opens the project's last document by itself.
        a.send("size 1650 962", 5)
        print(f"opening the notebook with its three outputs saved: {a.stall()}; the app then: {a.rss():.0f} MB")
    finally:
        a.quit()


if __name__ == "__main__":
    main()
