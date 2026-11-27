"""An in-memory filtered object with expression groups and a rare gene."""
import anndata as ad
import numpy as np
import pandas as pd
from scipy.sparse import csr_matrix

rng = np.random.default_rng(73)
n = 2400
counts = rng.poisson(3, (n, 600)).astype("float64")
for group in range(4):
    counts[group::4, group * 110:(group + 1) * 110] += rng.poisson(11, (n // 4, 110))
counts[:, -1] = 0
counts[1, -1] = 4
names = ["MT-CO1", "MCM5", "PCNA", "TYMS", "HMGB2", "CDK1", "NUSAP1"]
names += [f"Gene{i}" for i in range(592)] + ["Rare"]
adata = ad.AnnData(
    csr_matrix(counts),
    obs=pd.DataFrame({"sample": pd.Categorical(["ctrl1", "stim1", "stim1", "ctrl1"] * (n // 4))},
                     index=[f"cell{i}" for i in range(n)]),
    var=pd.DataFrame({"gene_id": names, "gene_symbol": names}, index=names),
)
adata.layers["counts"] = adata.X.copy()
adata.write_h5ad("results/sc_filtered.h5ad")
