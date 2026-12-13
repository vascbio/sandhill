#!/usr/bin/python3 -I
"""Runs a pipeline through a test sandhilld on a Linux server, as the Guide
does, to time it: phase 2 of docs/design/performance-plan.md.

The server's ssh name comes from SANDHILL_PERF_HOST and is never written
down here. Everything lives in one test folder on the server (make it with
mktemp, on the disk the run should use, and delete it afterwards). Each run
has a name and its own home inside that folder, so the installed Sandhill
on the server, its daemon and its folder are never used; they are only
read, to copy the pinned tools, the tools' images and the reference
sources, so that nothing is downloaded or installed. The aligner's index
is not copied: the run builds it, as the plan's gate says.

    export SANDHILL_PERF_HOST=<ssh name>
    P=tools/perf/server_run.py
    /usr/bin/python3 -I $P setup  <test folder> <run> <sandhilld built for Linux>
    /usr/bin/python3 -I $P atac   <test folder> <run> <folder of FASTQ files> [--work <folder>] [--cores N]
    /usr/bin/python3 -I $P state  <test folder> <run>
    /usr/bin/python3 -I $P wait   <test folder> <run>
    /usr/bin/python3 -I $P call   <test folder> <run> <method> [<params as JSON>]

`atac` makes a Bulk ATAC-seq analysis from the reads (groups and
replicates as Sandhill suggests them from the names), prints the review
with the files it will run, and starts it. `--work` is Change…'s "Where
the work folder goes"; `--cores` its "Cores to use". `wait` returns when
the run has ended and prints Nextflow's own trace file's place.
"""
import json
import os
import subprocess
import sys
import time

SETUP = r"""
set -euo pipefail
D="$1"; N="$2"; S="$HOME/.sandhill"; H="$D/home-$N"
[ -e "$H" ] && { echo "there is already a run called $N"; exit 1; }
mkdir -p "$H/.sandhill/environment" "$H/.sandhill/references" "$D/bin-$N"
cp -a "$S/environment/nextflow-tools" "$H/.sandhill/environment/"
cp -a "$S/references/images" "$H/.sandhill/references/"
for release in "$S"/references/*/; do
  name=$(basename "$release")
  [ "$name" = images ] && continue
  [ -f "$release/sources.json" ] || continue
  mkdir -p "$H/.sandhill/references/$name"
  cp -a "$release/sources" "$release/sources.json" "$release/.sandhill-reference" "$H/.sandhill/references/$name/"
  sed -i "s#$S#$H/.sandhill#g" "$H/.sandhill/references/$name/sources.json"
done
rm -f "$H/.sandhill/environment/nextflow-tools/nextflow-home/sandhill-inputs/"*-samplesheet.csv
du -sh "$H"
"""


def host():
    name = os.environ.get("SANDHILL_PERF_HOST")
    if not name:
        sys.exit("Set SANDHILL_PERF_HOST to the server's ssh name.")
    return name


def ssh(command, **more):
    return subprocess.run(["ssh", "-o", "BatchMode=yes", host(), command], **more)


def call(folder, run, method, params=None, timeout=900):
    """One call to the run's test daemon, which is started if it isn't up."""
    line = (
        "exec env -u XDG_RUNTIME_DIR -u XDG_STATE_HOME -u XDG_DATA_HOME -u XDG_CONFIG_HOME -u XDG_CACHE_HOME"
        f" -u SANDHILL_STATE_DIR -u SANDHILL_SOCKET HOME={folder}/home-{run} {folder}/bin-{run}/sandhilld attach --start"
    )
    message = {"id": 1, "method": method}
    if params is not None:
        message["params"] = params
    proc = subprocess.Popen(
        ["ssh", "-o", "BatchMode=yes", host(), line],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    )
    try:
        proc.stdin.write((json.dumps(message) + "\n").encode())
        proc.stdin.flush()
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            line = proc.stdout.readline()
            if not line:
                break
            try:
                got = json.loads(line)
            except ValueError:
                continue
            if got.get("type") == "response" and got.get("id") == 1:
                if "error" in got:
                    raise RuntimeError(f"{method}: {got['error']}")
                return got.get("result")
        raise RuntimeError(f"{method}: no answer. {proc.stderr.read().decode()[-600:]}")
    finally:
        try:
            proc.stdin.close()
        except OSError:
            pass
        proc.kill()
        proc.wait()


