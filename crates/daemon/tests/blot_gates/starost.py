"""Starost's Figure 1E-F blots (phase 4's correlation gate), measured as a
person would: on each of the 14 ChemiDoc pictures the authors measured,
the lanes Sandhill finds, or "How Many Lanes?" with 13 lanes and the ends
a person drags (read off each picture by eye on 2026-12-09, contrast
raised, where Sandhill found another count); then the band clicked in the
EGF MedGC lane (lane 2) at its strongest row, followed into every lane,
and measured under the profile and around the box. Nothing here was
changed after seeing the authors' numbers. The EGFR and pEGFR blots are
measured once more with The whole band (Q1141, built after the first
run), the person's choice for a broad band and the only change. Usage: python -IB starost.py
<python> <blots.py> <starost folder>; prints one JSON line."""
import json
import subprocess
import sys
from pathlib import Path

import numpy as np
import tifffile
from scipy import ndimage

python, measurer, root = sys.argv[1], sys.argv[2], Path(sys.argv[3])
folder = root / "Figure 1" / "Figure 1E-F HeLa EGF wort siG3 siM18A"
# The experiment's folder, the protein as the authors' sheet names it, the
# picture, and the ends dragged by hand (None where Sandhill's 13 lanes
# stand). Experiment 3's p-EGFR is the only pEGFR picture of that day and
# is ImageJ's stretched copy, not the ChemiDoc's file.
BLOTS = [
    ("Blots JB 13-apr-24", "GAPDH", "GAPDH.raw16.tif", (428, 889)),
    ("Blots JB 13-apr-24", "pEGFR Y1068", "p-EGFR.raw16.tif", (848, 1767)),
    ("Blots JB 13-apr-24", "Total EGFR", "Total EGFR.raw16.tif", None),
    ("Blots JB 13-apr-24", "pAKT S473", "pAKT.raw16.tif", (423, 886)),
    ("Blots JB 13-apr-24", "Total AKT", "PAN-AKT.raw16.tif", None),
    ("Blots JB 30-jun-24", "pEGFR Y1068", "p-EGFR.raw16 2.tif", (488, 926)),
    ("Blots JB 30-jun-24", "Total EGFR", "Total EGFR.raw16.tif", None),
    ("Blots JB 30-jun-24", "pAKT S473", "p-AKT.raw16.tif", (454, 895)),
    ("Blots JB 30-jun-24", "Total AKT", "PAN-AKT.raw16.tif", (1241, 2141)),
    ("Blots JB 12-Sep-24", "GAPDH", "GAPDH.raw16.tif", (423, 887)),
    ("Blots JB 12-Sep-24", "pEGFR Y1068", "p-EGFR.raw16.tif", (358, 783)),
    ("Blots JB 12-Sep-24", "Total EGFR", "Total-EGFR.raw16 2.tif", None),
    ("Blots JB 12-Sep-24", "pAKT S473", "p-AKT.raw16.tif", (869, 1772)),
    ("Blots JB 12-Sep-24", "Total AKT", "PAN-AKT.raw16.tif", (915, 1817)),
]


def call(request):
    run = subprocess.run([python, "-IB", measurer], input=json.dumps(request), capture_output=True, text=True)
    reply = json.loads(run.stdout)
    assert "error" not in reply, (reply, run.stderr[-800:])
    return reply


def click(path, lane):
    """Where a person clicks the band: the strongest row in the lane's
    middle (light bands on dark, as the ChemiDoc saves them)."""
    picture = tifffile.imread(path).astype(float)
    width = lane["right"] - lane["left"]
    middle = picture[:, int(lane["left"] + width * 0.2):int(lane["right"] - width * 0.2) + 1]
    return int(np.argmax(ndimage.gaussian_filter1d(middle.mean(axis=1), 3)))


out = []
for day, protein, name, ends in BLOTS:
    path = folder / day / name
    item = {"id": name, "path": str(path)}
    found = call({"action": "lanes", "pictures": [item]})
    lanes = found["lanes"]
    slant = found["slant"]
    if ends:
        by_hand = call({"action": "lanes", "pictures": [item], "count": 13, "ends": list(ends)})
        lanes, slant = by_hand["lanes"], by_hand["slant"]
    lanes = [{"left": a, "right": b, "holds": "sample"} for a, b in lanes]
    row = click(path, lanes[1])
    blot = {"day": day, "protein": protein, "file": name, "found": len(found["lanes"]),
            "hand": ends is not None, "lanes": len(lanes), "click": row}
    # EGFR's band is broad: after Q1141 the person also chooses The whole
    # band for it (and for pEGFR), the only change.
    ways = [("", False)] + ([("whole", True)] if "EGFR" in protein else [])
    for key, whole in ways:
        into = blot.setdefault(key, {}) if key else blot
        for background in ("profile", "box"):
            bands = call({"action": "bands", "pictures": [item], "lanes": lanes, "slant": slant,
                          "asks": [{"picture": name, "lane": 1, "row": row, "band": 0, "whole": whole}],
                          "background": background})["bands"]
            bands.sort(key=lambda b: b["lane"])
            into[background] = {
                "volumes": [b["volume"] for b in bands],
                "below_noise": [b["lane"] + 1 for b in bands if b["below_noise"]],
                "below_tenth": [b["lane"] + 1 for b in bands if b["below_tenth"]],
                "saturated": [b["lane"] + 1 for b in bands if b["saturated"]],
                "rows": [b["bottom"] - b["top"] + 1 for b in bands],
                "joined_above": [b["lane"] + 1 for b in bands if b.get("joined_above")],
                "joined_below": [b["lane"] + 1 for b in bands if b.get("joined_below")],
                "faint": [b["lane"] + 1 for b in bands if b["faint"]],
            }
    out.append(blot)
print(json.dumps({"blots": out}))
