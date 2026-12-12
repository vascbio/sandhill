#!/usr/bin/python3 -I
"""The Quality check's gate: seconds, and the same answer for every cell.

    /usr/bin/python3 -I tools/perf/quality_gate.py SOCKET KERNEL PARENT NAME OUT MATRIX...

Runs the single-cell Guide's Quality check twice on the same human
matrices, each time in a new R session of a new analysis:

  as it was   with `options(sandhill.quality.as_it_is = TRUE)`
  as it is    the way Sandhill runs it

While each runs, a ping on a second connection is timed every two
seconds (the gate of the lock: a new connection must be answered).
Each run's whole per-cell table (every cell, kept or not, with its
doublet score and class and each pass or fail) is caught as scop returns
it, with R's `trace` in this test session only, and saved under OUT.
The two tables and the two saved objects' cells are then compared in R
with `identical`. Prints the seconds, the slowest ping and the verdict.
"""
import json
import os
import socket
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from daemonclient import Daemon  # noqa: E402


def pings(sock_path, stop, out):
    """A new connection each time, as a new window makes."""
    while not stop.is_set():
        t = time.monotonic()
        try:
            s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            s.settimeout(900)
            s.connect(sock_path)
            s.sendall(b'{"id":1,"method":"prepare_attach","params":{"build":""}}\n')
            s.makefile("rb").readline()
            s.sendall(b'{"id":2,"method":"ping"}\n')
            s.makefile("rb").readline()
            s.close()
        except OSError:
            pass
        out.append((time.monotonic() - t) * 1000)
        stop.wait(2)


def main():
    sock, kernel, parent, name, out = sys.argv[1:6]
    inputs = sys.argv[6:]
    os.makedirs(out, exist_ok=True)
    d = Daemon(sock)
    report = {}
    for label, as_it_was in (("as it was", True), ("as it is", False)):
        key = "before" if as_it_was else "after"
        folder, _, _ = d.call("guided_create", {
            "kind": "single-cell", "parent": parent, "name": f"{name}-{key}", "inputs": inputs})
        analysis, _, _ = d.call("guided_read", {"project": folder})
        samples = [{"name": i["sample"], "path": i["file"]} for i in analysis["inputs"] if i.get("sample")]
        info, _, _ = d.call("start_session", {"kernel": kernel, "cwd": folder, "project": folder})
        session = info["id"]
        d.call("subscribe", {"session": session})

        def quick(request):
            return d.call("quick_run", {"session": session, "project": folder, "request": request})

        quick({"action": "sc_read", "samples": samples})
        table = os.path.join(out, f"{name}-{key}-cells.rds")
        setup = f'''options(sandhill.quality.as_it_is = {"TRUE" if as_it_was else "FALSE"})
suppressMessages(trace("RunCellQC", where = asNamespace("scop"), print = FALSE,
  exit = quote(saveRDS(returnValue()[[]], {json.dumps(table)}))))
invisible(NULL)'''
        d.run(session, setup, quiet=True)
        stop, waits = threading.Event(), []
        pinger = threading.Thread(target=pings, args=(sock, stop, waits), daemon=True)
        pinger.start()
        result, ms, _ = quick({"action": "sc_quality", "samples": samples, "cutoffs": {},
                               "output": "results/sc_filtered.rds"})
        stop.set()
        pinger.join(timeout=5)
        d.run(session, 'suppressMessages(untrace("RunCellQC", where = asNamespace("scop")))', quiet=True)
        facts = result.get("facts", {}).get("samples", [])
        report[key] = {
            "seconds": ms / 1000,
            "cells": sum(s.get("cells", 0) for s in facts),
            "kept": sum(s.get("kept", 0) for s in facts),
            "doublets": sum(s.get("doublets") or 0 for s in facts),
            "slowest_ping_ms": max(waits) if waits else None,
            "pings": len(waits),
            "table": table,
            "object": os.path.join(folder, "results/sc_filtered.rds"),
        }
        print(f"{name}, {label}: {ms / 1000:.1f} s; {report[key]['cells']} cells, "
              f"{report[key]['kept']} kept, {report[key]['doublets']} doublets; "
              f"{len(waits)} new connections answered, the slowest in {max(waits) if waits else 0:.1f} ms",
              flush=True)
        compare_session = session
        if as_it_was:
            d.call("shutdown", {"session": session})
    b, a = report["before"], report["after"]
    code = f'''b <- readRDS({json.dumps(b["table"])}); a <- readRDS({json.dumps(a["table"])})
ob <- readRDS({json.dumps(b["object"])}); oa <- readRDS({json.dumps(a["object"])})
cat("\\nVERDICT",
    "cells", nrow(b), nrow(a),
    "; every column of the per-cell table identical:", identical(b, a),
    "; doublet scores identical:", identical(b$db.scDblFinder_score, a$db.scDblFinder_score),
    "; doublet classes identical:", identical(as.character(b$db.scDblFinder_class), as.character(a$db.scDblFinder_class)),
    "; doublets:", sum(b$db.scDblFinder_class == "doublet"), sum(a$db.scDblFinder_class == "doublet"),
    "; the same cells kept:", identical(colnames(ob), colnames(oa)),
    "; the kept cells' table identical:", identical(ob[[]], oa[[]]), "\\n")'''
    verdict = d.run(compare_session, code, quiet=True)["text"]
    print(verdict[verdict.find("VERDICT"):].strip(), flush=True)
    d.call("shutdown", {"session": compare_session})
    report["verdict"] = verdict[verdict.find("VERDICT"):].strip()
    with open(os.path.join(out, f"{name}-gate.json"), "w") as f:
        json.dump(report, f, indent=1)


if __name__ == "__main__":
    main()
