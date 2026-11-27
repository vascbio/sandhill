"""Two libraries with known QC failures and summed pairs of cells."""
import gzip
import sys
from pathlib import Path

import numpy as np
from scipy.io import mmwrite
from scipy.sparse import csr_matrix


def make_sample(root, name, seed, scale):
    rng = np.random.default_rng(seed)
    shared = 160
    module = 220
    genes = shared + 2 * module
    n = 420
    counts = np.zeros((n, genes), dtype=np.int32)
    counts[:, :shared] = rng.poisson(5 * scale, size=(n, shared))
    for group in range(2):
        start = shared + group * module
        mean = 4.0 * scale
        counts[group::2, start:start + module] = rng.poisson(mean, size=(n // 2, module))
    for row in counts:
        # Gene counts need some spread at both sequencing depths. A zero
        # median deviation gives an empty interval in OmicVerse's rule.
        row[rng.choice(shared, size=rng.integers(0, 70), replace=False)] = 0
    cells = {f"cell-{i:04}-1": row for i, row in enumerate(counts)}
    for i in range(5):
        cells[f"pair-{i + 1}-1"] = counts[2 * i] + counts[2 * i + 1]

    low_counts = np.zeros(genes, dtype=np.int32)
    low_counts[:300] = 1
    cells["few-counts-1"] = low_counts.copy()
    cells["few-counts-1"][0] = 100  # Both few counts and high mitochondrial share.
    low_genes = np.zeros_like(low_counts)
    low_genes[:170] = 10
    cells["few-genes-1"] = low_genes
    high_mito = counts[10].copy()
    high_mito[0] = high_mito.sum()
    cells["high-mito-1"] = high_mito
    boundary = low_counts.copy()
    boundary[100:300] = 2
    cells["exactly-500-1"] = boundary
    exact_mito = boundary.copy()
    exact_mito[0] = 200
    exact_mito[300:401] = 1
    exact_mito[401] = 200
    assert exact_mito.sum() == 1000
    cells["exactly-20-percent-1"] = exact_mito
    cells["high-count-outlier-1"] = counts[4] * 7
    high_hb = counts[5].copy()
    high_hb[1] = high_hb.sum() // 5
    cells["high-hemoglobin-1"] = high_hb
    high_ribo = counts[6].copy()
    high_ribo[2] = high_ribo.sum() // 2
    cells["high-ribosomal-1"] = high_ribo

    folder = root / name / "outs" / "filtered_feature_bc_matrix"
    folder.mkdir(parents=True)
    (folder / "barcodes.tsv").write_text("\n".join(cells) + "\n")
    symbols = ["MT-CO1", "HBA1", "RPS3"] + [f"GENE{i}" for i in range(3, genes)]
    with gzip.open(folder / "features.tsv.gz", "wt") as features:
        features.writelines(f"G{i:06}\t{symbol}\tGene Expression\n"
                            for i, symbol in enumerate(symbols))
    with gzip.open(folder / "matrix.mtx.gz", "wb") as matrix:
        mmwrite(matrix, csr_matrix(np.vstack(list(cells.values())).T))


root = Path(sys.argv[1])
make_sample(root, "ctrl1", seed=721, scale=1)
make_sample(root, "stim1", seed=173, scale=2)
