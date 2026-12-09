"""The faint mark (Q1046, Q1140) on Radziwon's phospho pictures (Amersham
Typhoon, 16-bit; HEK293 Flp-In cells): the six sample lanes between the
markers ("How Many Lanes?", the ends a person drags, read by eye on
2026-12-09), the band clicked in a lane that holds it, at the row read by
eye. What a person sees in each lane, before any measuring: P a clear
band, F faint but there, A nothing, E nothing on the whole blot. Induced
WT OspF strips the phosphate, so its lane is empty where the others hold
a band. The untreated pJNK blot holds no band anywhere: it is clicked
where JNK's upper band sits by the ladder (row 343 on the anisomycin blot,
between its ladder bands at 260 and 350; their match here is 289 and 373,
so row 366). Usage: python -IB radziwon.py <python> <blots.py> <radziwon folder>; prints
one JSON line."""
import json
import subprocess
import sys
from pathlib import Path

python, measurer, root = sys.argv[1], sys.argv[2], Path(sys.argv[3])
folder = root / "Uncropped Western blots"
SETS = [
    ("ppErk_EGF_treated", "20251212_Erk1_short-[IRshort].tif", (387, 675), 3, 458, "FAPPPP"),
    ("pp-p38_EGF_treated", "20251212_p38_short-[IRshort].tif", (238, 526), 2, 596, "FAPPPP"),
    ("ppJNK_anisomycin_treated", "20251218_JNK_Anisomycin_act_short-[IRshort].tif", (312, 592), 0, 343, "PPPPPP"),
    ("ppErk_untreated", "20251114_erk_short-[IRshort].tif", (156, 428), 2, 450, "AAPAAA"),
    ("pp-p38_untreated", "20251114_p38_short-[IRshort].tif", (346, 634), 2, 458, "AFPPPP"),
    ("ppJNK_untreated", "20251114_JNK_short-[IRshort].tif", (139, 427), 2, 366, "EEEEEE"),
]


def call(request):
    run = subprocess.run([python, "-IB", measurer], input=json.dumps(request), capture_output=True, text=True)
    reply = json.loads(run.stdout)
    assert "error" not in reply, (reply, run.stderr[-800:])
    return reply


out = []
for blot, name, ends, lane, row, eye in SETS:
    item = {"id": name, "path": str(folder / blot / name)}
    found = call({"action": "lanes", "pictures": [item]})
    lanes = call({"action": "lanes", "pictures": [item], "count": 6, "ends": list(ends)})["lanes"]
    lanes = [{"left": a, "right": b, "holds": "sample"} for a, b in lanes]
    record = {"blot": blot, "found": len(found["lanes"]), "eye": eye}
    for background in ("profile", "box"):
        bands = call({"action": "bands", "pictures": [item], "lanes": lanes, "slant": 0.0,
                      "asks": [{"picture": name, "lane": lane, "row": row, "band": 0}],
                      "background": background})["bands"]
        bands.sort(key=lambda b: b["lane"])
        record[background] = [{"noise": b["below_noise"], "tenth": b["below_tenth"],
                               "volume": b["volume"]} for b in bands]
    out.append(record)
print(json.dumps({"blots": out}))
