"""Make the same named cells available as 10x matrices and a Guide result."""
import gzip
from pathlib import Path
import sys

import anndata as ad
import numpy as np
import pandas as pd
from scipy import io, sparse


root = Path(sys.argv[1])
rng = np.random.default_rng(42)
genes = ["ISG15", "IFI6", "RecoveryMarker"] + [f"Gene{i:03}" for i in range(247)]
ids = [f"ENSG{i:011}" for i in range(len(genes))]
samples = ["ctrl_1", "ctrl_2", "stim_1", "stim_2", "rec_1", "rec_2"]
labels = ["Population A", "Population A", "Population B", "Population C", "Unknown", "Unknown"]
typical = np.r_[2, 2, 2, rng.uniform(2, 6, len(genes) - 3)]
var = pd.DataFrame({"gene_id": ids, "gene_symbol": genes}, index=genes)
matrices = []
for i, sample in enumerate(samples):
    groups = [8, 8, 24, [12, 10, 10, 9, 10, 10][i], 8, 8]
    raw = []
    cluster = []
    names = []
    for j, (n, label) in enumerate(zip(groups, labels), start=1):
        rates = typical.copy()
        if sample.startswith("stim_") and label == "Population A":
            rates[:2] = [27, 19]
        if sample.startswith("rec_") and label == "Population B":
            rates[2] = 23
        raw.append(rng.poisson(rates, (n, len(genes))).astype(np.int32))
        cluster.extend([str(j)] * n)
        names.extend([label] * n)
    counts = sparse.csr_matrix(np.concatenate(raw))
    barcodes = [f"cell{n:03}-1" for n in range(counts.shape[0])]
    obs = pd.DataFrame({"sample": sample, "cluster": cluster, "cell_type": names},
                       index=[f"{sample}_{barcode}" for barcode in barcodes])
    matrices.append(ad.AnnData(counts, obs=obs, var=var))
    folder = root / sample / "filtered_feature_bc_matrix"
    folder.mkdir(parents=True)
    with gzip.open(folder / "matrix.mtx.gz", "wb") as file:
        io.mmwrite(file, counts.T)
    with gzip.open(folder / "features.tsv.gz", "wt") as file:
        file.writelines(f"{id}\t{gene}\tGene Expression\n" for id, gene in zip(ids, genes))
    with gzip.open(folder / "barcodes.tsv.gz", "wt") as file:
        file.writelines(barcode + "\n" for barcode in barcodes)

named = ad.concat(matrices)
named.var = var
named.layers["counts"] = named.X.copy()
named.X = named.X.astype(np.float32)
np.log1p(named.X.data, out=named.X.data)
named.uns["sandhill_normalise"] = {"dims": 2}
named.write_h5ad(root / "named.h5ad")
