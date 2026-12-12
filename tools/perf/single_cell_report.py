#!/usr/bin/python3 -I
"""Times the single-cell (R) Guide's report through a test sandhilld.

    /usr/bin/python3 -I tools/perf/single_cell_report.py SOCKET KERNEL PARENT NAME RENDERS \
        [--sheet SAMPLES.csv] [--cells CELLS.tsv.gz] MATRIX...

Each MATRIX is a Cell Ranger matrix folder (human data). Runs the whole
Guide as the app does, each step with the app's own defaults, and keeps
the record the app keeps (`guided_save`): Your samples, Quality check,
Clusters, Markers, Name the clusters and, with a sheet that gives two
conditions (columns sample, condition; the first condition named is the
reference), Compare conditions and Pathways. Then it writes the report
(`guided_report`) and makes its HTML page RENDERS times, timing each.

--cells names each cluster by its cells' most common label in a table
with the columns sample, barcode and cell_type (Kang 2018's authors'
labels); without it the clusters are named "Cluster 1", "Cluster 2", ...

It also says whether making the page changed any file under results/
(by SHA-256, before and after), and how many of the figures the steps
saved are in the page as the very same bytes.

Prints seconds. The project is left in PARENT/NAME for looking at.
"""
import base64
import csv
import hashlib
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from daemonclient import Daemon  # noqa: E402

VOTE = r"""
local({
  meta <- readRDS("results/sc_clustered.rds")[[]]
  labels <- read.delim(gzfile(%s), colClasses = "character")
  i <- match(rownames(meta), paste(labels$sample, labels$barcode, sep = "_"))
  votes <- table(meta$cluster, labels$cell_type[i])
  cat(jsonlite::toJSON(lapply(seq_len(nrow(votes)), function(i)
    list(cluster = rownames(votes)[i], name = colnames(votes)[which.max(votes[i, ])])),
    auto_unbox = TRUE))
})
"""


def fingerprints(folder):
    """SHA-256 of every file under results/."""
    found = {}
    for where, _, files in os.walk(os.path.join(folder, "results")):
        for name in files:
            path = os.path.join(where, name)
            with open(path, "rb") as f:
                found[os.path.relpath(path, folder)] = hashlib.sha256(f.read()).hexdigest()
    return found


