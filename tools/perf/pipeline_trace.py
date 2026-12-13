#!/usr/bin/python3 -I
"""Reads a pipeline run's Nextflow trace (results/pipeline/pipeline_info/
execution_trace_*.txt, as Sandhill asks for it: raw numbers) and says where
the run's time went: each kind of step, how many ran at once, what they
asked for and what they used, and what they read from and wrote to disk.

    /usr/bin/python3 -I tools/perf/pipeline_trace.py <trace.txt> [<trace.txt> ...]

With several traces it prints each and then the steps side by side.
"""
import collections
import csv
import sys


def number(value):
    try:
        return float(value)
    except (TypeError, ValueError):
        return 0.0


def read(path):
    with open(path, newline="") as handle:
        rows = list(csv.DictReader(handle, delimiter="\t"))
    return [row for row in rows if row.get("status") in ("COMPLETED", "CACHED")]


def clock(minutes):
    minutes = int(round(minutes))
    return f"{minutes // 60} h {minutes % 60:02d} min"


def summary(rows):
    start = min(number(r["submit"]) for r in rows)
    end = max(number(r["complete"]) for r in rows)
    steps = collections.OrderedDict()
    for row in sorted(rows, key=lambda r: number(r["start"])):
        steps.setdefault(row["process"].split(":")[-1], []).append(row)
    table = []
    for name, group in steps.items():
        real = [number(r["realtime"]) / 60000 for r in group]
        table.append({
            "step": name,
            "tasks": len(group),
            "cpus": int(number(group[0]["cpus"])),
            "asked_gb": number(group[0]["memory"]) / 2**30,
            "minutes": sum(real),
            "longest": max(real),
            "peak_gb": max(number(r["peak_rss"]) for r in group) / 1e9,
            "busy": sum(number(r["realtime"]) * number(r.get("%cpu")) / 100 for r in group) / max(1.0, sum(number(r["realtime"]) for r in group)),
            "read_gb": sum(number(r.get("read_bytes")) for r in group) / 1e9,
            "write_gb": sum(number(r.get("write_bytes")) for r in group) / 1e9,
            "from": (min(number(r["start"]) for r in group) - start) / 60000,
            "to": (max(number(r["complete"]) for r in group) - start) / 60000,
        })
    events = []
    for row in rows:
        asked = (int(number(row["cpus"])), number(row["memory"]), number(row["peak_rss"]))
        events.append((number(row["start"]), 1, asked))
        events.append((number(row["complete"]), -1, asked))
    events.sort(key=lambda e: (e[0], e[1]))
    running = cpus = memory = rss = 0
    most = {"tasks": 0, "cpus": 0, "asked_gb": 0.0, "peak_gb": 0.0}
    last, cpu_time = start, 0.0
    for at, step, (c, m, p) in events:
        cpu_time += cpus * (at - last)
        last = at
        running += step
        cpus += step * c
        memory += step * m
        rss += step * p
        most["tasks"] = max(most["tasks"], running)
        most["cpus"] = max(most["cpus"], cpus)
        most["asked_gb"] = max(most["asked_gb"], memory / 2**30)
        most["peak_gb"] = max(most["peak_gb"], rss / 1e9)
    span = (end - start) / 60000
    used = sum(number(r["realtime"]) * number(r.get("%cpu")) / 100 for r in rows) / max(1.0, end - start)
    return {
        "minutes": span,
        "tasks": len(rows),
        "table": table,
        "most": most,
        "asked_on_average": cpu_time / max(1.0, end - start),
        "busy_on_average": used,
        "has_use": any(r.get("%cpu") for r in rows),
        "read_gb": sum(number(r.get("read_bytes")) for r in rows) / 1e9,
        "write_gb": sum(number(r.get("write_bytes")) for r in rows) / 1e9,
    }


def show(path, s):
    print(f"\n{path}")
    print(f"  first step to last: {clock(s['minutes'])} ({s['minutes']:.1f} min), {s['tasks']} steps finished")
    m = s["most"]
    print(f"  most at once: {m['tasks']} steps, {m['cpus']} processors asked, {m['asked_gb']:.0f} GB asked, {m['peak_gb']:.1f} GB of the steps' own peaks added up")
    print(f"  processors asked for, on average over the run: {s['asked_on_average']:.1f}")
    if s["has_use"]:
        print(f"  processors busy, on average over the run: {s['busy_on_average']:.1f}")
        print(f"  read from disk {s['read_gb']:.0f} GB, written {s['write_gb']:.0f} GB")
    print(f"  {'step':44} {'n':>3} {'cpu':>3} {'ask GB':>6} {'min in all':>10} {'longest':>7} {'peak GB':>7} {'busy':>5} {'read GB':>7} {'wrote GB':>8}  from-to (min)")
    for row in s["table"]:
        if row["minutes"] < 0.05 and row["peak_gb"] < 1:
            continue
        print(f"  {row['step']:44} {row['tasks']:3d} {row['cpus']:3d} {row['asked_gb']:6.0f} {row['minutes']:10.1f} {row['longest']:7.1f} {row['peak_gb']:7.1f} {row['busy']:5.1f} {row['read_gb']:7.1f} {row['write_gb']:8.1f}  {row['from']:5.1f}-{row['to']:5.1f}")


def main():
    paths = sys.argv[1:]
    if not paths:
        sys.exit(__doc__)
    all_runs = []
    for path in paths:
        s = summary(read(path))
        show(path, s)
        all_runs.append(s)
    if len(all_runs) > 1:
        names = []
        for s in all_runs:
            for row in s["table"]:
                if row["step"] not in names:
                    names.append(row["step"])
        print("\nminutes of work in each step (all its tasks), run by run; then when its last task ended")
        for name in names:
            cells = []
            for s in all_runs:
                row = next((r for r in s["table"] if r["step"] == name), None)
                cells.append(f"{row['minutes']:7.1f} (to {row['to']:5.1f})" if row else f"{'none':>18}")
            if any("none" not in c and float(c.split()[0]) >= 0.5 for c in cells) or any("none" in c for c in cells):
                print(f"  {name:44} " + "   ".join(cells))
        print(f"  {'first step to last':44} " + "   ".join(f"{s['minutes']:7.1f}{'':11}" for s in all_runs))


if __name__ == "__main__":
    main()
