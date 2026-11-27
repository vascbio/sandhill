"""Use the exact named cells and counts exported by the R Guide test."""
from pathlib import Path

import anndata as ad
import numpy as np
import pandas as pd
from scipy import io

parity = Path(parity)
obs = pd.read_csv(parity / "cells.tsv", sep="\t", index_col="cell", dtype=str, keep_default_na=False)
var = pd.read_csv(parity / "genes.tsv", sep="\t", index_col="gene", dtype=str, keep_default_na=False)
counts = io.mmread(parity / "matrix.mtx").T.tocsr().astype(np.int32)
named = ad.AnnData(counts.astype(np.float32), obs=obs, var=var)
named.layers["counts"] = counts
np.log1p(named.X.data, out=named.X.data)
named.uns["sandhill_normalise"] = {"dims": 2}
named.write_h5ad("results/sc_named.h5ad")
