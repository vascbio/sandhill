#!/usr/bin/python3 -I
"""The request floor's gate: a nine-line sample sheet's request, 60 times.

    /usr/bin/python3 -I tools/perf/floor_gate.py SOCKET KERNEL COUNTS SAMPLES

Prints the median, and the daemon's own record of where each request's
time went (`timings`), stage by stage, as medians.
"""
import os
import statistics
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from daemonclient import Daemon  # noqa: E402


def main():
    sock, kernel, counts, samples = sys.argv[1:5]
    d = Daemon(sock)
    folder, _, _ = d.call("quick_start", {"tables": [counts, samples]})
    info, _, _ = d.call("start_session", {"kernel": kernel, "cwd": folder, "project": folder})
    session = info["id"]

    def quick(request):
        return d.call("quick_run", {"session": session, "project": folder, "request": request})[1]

    first = quick({"action": "load", "file": os.path.basename(samples), "name": "samples"})
    try:
        seen = max((t["seq"] for t in d.call("timings", {"after": 0})[0]), default=0)
    except RuntimeError:
        seen = None  # a build from before the meters
    times = [quick({"action": "factors", "table": "samples", "key": "sample"}) for _ in range(60)]
    print(f"first request of the session (the engine is sent): {first:.0f} ms")
    print(f"sample sheet's request, 60 runs: median {statistics.median(times):.1f} ms, "
          f"fastest {min(times):.1f}, slowest {max(times):.1f}")
    if seen is not None:
        records = d.call("timings", {"after": seen})[0]
        names = [s["name"] for s in records[0]["stages"]]
        for i, name in enumerate(names):
            print(f"  {name}: median {statistics.median(r['stages'][i]['ms'] for r in records):.1f} ms")
        print(f"  in the daemon, start to end: median {statistics.median(r['total_ms'] for r in records):.1f} ms "
              f"({len(records)} records)")
    d.call("shutdown", {"session": session})


if __name__ == "__main__":
    main()
