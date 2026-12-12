#!/usr/bin/python3 -I
"""Times calls to a test sandhilld over its socket, without the app.

    /usr/bin/python3 -I tools/perf/calltime.py SOCKET [--repeat N] [--project PATH] METHOD [PARAMS_JSON]

Sends one JSON line per call ({"id", "method", "params"}), waits for the
response with that id, and prints each call's milliseconds, the median,
and the size of the answer in bytes. With --show it prints the first
answer (cut to 2000 characters). Events that arrive meanwhile are skipped.
"""
import json
import socket
import statistics
import sys
import time


def main():
    args = sys.argv[1:]
    repeat, show, project = 5, False, None
    sock_path = args.pop(0)
    while args and args[0].startswith("--"):
        flag = args.pop(0)
        if flag == "--repeat":
            repeat = int(args.pop(0))
        elif flag == "--show":
            show = True
        elif flag == "--project":
            project = args.pop(0)
    method = args.pop(0)
    params = json.loads(args.pop(0)) if args else None
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(sock_path)
    r = s.makefile("rb")
    w = s.makefile("wb", buffering=0)
    times, size = [], 0
    for i in range(repeat):
        call = {"id": i + 1, "method": method}
        if params is not None:
            call["params"] = params
        if project is not None:
            call["project"] = project
        t = time.monotonic()
        w.write((json.dumps(call) + "\n").encode())
        while True:
            line = r.readline()
            if not line:
                print("the daemon closed the connection")
                return 1
            msg = json.loads(line)
            if msg.get("id") == i + 1 and msg.get("type") == "response":
                break
        times.append((time.monotonic() - t) * 1000)
        size = len(line)
        if show and i == 0:
            print(line.decode()[:2000])
    print(
        f"{method}: {' '.join(f'{t:.1f}' for t in times)} ms; "
        f"median {statistics.median(times):.1f} ms; answer {size} bytes"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
