"""Make mouse comparison tables with a planted response and a quiet cell type."""
from pathlib import Path

import anndata as ad
import numpy as np
import pandas as pd


def term_genes(filename, suffix):
    for line in (reference_dir / filename).read_text().splitlines():
        term, _, *genes = line.split("\t")
        if term.endswith(suffix):
            return {gene.capitalize() for gene in genes if gene}
    raise AssertionError(suffix)


mouse = term_genes("WikiPathways_2019_Mouse.txt", " WP1253")
human = term_genes("GO_Biological_Process_2021.txt", " (GO:0060333)")
planted = sorted(mouse | human)
untested = planted.pop()
background = [f"Other{i}" for i in range(300)]
genes = planted + background + [untested, "duplicate"]
symbols = pd.DataFrame({"gene_symbol": genes[:-1] + [planted[0]]}, index=genes)
ad.AnnData(var=symbols).write_h5ad("results/sc_named.h5ad")

passing_p = np.linspace(.000001, .00001, len(planted))
baseline = [.2] * len(background)
table = pd.DataFrame({
    "gene": genes, "log2FoldChange": [2.] * len(planted) + [-.2] * len(background) + [3., -4.],
    "pvalue": list(passing_p) + baseline + [.000001, .000001],
    "padj": [.01] * len(planted) + baseline + [np.nan, .001],
    "baseMean": [50.] * (len(genes) - 1) + [1.],
})
for label in ["Responders", "Quiet"]:
    target = Path("results/pseudobulk") / label
    target.mkdir(parents=True)
    if label == "Quiet":
        # Low raw p-values here should never count as changed genes.
        table = table.assign(log2FoldChange=2., pvalue=.000001, padj=.8)
    table.to_csv(target / "changed_stimulated_vs_control.csv", index=False)
