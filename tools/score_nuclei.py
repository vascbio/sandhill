"""Score the Phase 2 immunofluorescence gate from saved Sandhill results."""

import argparse
import csv
from dataclasses import dataclass
import json
from pathlib import Path
import sys

if __name__ == "__main__" and Path(sys.prefix).name != "sandhill-imaging":
    raise SystemExit("Run this tool with sandhill-imaging/bin/python. See tools/README.md.")

import numpy as np
import tifffile

# The worker embeds this file in the daemon. Use its matcher directly here.
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "crates/daemon/assets/quick/images"))
from cells import nucleus_counts


@dataclass
class SavedField:
    folder: Path
    shape: tuple
    sources: tuple
    grid: tuple
    channels: tuple
    revised: bool


@dataclass
class SavedRun:
    root: Path
    fields: dict
    settings: dict
    device: str
    model: dict | None
    version: str
    runtime_version: str


def add_unique(mapping, key, value, description):
    if key in mapping:
        raise ValueError(f"More than one {description} for {key!s}.")
    mapping[key] = value


def read_run(root):
    root = root.resolve()
    path = root / ".sandhill/analysis.json"
    try:
        record = json.loads(path.read_text(encoding="utf-8"))
        if record["kind"] != "immunofluorescence":
            raise ValueError("Choose a Sandhill immunofluorescence analysis folder.")
        step = next((step for step in record["steps"] if step["id"] == "find-cells"), {})
        full = (step.get("facts") or {}).get("full")
        if not full or step.get("status") not in ("done", "warning"):
            raise ValueError("Run Find the cells for the full analysis and wait for it to finish.")
        imaging = record["imaging"]
        images = {field["id"]: field for field in imaging["fields"]}
        imaging_settings = imaging["settings"]
        projection = imaging_settings["projection"]
        fields = {}
        for saved in full["fields"]:
            image = images[saved["field"]]
            sources = tuple(
                (Path(plane["file"]).name, plane["series"], plane["channel"], plane["sha256"])
                for plane in image["planes"]
            )
            key = tuple(sorted({(name, series) for name, series, _, _ in sources}))
            if not key:
                raise ValueError(f"No source file recorded for {image['name']}.")
            relative = Path(saved["folder"])
            folder = root / relative
            if (relative.parts[:1] != ("results",) or ".." in relative.parts
                    or folder.resolve() != folder):
                raise ValueError(f"Invalid saved result path {relative}.")
            grid = (projection, image["sharpest"] if projection == "sharpest" else None,
                    imaging_settings["manual_pixel_um"], image["pixel_x_um"], image["pixel_y_um"])
            channels = tuple(
                (i, marker["use_as"], marker.get("source_channels", {}).get(image["id"]))
                for i, marker in enumerate(imaging["channel_map"])
                if marker["use_as"] in ("nuclei", "cell_edge")
            )
            field = SavedField(folder, (image["height"], image["width"]), sources, grid,
                               channels, bool(saved.get("original_folder")))
            add_unique(fields, key, field, "saved field")
        if not fields:
            raise ValueError("The full run has no saved fields.")
        return SavedRun(root, fields, full["settings"], full["device"], full.get("model"),
                        full["version"], full["runtime_version"])
    except (KeyError, OSError, TypeError, ValueError) as error:
        raise ValueError(f"{path}: {error}") from error


def label_tiff(path):
    labels = tifffile.imread(path)
    if labels.ndim != 2 or labels.dtype.kind not in "iu" or np.any(labels < 0):
        raise ValueError(f"{path}: expected a 2D TIFF of nonnegative integer labels.")
    return labels


