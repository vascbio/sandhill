"""The reading gate: every TIFF opens with the size and bit depth its file
states, and the saturated pixels the measurer counts equal a plain count of
pixels at the top value. Usage: python -IB reading.py <python> <blots.py>
<folder>; prints one JSON line."""
import json
import subprocess
import sys
from pathlib import Path

import numpy as np
import tifffile

python, measurer, root = sys.argv[1], sys.argv[2], Path(sys.argv[3])
files = sorted(p for p in root.rglob("*") if p.is_file() and p.suffix.lower() in (".tif", ".tiff"))
items = [{"id": str(p.relative_to(root)), "path": str(p)} for p in files]
run = subprocess.run([python, "-IB", measurer], input=json.dumps({"action": "read", "pictures": items}),
                     capture_output=True, text=True)
reply = json.loads(run.stdout)
by = {p["id"]: p for p in reply["pictures"]}
problems = []
for p in files:
    rid = str(p.relative_to(root))
    got = by[rid]
    if "error" in got:
        problems.append([rid, "unread", got["error"]])
        continue
    f = got["facts"]
    with tifffile.TiffFile(p) as t:
        page = t.pages[0]
        bits = int(page.bitspersample)
        a = page.asarray()
    if a.ndim == 3 and a.shape[0] in (3, 4) and a.shape[-1] not in (3, 4):
        a = np.moveaxis(a, 0, -1)
    if a.ndim == 3 and a.shape[-1] in (2, 4):
        a = a[..., :-1]
    h, w = a.shape[:2]
    if (f["width"], f["height"], f["stored_bits"]) != (w, h, bits):
        problems.append([rid, "size or depth", [f["width"], f["height"], f["stored_bits"]], [w, h, bits]])
    grey = a
    if a.ndim == 3:
        same = np.array_equal(a[..., 0], a[..., 1]) and np.array_equal(a[..., 1], a[..., 2])
        grey = a[..., 0] if same else None
    if grey is None:
        continue
    if f["dark_bands"] and bits <= 8:
        plain = int((grey == 0).sum()) if grey.min() == 0 else 0
    elif grey.dtype.kind == "f":
        plain = int((~np.isfinite(grey)).sum() + (grey >= 65504).sum())
    else:
        m = int(grey.max())
        plain = int((grey == m).sum()) if m in (255, 1023, 4095, 16383, 65535) else 0
    if plain != f["saturated"]:
        problems.append([rid, "saturated", f["saturated"], plain])
print(json.dumps({"read": len(files), "problems": problems}))
