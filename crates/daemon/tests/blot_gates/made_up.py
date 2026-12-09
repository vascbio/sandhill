"""The made-up pictures' gate (docs/design/western-qpcr-plan.md, section
19): bands of known light on a flat, a sloped and an uneven ground, a
saturated band, lanes at a slant with a marker, bands that lean, faint
bands, LI-COR's float16, a dark-band 8-bit copy and equal colours with a
transparency layer. They carry no species. Usage: python -IB made_up.py
<python> <blots.py> <empty folder>; prints one JSON line."""
import json
import subprocess
import sys
from pathlib import Path

import numpy as np
import tifffile

python, measurer, out = sys.argv[1], sys.argv[2], Path(sys.argv[3])
rng = np.random.default_rng(7)
H, W, N, LW, GAP, X0 = 600, 760, 10, 60, 10, 30


def lane_x(i):
    return X0 + i * (LW + GAP)


def plant(img, lane, row, amp, sigma=4.0, slant=0.0):
    ys = np.arange(H)[:, None]
    xs = np.arange(W)[None, :]
    c = lane_x(lane) + LW / 2 + slant * ys
    across = 1 / (1 + np.exp((np.abs(xs - c) - LW * 0.4) / 1.5))
    band = amp * np.exp(-0.5 * ((ys - row) / sigma) ** 2) * across
    img += band
    return float(band.sum())


def ground(kind):
    ys, xs = np.mgrid[0:H, 0:W]
    if kind == "flat":
        return np.full((H, W), 1000.0)
    if kind == "sloped":
        return 600.0 + 2.0 * ys
    return (900 + 0.4 * xs + 500 * np.exp(-((ys - 380) ** 2 + (xs - 250) ** 2) / (2 * 170.0 ** 2))
            - 300 * np.exp(-((ys - 120) ** 2 + (xs - 600) ** 2) / (2 * 200.0 ** 2)))


def save(name, img):
    img = img + rng.normal(0, 15, img.shape)
    tifffile.imwrite(out / f"{name}.tif", np.clip(img, 0, 65535).round().astype(np.uint16))


def call(request):
    run = subprocess.run([python, "-IB", measurer], input=json.dumps(request), capture_output=True, text=True)
    reply = json.loads(run.stdout)
    assert "error" not in reply, (reply, run.stderr[-800:])
    return reply


def measure(name, asks, holds=None, lanes=None):
    item = {"id": name, "path": str(out / f"{name}.tif")}
    found = lanes or call({"action": "lanes", "pictures": [item]})
    rows = [{"left": a, "right": b, "holds": (holds or {}).get(i, "sample")}
            for i, (a, b) in enumerate(found["lanes"])]
    results = {}
    for background in ("profile", "box"):
        results[background] = call({"action": "bands", "pictures": [item], "lanes": rows,
                                    "slant": found["slant"], "background": background,
                                    "asks": [dict(a, picture=name) for a in asks]})["bands"]
    return found, results


amps = [3000, 6000, 9000, 12000, 4500, 7500, 10500, 2500, 8000, 5000]
report = {}
for kind in ("flat", "sloped", "uneven"):
    img = ground(kind).copy()
    lights = [[plant(img, i, 300, amps[i]) for i in range(N)],
              [plant(img, i, 150, amps[::-1][i] * 0.6) for i in range(N)]]
    save(kind, img)
    found, results = measure(kind, [{"lane": 3, "row": 300, "band": 0}, {"lane": 3, "row": 150, "band": 1}])
    entry = {"lanes": len(found["lanes"])}
    for background, bands in results.items():
        worst = ratio = 0.0
        for band in (0, 1):
            got = sorted((b for b in bands if b["band"] == band), key=lambda b: b["lane"])
            want = lights[band]
            worst = max([worst] + [abs(g["volume"] - w) / w for g, w in zip(got, want)])
            ratio = max([ratio] + [abs(g["volume"] / got[0]["volume"] / (w / want[0]) - 1) for g, w in zip(got, want)])
        entry[background] = {"band": worst, "ratio": ratio, "faint": [b["lane"] for b in bands if b["faint"]]}
    report[kind] = entry

# A saturated band in lane 4, lanes at a slant, a marker in lane 0.
img = ground("flat").copy()
lights = [plant(img, i, 320, 70000 if i == 4 else amps[i], slant=0.05) for i in range(1, N)]
for r in (60, 110, 160, 210, 260, 360, 430, 500):
    plant(img, 0, r, 9000, sigma=2.0, slant=0.05)
save("slant", img)
found, results = measure("slant", [{"lane": 2, "row": 320, "band": 0}], holds={0: "marker"})
bands = sorted(results["profile"], key=lambda b: b["lane"])
report["slant"] = {
    "lanes": len(found["lanes"]),
    "slant": found["slant"],
    "marker": found["marker"] and found["marker"]["lane"],
    "saturated": [b["lane"] for b in bands if b["saturated"]],
    "band": max(abs(b["volume"] - w) / w for b, w in zip(bands, lights) if b["lane"] != 4),
}

# Bands that lean across upright lanes (phase 0's change 9).
img = ground("flat").copy()
lights = [plant(img, i, 250 + 9 * i, amps[i]) for i in range(N)]
save("lean", img)
found, results = measure("lean", [{"lane": 0, "row": 250, "band": 0}])
bands = sorted(results["profile"], key=lambda b: b["lane"])
report["lean"] = {"lanes": len(found["lanes"]), "peaks": [b["peak"] for b in bands],
                  "band": max(abs(b["volume"] / w - 1) for b, w in zip(bands, lights))}

# Faint bands: lanes 0 to 2 near the noise, lane 3 a twentieth of the
# strongest; the lanes placed by hand (they can't all be found).
img = ground("flat").copy()
for i, amp in enumerate([4, 5, 6, 400, 8000, 9000, 8500, 7000, 9500, 8800]):
    plant(img, i, 300, amp)
save("faint", img)
item = {"id": "faint", "path": str(out / "faint.tif")}
placed = call({"action": "lanes", "pictures": [item], "count": 10, "ends": [25, 725]})
found, results = measure("faint", [{"lane": 5, "row": 300, "band": 0}], lanes=placed)
report["faint"] = sorted(b["lane"] for b in results["profile"] if b["faint"])

# LI-COR's float16 with an infinity; a dark-band 8-bit copy at 0; equal
# colours with a transparency layer.
f = (ground("flat") * 10).astype(np.float16)
f[100, 100] = np.inf
f[101, 100] = 65504
tifffile.imwrite(out / "licor.tif", f)
d = np.full((300, 400), 230, np.uint8)
d[100:110, 50:90] = 0
d[100:110, 150:190] = 40
tifffile.imwrite(out / "darkcopy.tif", d)
tifffile.imwrite(out / "equalrgba.tif", np.stack([d, d, d, np.full_like(d, 255)], -1),
                 photometric="rgb", extrasamples=["unassalpha"])
read = call({"action": "read", "pictures": [{"id": k, "path": str(out / f"{k}.tif")}
                                            for k in ("licor", "darkcopy", "equalrgba")]})
report["read"] = {p["id"]: {k: p["facts"][k] for k in ("float", "colour", "alpha", "dark_bands", "top", "saturated")}
                  for p in read["pictures"]}
print(json.dumps(report))
