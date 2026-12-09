"""Lewis's faint band (the faint mark, Q1046 and Q1140): on each of the four 16-bit blots
the c-Myc band is clicked in the first tet-free lane, as a person would, and
followed into the others; β-actin, clicked there too, shows where each
lane's c-Myc should sit (about 110 rows above it). Lanes 1 and 5 are 0
hours, 3 and 7 are 24 hours, 4 and 8 tet-free. Usage: python -IB lewis.py <python> <blots.py> <lewis
folder>; prints one JSON line."""
import json
import subprocess
import sys
from pathlib import Path

import numpy as np
import tifffile
from scipy import ndimage

python, measurer, folder = sys.argv[1], sys.argv[2], Path(sys.argv[3])


def call(request):
    run = subprocess.run([python, "-IB", measurer], input=json.dumps(request), capture_output=True, text=True)
    reply = json.loads(run.stdout)
    assert "error" not in reply, (reply, run.stderr[-800:])
    return reply


zero, h24, free = (0, 4), (2, 6), (3, 7)
out = {"lanes": [], "zero_flagged": 0, "wrong": [], "rows": [], "gaps": []}
for blot, name in [(1, "Protocol 1- BLOT1 raw image 15min exposure.tif"),
                   (2, "Protocol 1- BLOT2 raw image 5min exposure.tif"),
                   (3, "Protocol 1- BLOT3 raw image 5min exposure.tif"),
                   (4, "Protocol 1- BLOT4 raw image 5min exposure.tif")]:
    item = {"id": name, "path": str(folder / "Blot Images" / name)}
    found = call({"action": "lanes", "pictures": [item]})
    lanes = [{"left": a, "right": b, "holds": "sample"} for a, b in found["lanes"]]
    out["lanes"].append(len(lanes))
    if len(lanes) == 9:
        lanes[8]["holds"] = "not-used"  # phase 0: lane 9 holds nothing
    picture = tifffile.imread(item["path"]).astype(float)
    left, right = lanes[3]["left"], lanes[3]["right"]
    width = right - left
    profile = ndimage.gaussian_filter1d(picture[:, int(left + width / 10): int(right - width / 10)].mean(axis=1), 3)
    actin = int(np.argmax(profile))
    myc = int(actin - 250 + np.argmax(profile[actin - 250: actin - 40]))
    bands = call({"action": "bands", "pictures": [item], "lanes": lanes, "slant": found["slant"],
                  "asks": [{"picture": name, "lane": 3, "row": myc, "band": 0},
                           {"picture": name, "lane": 3, "row": actin, "band": 1}],
                  "background": "profile"})["bands"]
    actins = {b["lane"]: b["peak"] for b in bands if b["band"] == 1}
    for band in [b for b in bands if b["band"] == 0]:
        lane = band["lane"]
        out["gaps"].append(actins[lane] - band["peak"])
        out["rows"].append([blot, lane + 1, band["peak"], band["faint"]])
        if lane in zero and band["faint"]:
            out["zero_flagged"] += 1
        if (lane in h24 or lane in free) and band["faint"]:
            out["wrong"].append([blot, lane + 1])
print(json.dumps(out))
