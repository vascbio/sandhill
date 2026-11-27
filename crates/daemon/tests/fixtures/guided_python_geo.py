"""Four small filtered 10x libraries, with two cell populations and a condition effect."""
import gzip
import sys
from importlib.util import find_spec
from pathlib import Path

missing = [package for package in ("h5py", "numpy", "scipy") if find_spec(package) is None]
if missing:
    print("Missing Python packages: " + ", ".join(missing))
    sys.exit(77)

import h5py
import numpy as np
from scipy import sparse
from scipy.io import mmwrite

markers = """
ISG15 MX1 MX2 OAS1 OAS2 OAS3 OASL IFIT1 IFIT2 IFIT3 IFI6 IFI27 IFI44
IFI44L RSAD2 IRF7 STAT1 DDX58 IFIH1 IFITM1 IFITM2 IFITM3 BST2 USP18
""".split()
symbols = ["MT-CO1", "HBA1", "RPS3", *markers]
symbols += [f"GENE{i}" for i in range(len(symbols), 420)]
genes = [f"G{i:05}" for i in range(len(symbols))]
barcodes = [f"cell-{i:03}-1" for i in range(100)]

for sample in (1, 2, 3, 6):
    root = Path(sys.argv[1]) / str(sample)
    root.mkdir()
    rng = np.random.default_rng(sample)
    rates = np.full((len(symbols), len(barcodes)), 2.4)
    rates[:3] = 1
    rates[100:170, :50] += 8
    rates[200:270, 50:] += 8
    if sample in (2, 6):
        rates[3:3 + len(markers)] += 16
    counts = sparse.csc_matrix(rng.poisson(rates).astype(np.int32))
    if sample == 3:
        with h5py.File(root / "matrix.h5", "w") as out:
            matrix = out.create_group("matrix")
            for name in ("data", "indices", "indptr", "shape"):
                matrix[name] = getattr(counts, name)
            matrix["barcodes"] = np.array(barcodes, dtype="S")
            features = matrix.create_group("features")
            features["id"] = np.array(genes, dtype="S")
            features["name"] = np.array(symbols, dtype="S")
            features["feature_type"] = np.array(["Gene Expression"] * len(genes), dtype="S")
    else:
        bars = "\n".join(barcodes) + "\n"
        features = "".join(f"{g}\t{s}\tGene Expression\n" for g, s in zip(genes, symbols))
        (root / "barcodes.tsv").write_text(bars)
        (root / "genes.tsv").write_text(features)
        with gzip.open(root / "barcodes.tsv.gz", "wt") as out:
            out.write(bars)
        with gzip.open(root / "features.tsv.gz", "wt") as out:
            out.write(features)
        with (root / "matrix.mtx").open("wb") as out:
            mmwrite(out, counts)
        with gzip.open(root / "matrix.mtx.gz", "wb") as out:
            out.write((root / "matrix.mtx").read_bytes())