def saved_labels(field):
    path = field.folder / "nuclei.tif"
    labels = label_tiff(path)
    if labels.shape != field.shape:
        raise ValueError(f"{path}: the label image size differs from the saved field {field.shape}.")
    # Split, merge and draw are already in the active TIFF. Sandhill keeps
    # removed or region-excluded labels in the TIFF for review and undo.
    table = field.folder / "cells.csv"
    excluded = []
    nucleus_ids = set()
    with table.open(newline="", encoding="utf-8") as stream:
        rows = csv.DictReader(stream)
        if not {"cell", "excluded", "nucleus_area_um2"} <= set(rows.fieldnames or ()):
            raise ValueError(f"{table}: missing columns from Sandhill's cell table.")
        for row in rows:
            if row["nucleus_area_um2"]:
                nucleus_ids.add(int(row["cell"]))
            if row["excluded"] in ("removed", "region"):
                excluded.append(int(row["cell"]))
    if nucleus_ids != set(np.unique(labels)) - {0}:
        raise ValueError(f"{table}: the nucleus IDs differ from nuclei.tif.")
    if excluded:
        labels[np.isin(labels, excluded)] = 0
    return labels


def bbbc039_labels(path):
    from PIL import Image
    from skimage.measure import label

    with Image.open(path) as png:
        red = np.asarray(png.convert("RGB"))[:, :, 0]
    # Follow BBBC039's decoder: equal nonzero red values join along
    # edges and corners. Different red values separate touching nuclei.
    return label(red, background=0, connectivity=2)


def field_name(key):
    return ", ".join(f"{name} [series {series + 1}]" if series else name for name, series in key)


def test_stems(path):
    lines = path.read_text(encoding="utf-8-sig").splitlines()
    names = [Path(line.strip()).stem for line in lines if line.strip()]
    if len(names) != 50 or len(set(names)) != 50:
        raise ValueError(f"{path}: use the official BBBC039 test.txt with 50 distinct fields.")
    return set(names)


def require_fields(expected, actual, description, display=str):
    missing = expected - actual
    if missing:
        names = ", ".join(display(key) for key in sorted(missing))
        raise ValueError(f"Missing {description} for {names}.")


def mask_pairs(run, folder, split):
    expected = test_stems(split) if split else None
    suffixes = {".png"} if split else {".tif", ".tiff"}
    mask_files = {}
    if not folder.is_dir():
        raise ValueError(f"{folder}: choose the folder containing the published masks.")
    for path in sorted(folder.rglob("*")):
        if (path.is_file() and not path.name.startswith(".") and path.suffix.lower() in suffixes
                and (expected is None or path.stem in expected)):
            add_unique(mask_files, path.stem, path, "mask")
    fields = {}
    for key, field in run.fields.items():
        stems = {Path(name).stem for name, _ in key}
        if expected is not None and not stems & expected:
            continue
        if len(key) != 1:
            raise ValueError(f"Multiple source files or series for {field_name(key)}.")
        add_unique(fields, next(iter(stems)), field, "saved field")
    if expected is None:
        expected = set(mask_files) | set(fields)
    require_fields(expected, mask_files.keys(), "published masks")
    require_fields(expected, fields.keys(), "saved fields")
    if not expected:
        raise ValueError(f"No masks found in {folder}.")
    if split is None and len(expected) != 79:
        print(f"Note: scoring {len(expected)} of Kromp's 79 published fields.", file=sys.stderr)

    read_mask = bbbc039_labels if split else label_tiff
    for name in sorted(expected):
        field = fields[name]
        mask = mask_files[name]
        yield mask.name, read_mask(mask), saved_labels(field), field.revised


def device_pairs(chip, cpu):
    if (chip.device, cpu.device) != ("mps", "cpu"):
        raise ValueError("Choose the saved Apple graphics chip run first and the processor run second.")
    for attribute in ("model", "version", "runtime_version"):
        if getattr(chip, attribute) != getattr(cpu, attribute):
            raise ValueError(f"The runs used different {attribute.replace('_', ' ')} values.")
    chip_settings = {key: value for key, value in chip.settings.items() if key != "device"}
    cpu_settings = {key: value for key, value in cpu.settings.items() if key != "device"}
    if chip_settings != cpu_settings:
        raise ValueError("Use the same Find the cells settings on both devices.")
    require_fields(chip.fields.keys(), cpu.fields.keys(), "processor fields", field_name)
    require_fields(cpu.fields.keys(), chip.fields.keys(), "graphics chip fields", field_name)
    for key, left in sorted(chip.fields.items()):
        right = cpu.fields[key]
        name = field_name(key)
        if (left.sources, left.grid, left.channels) != (right.sources, right.grid, right.channels):
            raise ValueError(f"{name}: the two runs used different source planes or image settings.")
        yield name, saved_labels(left), saved_labels(right), left.revised or right.revised


