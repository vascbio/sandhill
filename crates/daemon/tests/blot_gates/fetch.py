"""Fetch the public Western blot sets of the plan's section 19 into a folder
for the gates in tests/blot_gates.rs (docs/design/western-qpcr-plan.md).

Usage: /usr/bin/python3 -I fetch.py <empty folder> [lewis kerwin d9 d10]

Lewis 2018 [D5] (OSF ujg7t), Kerwin 2020's blots [D1] (OSF re87y), Zenodo
4744783 and 4744788 [D9] and 19068621 [D10]. Only pictures and the authors'
tables are fetched, each under 80 MB. Files are data: nothing fetched is
ever run. Starost [D4], Radziwon [D6] and Pillai-Kastoori [D7] are
downloaded by hand (Q1048); see the test file for where they go.
"""
import json
import os
import sys
import time
import urllib.request

OUT = os.path.abspath(sys.argv[1])
UA = {"User-Agent": "sandhill-blot-gates/0.1"}
KEEP = (".tif", ".tiff", ".jpg", ".jpeg", ".png", ".xlsx", ".xls", ".csv", ".txt")
LIMIT = 80 * 1024 * 1024


def get(url):
    for attempt in range(4):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=120) as r:
                return r.read()
        except Exception:
            if attempt == 3:
                raise
            time.sleep(2 + attempt * 3)


def inside(dest, name):
    """A name from the server as one path part, never leaving the folder."""
    if not name or name in (".", "..") or "/" in name or "\\" in name or "\0" in name:
        raise ValueError(f"refusing the name {name!r}")
    return os.path.join(dest, name)


def save(url, path, size):
    if not path.lower().endswith(KEEP) or size > LIMIT:
        return
    os.makedirs(os.path.dirname(path), exist_ok=True)
    data = get(url)
    with open(path, "wb") as f:
        f.write(data)
    print(len(data), path[len(OUT) + 1:])


def walk(url, dest):
    while url:
        page = json.loads(get(url))
        for item in page["data"]:
            a = item["attributes"]
            if a["kind"] == "folder":
                walk(item["relationships"]["files"]["links"]["related"]["href"], inside(dest, a["name"]))
            else:
                save(item["links"]["download"], inside(dest, a["name"]), a.get("size") or 0)
        url = page["links"].get("next")


def osf(node, dest):
    walk(f"https://api.osf.io/v2/nodes/{node}/files/osfstorage/", dest)
    page = json.loads(get(f"https://api.osf.io/v2/nodes/{node}/children/"))
    for child in page["data"]:
        osf(child["id"], inside(dest, child["attributes"]["title"].replace("/", "-")))


def zenodo(record, dest):
    meta = json.loads(get(f"https://zenodo.org/api/records/{record}"))
    for f in meta["files"]:
        save(f["links"]["self"], inside(dest, f["key"]), f.get("size") or 0)


which = sys.argv[2:] or ["lewis", "kerwin", "d9", "d10"]
if "lewis" in which:
    osf("ujg7t", os.path.join(OUT, "lewis"))
if "kerwin" in which:
    osf("re87y", os.path.join(OUT, "kerwin"))
if "d9" in which:
    zenodo("4744783", os.path.join(OUT, "d9"))
    zenodo("4744788", os.path.join(OUT, "d9"))
if "d10" in which:
    zenodo("19068621", os.path.join(OUT, "d10"))