def main():
    args = sys.argv[1:]
    sheet = cells = None
    while "--sheet" in args or "--cells" in args:
        for flag in ("--sheet", "--cells"):
            if flag in args:
                i = args.index(flag)
                value = args[i + 1]
                del args[i:i + 2]
                if flag == "--sheet":
                    sheet = value
                else:
                    cells = value
    sock, kernel, parent, name, renders = args[:5]
    inputs = args[5:]
    d = Daemon(sock)
    create = {"kind": "single-cell", "parent": parent, "name": name, "inputs": inputs}
    conditions, of = [], {}
    if sheet:
        create["sheet"] = sheet
        with open(sheet, newline="") as f:
            for row in csv.DictReader(f):
                of[row["sample"]] = row["condition"]
                if row["condition"] not in conditions:
                    conditions.append(row["condition"])
    folder, _, _ = d.call("guided_create", create)
    d.call("trust_folder", {"path": folder})
    analysis, _, _ = d.call("guided_read", {"project": folder})
    samples = []
    for i in analysis["inputs"]:
        if i.get("sample"):
            sample = {"name": i["sample"], "path": i["file"]}
            if sheet:
                sample["condition"] = of[i["sample"]]
            samples.append(sample)
    print(f"{len(samples)} samples; conditions: {', '.join(conditions) or 'none'}")
    info, _, _ = d.call("start_session", {"kernel": kernel, "cwd": folder, "project": folder})
    session = info["id"]
    d.call("subscribe", {"session": session})
    total = 0.0
    figures = 0

    def step(step_id, label, request, outputs):
        """Runs one step and records it as the app does."""
        nonlocal total, figures
        result, ms, _ = d.call("quick_run", {
            "session": session, "project": folder, "request": request, "guided_step": step_id})
        if result.get("problem"):
            raise RuntimeError(f"{label}: {result['problem']['message'][:600]}")
        total += ms
        facts = result.get("facts") or {}
        drawn = result.get("figures") or []
        figures += len(drawn)
        print(f"  {label}: {ms / 1000:.1f} s, {len(drawn)} figures saved")
        record = next(s for s in analysis["steps"] if s["id"] == step_id)
        checks = facts.get("checks") or []
        record["checks"] = checks
        record["status"] = "warning" if any(c["outcome"] == "warning" for c in checks) else "done"
        record["requests"] = [request]
        if result.get("sentence"):
            record["sentence"] = result["sentence"]
        if isinstance(facts.get("methods"), str):
            record["methods"] = facts["methods"]
        record["outputs"] = list(outputs) + list(facts.get("outputs") or []) + [f["file"] for f in drawn]
        record["figures"] = drawn
        record["facts"] = facts
        record["last_run_ms"] = round(ms)
        return result

    print("the steps, in a new R session:")
    step("samples", "Your samples", {"action": "sc_read", "samples": samples}, [])
    step("quality", "Quality check", {
        "action": "sc_quality", "samples": samples, "cutoffs": {},
        "output": "results/sc_filtered.rds"}, ["results/sc_filtered.rds"])
    clustered = step("clusters", "Clusters", {
        "action": "sc_cluster", "input": "results/sc_filtered.rds",
        "settings": {"integrate": len(samples) > 1},
        "output": "results/sc_clustered.rds"}, ["results/sc_clustered.rds"])
    step("markers", "Markers", {
        "action": "sc_markers", "input": "results/sc_clustered.rds", "table": "sc_markers"},
        ["results/sc_markers.csv"])
    if cells:
        said = d.run(session, VOTE % json.dumps(cells), quiet=True)["text"]
        names = json.loads(said[said.index("["):])
    else:
        names = [{"cluster": str(c["cluster"]), "name": f"Cluster {c['cluster']}"}
                 for c in clustered["facts"]["clusters"]]
    print(f"  {len(names)} clusters, {len({n['name'] for n in names})} names")
    step("names", "Name the clusters", {
        "action": "sc_names", "input": "results/sc_clustered.rds", "names": names,
        "output": "results/sc_named.rds"},
        ["results/sc_cluster_names.csv", "results/sc_named.rds"])
    if len(conditions) >= 2:
        step("compare", "Compare conditions", {
            "action": "sc_compare", "input": "results/sc_named.rds",
            "directory": "results/pseudobulk", "samples": samples,
            "conditions": conditions, "output": "results/sc_compared.rds"}, [])
        step("pathways", "Pathways", {
            "action": "sc_pathways", "input": "results/sc_compared.rds",
            "organism": "human", "directory": "results/pathways"}, [])
    print(f"  all steps: {total / 1000:.1f} s, {figures} figures saved")
    d.call("guided_save", {"project": folder, "analysis": analysis})

    written, ms, _ = d.call("guided_report", {"project": folder, "render": False})
    print(f"Write the Report ({written['file']}): {ms / 1000:.2f} s")
    times = []
    before = fingerprints(folder)
    page = None
    for _ in range(int(renders)):
        made, ms, _ = d.call("guided_report", {"project": folder, "render": True})
        times.append(ms / 1000)
        page = os.path.join(folder, made["rendered"])
        print(f"Make the HTML ({made['rendered']}, {os.path.getsize(page) / 1e6:.1f} MB): {ms / 1000:.1f} s")
    if times:
        print(f"Make the HTML, {len(times)} runs: {' '.join(f'{t:.2f}' for t in times)} s")
        after = fingerprints(folder)
        changed = sorted(f for f in set(before) | set(after) if before.get(f) != after.get(f))
        print(f"files under results/ changed by making the page: {len(changed)} of {len(after)}"
              + (f" ({', '.join(changed[:8])}{', ...' if len(changed) > 8 else ''})" if changed else ""))
        with open(page, "rb") as f:
            html = f.read()
        saved = [f["file"] for s in analysis["steps"] for f in s.get("figures") or []]
        same = 0
        for file in saved:
            with open(os.path.join(folder, file), "rb") as f:
                same += base64.b64encode(f.read()) in html
        print(f"saved figures in the page as the same bytes: {same} of {len(saved)}; "
              f"pictures in the page: {html.count(b'data:image/png;base64,')}")
    d.call("shutdown", {"session": session})
    print(f"project: {folder}")


if __name__ == "__main__":
    main()