def percent(matches, count):
    return f"{100 * matches / count:.6f}" if count else "N/A"


def score_row(name, counts, threshold, devices, revised, agreement_base=0, total=False):
    first, second, matches = counts
    if devices:
        denominator = agreement_base
        shares = [percent(matches, denominator)]
        enough = 100 * matches >= 99 * denominator
    else:
        denominator = max(first, second)
        shares = [percent(matches, first), percent(matches, second)]
        enough = 100 * matches >= 90 * denominator
    if threshold and (denominator or total):
        status = "PASS" if denominator and enough else "FAIL"
    else:
        status = "N/A"
    return ["total" if total else "field", name, first, second, matches, *shares, revised, status]


def write_scores(pairs, report, threshold, devices):
    if devices:
        labels = ["Graphics chip nuclei", "Processor nuclei", "Matches", "Agreement (%)"]
    else:
        labels = ["Hand-drawn nuclei", "Found nuclei", "Matches", "Recall (%)", "Precision (%)"]
    header = ["Scope", "Field", *labels, "Revised fields", "Gate"]
    rows = []
    totals = [0, 0, 0]
    revised = 0
    agreement_base = 0
    for name, first, second, edited in pairs:
        try:
            counts = nucleus_counts(first, second)
        except ValueError as error:
            raise ValueError(f"{name}: {error}") from error
        field_base = max(counts[0], counts[1])
        rows.append(score_row(name, counts, threshold, devices, int(edited), field_base))
        totals = [total + count for total, count in zip(totals, counts)]
        revised += edited
        agreement_base += field_base
    total = score_row(f"TOTAL ({len(rows)} fields)", totals, threshold, devices, revised,
                      agreement_base, total=True)
    rows.append(total)
    with report.open("x", newline="", encoding="utf-8") as stream:
        writer = csv.writer(stream)
        writer.writerow(header)
        writer.writerows(rows)
    writer = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
    writer.writerow(header)
    writer.writerows(rows)
    print(f"CSV written to {report}")
    return int(total[-1] == "FAIL")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    bbbc = modes.add_parser("bbbc039", help="Compare to the official BBBC039 test masks.")
    kromp = modes.add_parser("kromp", help="Compare to the published Kromp TIFF masks.")
    devices = modes.add_parser("devices", help="Compare Apple's graphics chip to the processor.")
    for mode in (bbbc, kromp):
        mode.add_argument("analysis", type=Path)
        mode.add_argument("masks", type=Path)
    bbbc.add_argument("test_list", type=Path, help="The official test.txt from metadata.zip.")
    devices.add_argument("analysis", type=Path, metavar="GRAPHICS_CHIP_ANALYSIS")
    devices.add_argument("processor", type=Path, metavar="PROCESSOR_ANALYSIS")
    for mode in (bbbc, kromp, devices):
        mode.add_argument("--csv", required=True, type=Path, help="Path to a new CSV file.")
    args = parser.parse_args()

    try:
        run = read_run(args.analysis)
        if args.mode == "devices":
            processor = read_run(args.processor)
            print(f"Graphics chip: {run.root}\nProcessor: {processor.root}")
            return write_scores(device_pairs(run, processor), args.csv, True, True)
        print(f"Analysis: {run.root}\nFinder: {run.settings['finder']} ({run.device})")
        pairs = mask_pairs(run, args.masks, getattr(args, "test_list", None))
        gate = args.mode == "bbbc039" and run.settings["finder"] == "instanseg"
        return write_scores(pairs, args.csv, gate, False)
    except (KeyError, OSError, ValueError) as error:
        print(f"Could not score: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
