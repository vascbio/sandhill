#!/usr/bin/python3 -I
"""The Python Guide's request floor: its sample sheet's request, 60 times.

    /usr/bin/python3 -I tools/perf/python_floor.py SOCKET KERNEL PARENT MATRIX

Makes a Python single-cell analysis in the new folder PARENT (inside the
throwaway home) from one Cell Ranger matrix folder MATRIX and a two-line
sample sheet, starts a Python session for it and asks for the sheet 60
times. Prints the median and the daemon's own record of where each
request's time went (`timings`), stage by stage: `set up` is where the
Guide's Python code is sent, or only asked about.

The test Python needs no pandas for this: without it the request ends
after `set up` with pandas missing, and the stages before that are still
recorded (the script says so).
"""
import os
import statistics
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from daemonclient import Daemon  # noqa: E402


def main():
    sock, kernel, parent, matrix = sys.argv[1:5]
    os.makedirs(parent, exist_ok=True)
    sheet = os.path.join(parent, "samples.csv")
    with open(sheet, "w") as f:
        f.write("sample,condition\npbmc,control\n")
    d = Daemon(sock)
    folder, _, _ = d.call("guided_create", {
        "language": "python", "kind": "single-cell", "parent": parent,
        "name": "python-floor", "inputs": [matrix], "sheet": sheet,
    })
    d.call("trust_folder", {"path": folder})
    info, _, _ = d.call("start_session", {"kernel": kernel, "cwd": folder, "project": folder})
    session = info["id"]
    name = next(n for n in os.listdir(os.path.join(folder, "data")) if n.endswith(".csv"))
    request = {"action": "load", "file": f"data/{name}", "name": "samples"}

    def quick():
        t = time.monotonic()
        try:
            d.call("quick_run", {"session": session, "project": folder, "request": request})
            said = None
        except RuntimeError as error:
            said = str(error)
        return (time.monotonic() - t) * 1000, said

    first, said = quick()
    seen = max((t["seq"] for t in d.call("timings", {"after": 0})[0]), default=0)
    times = [quick()[0] for _ in range(60)]
    print(f"first request of the session (the Guide's code is sent): {first:.0f} ms")
    if said:
        print(f"each request ends with: {said[:120]}")
    print(f"the sheet's request, 60 runs: median {statistics.median(times):.1f} ms, "
          f"fastest {min(times):.1f}, slowest {max(times):.1f}")
    records = d.call("timings", {"after": seen})[0]
    names = [s["name"] for s in records[0]["stages"]]
    for i, stage in enumerate(names):
        print(f"  {stage}: median {statistics.median(r['stages'][i]['ms'] for r in records if len(r['stages']) > i):.1f} ms")
    print(f"  in the daemon, start to end: median {statistics.median(r['total_ms'] for r in records):.1f} ms "
          f"({len(records)} records)")
    d.call("shutdown", {"session": session})


if __name__ == "__main__":
    main()
