"""Synthetic files for the Phase 2 scoring command."""

import csv
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import numpy as np
from PIL import Image
import tifffile

TOOLS = Path(__file__).resolve().parent
WORKER = TOOLS.parent / "crates/daemon/assets/quick/images"


def write_result(folder, labels, excluded=None):
    folder.mkdir(parents=True)
    labels = labels.astype(np.int32)
    for filename in ("nuclei.tif", "cells.tif"):
        tifffile.imwrite(folder / filename, labels, tile=(256, 256), compression="deflate",
                         metadata=None)
    with (folder / "cells.csv").open("w", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(["cell", "x", "y", "nucleus_area_um2", "area_um2", "roundness",
                         "edge", "excluded", "autofluorescent", "display_only"])
        for cell in np.unique(labels[labels > 0]):
            writer.writerow([cell, 1, 1, 1, 1, 1, 0, (excluded or {}).get(cell, ""), 0, 0])


def write_run(root, fields, device="cpu", finder="instanseg", corrections=None):
    images, saved, inputs = [], [], []
    checks = {}
    for i, (name, labels) in enumerate(fields.items(), 1):
        field_id = f"f{i}"
        file = f"data/subfolder/{name}.tif"
        inputs.append({"file": file, "role": "microscope-image", "source": f"/original/{name}.tif",
                       "sha256": "0" * 64, "bytes": labels.nbytes})
        images.append({
            "id": field_id, "name": f"subfolder/{name} · Reader title", "role": "sample",
            "sample": "subfolder", "format": "TIFF", "bytes": labels.nbytes,
            "width": labels.shape[1], "height": labels.shape[0], "slices": 1, "time_points": 1,
            "pixel_x_um": None, "pixel_y_um": None, "z_step_um": None, "stage_x_um": None,
            "stage_y_um": None, "serial_settings": {}, "display_only": False,
            "channels": [{"name": "DAPI", "dye": "DAPI", "bit_depth": 16,
                          "stored_bits": 16, "settings": {}}],
            "thumbnail": False, "warnings": [], "exclusion": None, "sharpest": 0,
            "sum_first": 0, "sum_count": 1, "ranges": [],
            "planes": [{"file": file, "series": 0, "channel": 0, "reader_version": "test",
                        "sha256": "0" * 64}],
        })
        folder = f"results/cells/found-synthetic/field-{i}"
        write_result(root / folder, labels)
        entry = {"field": field_id, "folder": folder, "cells": len(set(labels.flat) - {0}),
                 "autofluorescence": 0, "background": {}, "diameter_um": None}
        if corrections and name in corrections:
            revised, excluded = corrections[name]
            corrected_folder = f"results/cells/corrected-synthetic-{i}"
            write_result(root / corrected_folder, revised, excluded)
            entry.update(original_folder=folder, folder=corrected_folder,
                         cells=len(set(revised.flat) - {0}))
            checks[field_id] = [{"kind": "remove", "cell": cell, "result_cells": []}
                                for cell, reason in excluded.items() if reason == "removed"]
        saved.append(entry)
    settings = {"finder": finder, "device": "default" if device == "mps" else "cpu",
                "preparation": "culture", "background": {"kind": "per_field"},
                "min_nucleus_um2": 10, "growth_um": 5, "nucleus_diameter_um": None}
    full = {"fields": saved, "settings": settings, "device": device, "model": None,
            "version": "test", "runtime_version": "test"}
    if finder == "instanseg":
        full["model"] = {"name": "fluorescence_nuclei_and_cells", "version": "0.1.1",
                         "sha256": "1" * 64}
    steps = [{"id": step, "status": "not-run"} for step in
             ("images", "channels", "samples", "image-quality", "find-cells", "check-cells",
              "positive-cells", "positive-areas", "compare-groups", "report")]
    steps[4].update(status="done", facts={"full": full, "trial": None},
                    outputs=[f"{entry['folder']}/cells.tif" for entry in saved])
    steps[5]["facts"] = {"corrections": checks, "excluded_regions": {}}
    path = root / ".sandhill/analysis.json"
    path.parent.mkdir()
    path.write_text(json.dumps({
        "version": 1, "kind": "immunofluorescence", "language": "python",
        "name": root.name, "inputs": inputs, "steps": steps,
        "imaging": {"fields": images, "revision": 2, "sources": [], "aside": [],
                    "samples": {"rows": [{"sample": "subfolder", "fields": len(fields),
                                          "usable_fields": len(fields), "keep": True, "factors": {}}],
                                "checks": []},
                    "ranges": [], "table": None, "quality": None,
                    "settings": {"projection": "projection", "manual_pixel_um": [1, 1],
                                 "field_choice": "random_or_fixed", "settings_confirmed": True,
                                 "exclude_autofluorescence": False},
                    "channel_map": [{"marker": "DAPI", "use_as": "nuclei", "source_channels": {}}]},
    }))
    return path


class ScoringTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.masks = self.root / "masks"
        self.masks.mkdir()
        self.analysis = self.root / "first analysis"
        self.other = self.root / "second analysis"

    def score(self, *args, code=0, output="score.csv"):
        report = self.root / output
        result = subprocess.run(
            [sys.executable, "-IB", str(TOOLS / "score_nuclei.py"), *map(str, args),
             "--csv", str(report)],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(result.returncode, code, result.stdout + result.stderr)
        if code == 2:
            self.assertFalse(report.exists())
            return result.stderr
        with report.open(newline="") as stream:
            rows = list(csv.DictReader(stream))
        self.assertIn(rows[-1]["Gate"], result.stdout)
        return rows

    def test_bbbc039_uses_test_list_and_same_color_connectivity(self):
        colors = np.array([[1, 2, 0, 1], [0, 1, 0, 0]], dtype=np.uint8)
        rgb = np.stack((colors, np.full_like(colors, 9), np.zeros_like(colors)), axis=2)
        truth = np.array([[90, 11, 0, 42], [0, 90, 0, 0]])
        fields = {f"test_{i:02}": truth for i in range(50)}
        fields["training"] = np.zeros_like(truth)
        write_run(self.analysis, fields)
        for name in fields:
            Image.fromarray(rgb).save(self.masks / f"{name}.png")
        split = self.root / "test.txt"
        split.write_text("\n".join(f"test_{i:02}.png" for i in range(50)))
        rows = self.score("bbbc039", self.analysis, self.masks, split)
        self.assertEqual(rows[0]["Field"], "test_00.png")
        self.assertEqual(len(rows), 51)
        self.assertEqual([rows[-1][key] for key in
                         ("Hand-drawn nuclei", "Found nuclei", "Matches", "Gate")],
                         ["150", "150", "150", "PASS"])
        split.write_text("\n".join(f"test_{i:02}.png" for i in range(1, 51)))
        error = self.score("bbbc039", self.analysis, self.masks, split, code=2, output="missing.csv")
        self.assertIn("Missing published masks for test_50", error)

    def test_corrected_kromp_uses_ids_and_active_results(self):
        # Sparse TIFF IDs, two touching nuclei and a disconnected piece of ID 900.
        reference = np.array([[61, 900, 0, 900, 0, 0]], dtype=np.uint16)
        tifffile.imwrite(self.masks / "tissue.tif", reference, metadata=None)
        original = np.array([[5, 5, 40, 0, 71, 72]])
        revised = np.array([[5, 101, 40, 101, 71, 72]])
        write_run(self.analysis, {"tissue": original},
                  corrections={"tissue": (revised, {40: "removed", 71: "region"})})
        row, total = self.score("kromp", self.analysis, self.masks)
        expected = ["2", "3", "2", "100.000000", "66.666667", "1", "N/A"]
        for result in (row, total):
            self.assertEqual([result[k] for k in ("Hand-drawn nuclei", "Found nuclei", "Matches",
                             "Recall (%)", "Precision (%)", "Revised fields", "Gate")], expected)

    def test_bbbc039_gate_applies_only_to_instanseg_and_checks_both_rates(self):
        colors = np.zeros((2, 20), dtype=np.uint8)
        colors[0, ::2] = 1
        png = Image.fromarray(np.stack((colors,) * 3, axis=2))
        fields = {}
        for i in range(50):
            name = f"image_{i:02}"
            png.save(self.masks / f"{name}.png")
            labels = np.zeros_like(colors)
            labels[0, :18:2] = np.arange(1, 10)
            labels[1, 0] = 11
            if i == 0:
                labels[1, 2] = 12
            fields[name] = labels
        split = self.root / "test.txt"
        split.write_text("\n".join(f"{name}.png" for name in fields))
        write_run(self.analysis, fields)
        write_run(self.other, fields, finder="classical")
        rows = self.score("bbbc039", self.analysis, self.masks, split, code=1)
        self.assertEqual(rows[0]["Gate"], "FAIL")
        self.assertEqual(rows[1]["Gate"], "PASS")
        self.assertEqual(rows[-1]["Recall (%)"], "90.000000")
        self.assertEqual(rows[-1]["Gate"], "FAIL")
        rows = self.score("bbbc039", self.other, self.masks, split, output="classical.csv")
        self.assertEqual(rows[-1]["Gate"], "N/A")

    def test_device_gate_counts_extra_nuclei_on_either_side(self):
        a = np.arange(1, 101).reshape(10, 10)
        b = a.copy()
        b[0, 0] = 0
        write_run(self.analysis, {"left": a, "right": b}, device="mps")
        write_run(self.other, {"right": a, "left": b})
        rows = self.score("devices", self.analysis, self.other)
        self.assertEqual(rows[-1]["Agreement (%)"], "99.000000")
        self.assertEqual(rows[-1]["Matches"], "198")
        self.assertEqual(rows[-1]["Gate"], "PASS")

    def test_exact_half_overlap_is_one_to_one_and_worker_uses_same_matcher(self):
        a = np.array([[7, 7, 8, 8, 0, 90, 90, 90]])
        b = np.array([[11, 11, 11, 11, 0, 40, 41, 42]])
        write_run(self.analysis, {"field": a}, device="mps")
        write_run(self.other, {"field": b})
        row, total = self.score("devices", self.analysis, self.other, code=1)
        self.assertEqual(row["Matches"], "1")
        self.assertEqual(total["Agreement (%)"], "25.000000")
        program = "\n".join((WORKER / name).read_text() for name in ("readers.py", "cells.py", "work.py"))
        saved = "results/cells/found-synthetic/field-1/nuclei.tif"
        trial = subprocess.run(
            [sys.executable, "-IB", "-c", program],
            input=json.dumps({"task": "nucleus_agreement", "reference": str(self.analysis / saved),
                              "classical": str(self.other / saved)}),
            capture_output=True, text=True, check=True,
        )
        self.assertEqual(json.loads(trial.stdout), [1, 3])

    def test_device_comparison_rejects_unpaired_fields(self):
        image = np.array([[1, 0]])
        write_run(self.analysis, {"one": image, "two": image}, device="mps")
        write_run(self.other, {"one": image})
        self.assertIn("Missing processor fields for two.tif",
                      self.score("devices", self.analysis, self.other, code=2))

    def test_refuses_stale_run_or_differently_sized_masks(self):
        path = write_run(self.analysis, {"one": np.array([[1, 0]])})
        tifffile.imwrite(self.masks / "one.tif", np.ones((2, 2), dtype=np.uint16))
        self.assertIn("same two-dimensional shape",
                      self.score("kromp", self.analysis, self.masks, code=2))
        record = json.loads(path.read_text())
        record["steps"][4]["status"] = "out-of-date"
        path.write_text(json.dumps(record))
        self.assertIn("Run Find the cells", self.score("kromp", self.analysis, self.masks, code=2))


if __name__ == "__main__":
    unittest.main()
