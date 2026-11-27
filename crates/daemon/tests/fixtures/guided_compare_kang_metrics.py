"""Measure the R and Python Guide comparisons on the exact same counts."""
import json

import numpy as np
import pandas as pd

r_facts = json.loads((parity / "r-facts.json").read_text())
python_facts = json.loads((parity / "python-facts.json").read_text())
types = {row["cell_type"]: row for row in r_facts["cell_types"]}
assert set(types) == {row["cell_type"] for row in python_facts["cell_types"]}
measurements = []
for py_row in python_facts["cell_types"]:
    label = py_row["cell_type"]
    r_row = types[label]
    for key in ["compared", "cells", "samples", "left_out"]:
        assert py_row[key] == r_row[key], (label, key, py_row[key], r_row[key])
    py_folder = Path("results/pseudobulk") / py_row["folder"]
    r_folder = parity / "r/results/pseudobulk" / r_row["folder"]
    for file in ["counts.csv", "samples.csv"]:
        r = pd.read_csv(r_folder / file, keep_default_na=False)
        python = pd.read_csv(py_folder / file, keep_default_na=False)
        pd.testing.assert_frame_equal(r, python, check_like=True, check_dtype=False, check_exact=True)
    for r_comp, py_comp in zip(r_row["comparisons"], py_row["comparisons"], strict=True):
        assert (r_comp["higher"], r_comp["lower"]) == (py_comp["higher"], py_comp["lower"])
        r = pd.read_csv(parity / "r" / r_comp["file"], index_col="gene")
        python = pd.read_csv(py_comp["file"], index_col="gene")
        r_changed = r[(r["padj"] < .05) & (r["log2FoldChange"].abs() > 1)]
        python_changed = python[(python["padj"] < .05) & (python["log2FoldChange"].abs() > 1)]
        shared = r_changed.index.intersection(python_changed.index)
        joined = r["log2FoldChange"].rename("R").to_frame().join(
            python["log2FoldChange"].rename("Python"), how="inner",
        ).dropna()
        joined = joined[np.isfinite(joined).all(axis=1)]
        corr = joined["R"].corr(joined["Python"]) if len(joined) > 1 else None
        if corr is not None and not np.isfinite(corr):
            corr = None
        metrics = dict(cell_type=label, cells=py_row["cells"], samples=py_row["samples"],
                       r_tested=r_comp["tested"], python_tested=py_comp["tested"],
                       r_up=r_comp["up"], r_down=r_comp["down"],
                       python_up=py_comp["up"], python_down=py_comp["down"],
                       overlap=len(shared), union=len(r_changed.index.union(python_changed.index)),
                       same_direction=int((r_changed.loc[shared, "log2FoldChange"].gt(0)
                                           == python_changed.loc[shared, "log2FoldChange"].gt(0)).sum()),
                       common_finite_fc=len(joined), pearson_r=corr)
        if label == "CD14+ Monocytes":
            genes = ["ISG15", "IFI6"]
            fields = ["log2FoldChange", "padj"]
            metrics["r_genes"] = r.loc[genes, fields].to_dict("index")
            metrics["python_genes"] = python.loc[genes, fields].to_dict("index")
        measurements.append(metrics)
(parity / "measurements.json").write_text(json.dumps(measurements, indent=2, allow_nan=False))
assert not network_attempts, network_attempts
