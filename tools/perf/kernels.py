#!/usr/bin/python3 -I
"""Times kernels through a test sandhilld, without the app.

    /usr/bin/python3 -I tools/perf/kernels.py SOCKET CWD KERNEL...

For each kernel name (python3, ark): starting a session three times, a
trivial run twenty times, and printing 1,000, 10,000 and 100,000 lines.
Each session it starts is shut down again.
"""
import os
import statistics
import sys
import time

# With -I the script's own folder is not searched.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from daemonclient import Daemon  # noqa: E402


def med(xs):
    return statistics.median(xs)


def main():
    sock, cwd, kernels = sys.argv[1], sys.argv[2], sys.argv[3:]
    d = Daemon(sock)
    for kernel in kernels:
        starts, firsts = [], []
        session = None
        for _ in range(3):
            if session:
                d.call("shutdown", {"session": session})
            info, ms, _ = d.call("start_session", {"kernel": kernel, "cwd": cwd})
            session = info["id"]
            d.call("subscribe", {"session": session})
            starts.append(ms)
            firsts.append(d.run(session, "1+1")["end_ms"])
        print(f"{kernel}: start_session {' '.join(f'{x:.0f}' for x in starts)} ms; "
              f"first run after it {' '.join(f'{x:.0f}' for x in firsts)} ms")
        runs = [d.run(session, "1+1")["end_ms"] for _ in range(20)]
        print(f"{kernel}: 1+1, 20 runs: median {med(runs):.1f} ms, "
              f"fastest {min(runs):.1f}, slowest {max(runs):.1f}")
        for n in (1000, 10000, 100000):
            if kernel == "ark":
                code = f'for (i in 1:{n}) cat(i, "ENSG00000075624 ACTB chr7 5527148 5563784\\n")'
            else:
                code = f'for i in range({n}): print(i, "ENSG00000075624 ACTB chr7 5527148 5563784")'
            times = []
            for _ in range(3):
                r = d.run(session, code)
                times.append(r["end_ms"])
            print(f"{kernel}: print {n} lines: {' '.join(f'{x:.0f}' for x in times)} ms; "
                  f"{r['events']} events, {r['bytes']} bytes on the wire")
        d.call("shutdown", {"session": session})
        time.sleep(0.5)


if __name__ == "__main__":
    main()