def setup(folder, run, daemon):
    done = ssh(f"bash -s -- {folder} {run}", input=SETUP.encode())
    if done.returncode:
        sys.exit(done.returncode)
    subprocess.run(["scp", "-q", "-o", "BatchMode=yes", daemon, f"{host()}:{folder}/bin-{run}/sandhilld"], check=True)
    ssh(f"chmod +x {folder}/bin-{run}/sandhilld", check=True)
    review = call(folder, run, "plan_pipeline_tools")
    print("the pipeline's tools in the copied home:", "ready" if not review.get("differences") and review.get("installed") is None else "see below")


def project_of(folder, run):
    return f"{folder}/run-{run}/analysis"


def atac(folder, run, reads, work=None, cores=None):
    found = call(folder, run, "find_reads", {"folder": reads})
    samples = [s for s in found["samples"] if s.get("included", True)]
    suggested = call(folder, run, "suggest_atac_groups", {"samples": samples, "sample_sheet": None})
    assignments = suggested["assignments"] if isinstance(suggested, dict) else suggested
    ssh(f"mkdir -p {folder}/run-{run}", check=True)
    project = call(folder, run, "create_atac_reads", {
        "parent": f"{folder}/run-{run}", "name": "analysis",
        "selection": {"organism": "human", "samples": samples, "sample_sheet": None},
        "assignments": assignments,
    })
    print("analysis:", project)
    for a in assignments:
        print(f"  {a['sample']}: group {a['group']}, replicate {a['replicate']}")
    if work:
        call(folder, run, "set_pipeline_work_folder", {"folder": work})
    options = {"cores": cores} if cores else {}
    plan = call(folder, run, "plan_pipeline", {"project": project, "options": options})
    print(f"processors: {plan['cores_to_use']} of {plan['device_cores']}; memory to use: {plan['memory_to_use_bytes'] / 1e9:.1f} GB")
    print("work folder:", plan["work_folder"])
    print("tools:", plan["tools"]["state"], "| images to get:", sum(1 for i in plan["pipeline"]["images"] if not i["ready"]),
          "| to download:", plan["download_bytes"], "bytes")
    if plan["problems"]:
        sys.exit("The review has problems: " + json.dumps(plan["problems"]))
    for file in plan["files"]:
        print(f"----- {file['path']}\n{file['text']}")
    state = call(folder, run, "start_pipeline", {"project": project, "review": plan["review"]})
    print("started:", state.get("stage"))


def state(folder, run):
    got = call(folder, run, "pipeline_state", {"project": project_of(folder, run)})
    print(json.dumps({key: got.get(key) for key in ("stage", "elapsed_seconds", "completed_samples", "failures")}))
    print("  " + ", ".join(f"{s.get('sample')}: {s.get('stage')}" for s in got.get("samples", [])))
    return got


def wait(folder, run):
    while True:
        got = call(folder, run, "pipeline_state", {"project": project_of(folder, run)})
        if got.get("stage") in ("done", "stopped", "failed"):
            print(json.dumps({key: got.get(key) for key in ("stage", "elapsed_seconds", "completed_samples", "failures")}))
            ssh(f"ls {project_of(folder, run)}/results/pipeline/pipeline_info/execution_trace_*.txt")
            return got
        time.sleep(120)


def main():
    args = sys.argv[1:]
    if len(args) < 3:
        sys.exit(__doc__)
    command, folder, run, rest = args[0], args[1], args[2], args[3:]
    if command == "setup":
        setup(folder, run, rest[0])
    elif command == "atac":
        work = rest[rest.index("--work") + 1] if "--work" in rest else None
        cores = int(rest[rest.index("--cores") + 1]) if "--cores" in rest else None
        atac(folder, run, rest[0], work, cores)
    elif command == "state":
        state(folder, run)
    elif command == "wait":
        wait(folder, run)
    elif command == "call":
        print(json.dumps(call(folder, run, rest[0], json.loads(rest[1]) if len(rest) > 1 else None), indent=1))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
