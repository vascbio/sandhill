"""Stand-in for sandhill-imaging's reader: answers what the image steps ask
with made-up numbers that depend on the field's name only, so a step run
twice is given the same. It opens no picture. A blot's figure it leaves
half drawn, unless a test says how many of its two requests end well."""
import json
from pathlib import Path
import sys
import time

asked = json.load(sys.stdin)
task = asked.get("task")


def cells(field):
    return 120 + 7 * int(field["id"].lstrip("f"))


# A test holds a run for as long as it needs, by this file beside the script.
while Path(__file__).with_name("hold-images").exists():
    time.sleep(0.05)

if task == "quality":
    answer = [dict(field=field["id"], error=None, focus=-2.0 - i / 100, objects=80, hits=0,
                   channels=[dict(saturated=0.0, dim=0.6, corner=0.95, background=100.0)
                             for _ in field["planes"]])
              for i, field in enumerate(asked["fields"])]
elif task == "find_cells":
    field, folder = asked["field"], Path(asked["output"])
    folder.mkdir(parents=True, exist_ok=True)
    for name in ("cells.tif", "nuclei.tif"):
        (folder / name).write_bytes(f"{name} of {field['id']}".encode())
    answer = dict(cells=cells(field), autofluorescence=0, background={"1": 100.0},
                  diameter_um=9.5, runtime_version="stand-in")
elif task == "check_cell_data":
    answer = dict(bleed_through=[], few_cells=[])
elif task == "report_fields":
    # The first field of each group.
    first = {row["group"]: row["field"] for row in reversed(asked["candidates"])}
    answer = sorted(first.values())
elif task == "paper_panels":
    answer = dict(files=[], scale_um=20)
else:
    action = asked.get("action")
    answer = dict(error=f"The stand-in reader has no {task or action}.")
    names = {"figure": dict(png="blot-figure.png", pdf="blot-figure.pdf", tiff="blot-figure.tif"),
             "uncropped": dict(pdf="uncropped-blots.pdf", originals="originals.tsv")}.get(action)
    if names:
        out = Path(asked["out"])
        out.mkdir(parents=True, exist_ok=True)
        files = {kind: str(out / name) for kind, name in names.items()}
        draws = Path(__file__).with_name("draw-blots")
        well = draws.read_text().split() if draws.exists() else []
        for file in files.values():
            Path(file).write_text("new" if action in well else "ne")
            if action not in well:
                break
        else:
            answer = dict(files=files, strips=[]) if action == "figure" else files
json.dump(answer, sys.stdout)
