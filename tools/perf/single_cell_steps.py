#!/usr/bin/python3 -I
"""Times the single-cell (R) Guide's first steps through a test sandhilld.

    /usr/bin/python3 -I tools/perf/single_cell_steps.py SOCKET KERNEL PARENT NAME MATRIX...

Each MATRIX is a Cell Ranger matrix folder (human data). Makes the
analysis `PARENT/NAME` as Welcome does (`guided_create`, which copies the
matrices in and leaves the originals alone), then sends the requests the
Guide sends: sc_read, sc_quality and sc_cluster. Prints milliseconds.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from daemonclient import Daemon  # noqa: E402


def main():
    sock, kernel, parent, name = sys.argv[1:5]
    inputs = sys.argv[5:]
    d = Daemon(sock)
    folder, ms, _ = d.call("guided_create", {
        "kind": "single-cell", "parent": parent, "name": name, "inputs": inputs})
    print(f"guided_create (copies {len(inputs)} matrices): {ms:.0f} ms")
    analysis, ms, _ = d.call("guided_read", {"project": folder})
    samples = [{"name": i["sample"], "path": i["file"]} for i in analysis["inputs"] if i.get("sample")]
    print(f"{len(samples)} samples")
    info, ms, _ = d.call("start_session", {"kernel": kernel, "cwd": folder, "project": folder})
    session = info["id"]

    def run(label, request):
        try:
            result, ms, _ = d.call(
                "quick_run", {"session": session, "project": folder, "request": request})
        except RuntimeError as err:
            print(f"  {label}: FAILED {str(err)[:400]}")
            return None
        print(f"  {label}: {ms / 1000:.1f} s")
        return result

    got = run("sc_read (Your samples)", {"action": "sc_read", "samples": samples})
    if got:
        cells = sum(s.get("cells", 0) for s in got.get("facts", {}).get("samples", []))
        print(f"  cells read: {cells}")
    run("sc_quality (Quality check)", {
        "action": "sc_quality", "samples": samples, "cutoffs": {},
        "output": "results/sc_filtered.rds"})
    run("sc_cluster (Clusters)", {
        "action": "sc_cluster", "input": "results/sc_filtered.rds",
        "settings": {"integrate": len(samples) > 1}, "output": "results/sc_clustered.rds"})
    run("sc_cluster again, same session", {
        "action": "sc_cluster", "input": "results/sc_filtered.rds",
        "settings": {"integrate": len(samples) > 1}, "output": "results/sc_clustered.rds"})
    d.call("shutdown", {"session": session})


if __name__ == "__main__":
    main()
