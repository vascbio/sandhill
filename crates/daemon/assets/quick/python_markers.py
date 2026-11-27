"""Exploratory Wilcoxon markers from the Python Guide's log expression."""

MARKER_KEY = "rank_genes_groups"
MARKER_COLUMNS = ("cluster", "gene", "avg_log2FC", "pct.1", "pct.2", "p_val", "p_val_adj")
MARKER_FILE = "sc_markers.csv"


def read_clustered_object(path, ad, np, sparse):
    adata = read_guide_object(path, ad, np, sparse)
    cluster = adata.obs.get("cluster")
    if (NORMALISE_INFO not in adata.uns or np.any(adata.X.data < 0)
            or cluster is None or cluster.isna().any() or adata.n_obs == 0 or adata.n_vars == 0):
        raise GuideProblem("Run Normalise and Clusters before using the saved clusters.")
    actual = set(cluster.unique())
    ids = [str(i) for i in range(1, len(actual) + 1)]
    if actual != set(ids):
        raise GuideProblem("The saved clusters must be numbered from 1.")
    return adata, ids


def describe_guide_csv(name, data, text_columns):
    columns = []
    for field in data.columns:
        values = data[field].dropna()
        text = field in text_columns
        column = dict(name=field, kind="text" if text else "number", missing=len(data) - len(values),
                      distinct=int(values.nunique()), examples=values.drop_duplicates().head(8).astype(str).to_list())
        if len(values) and not text:
            column.update(min=float(values.min()), max=float(values.max()), whole=bool((values % 1 == 0).all()))
        columns.append(column)
    return dict(name=name, rows=len(data), columns=columns)


def cluster_markers(adata, cluster, ranks, detected, overall, np, pd):
    from scipy.stats import false_discovery_control

    genes = ranks["names"][cluster]
    positions = adata.var_names.get_indexer(genes)
    if len(genes) != adata.n_vars or not np.array_equal(np.sort(positions), np.arange(adata.n_vars)):
        raise GuideProblem(f"OmicVerse did not return every kept gene for cluster {cluster}.")
    fold = ranks["logfoldchanges"][cluster]
    p = ranks["pvals"][cluster]
    adjusted = ranks["pvals_adj"][cluster]
    if (not np.isfinite(fold).all() or not ((0 <= p) & (p <= 1)).all()
            or not np.allclose(adjusted, false_discovery_control(p, method="bh"), rtol=1e-10, atol=0)):
        raise GuideProblem(f"OmicVerse returned invalid fold changes or adjusted p-values for cluster {cluster}.")
    in_cluster = (adata.obs["cluster"] == cluster).to_numpy()
    inside = np.asarray(detected[in_cluster].sum(axis=0)).ravel()
    pct1 = (inside / in_cluster.sum())[positions]
    pct2 = ((overall - inside) / (~in_cluster).sum())[positions]
    if (not np.allclose(pct1, ranks["pts"].loc[genes, cluster], rtol=1e-6, atol=0)
            or not np.allclose(pct2, ranks["pts_rest"].loc[genes, cluster], rtol=1e-6, atol=0)):
        raise GuideProblem(f"OmicVerse marker detection fractions did not match the log values for cluster {cluster}.")
    keep = (fold >= 0.25) & (p < 0.01) & (pct1 >= 0.25)
    return pd.DataFrame(dict(zip(MARKER_COLUMNS, (
        cluster, genes[keep], fold[keep], pct1[keep], pct2[keep], p[keep], adjusted[keep],
    )))).sort_values(["p_val_adj", "avg_log2FC", "gene"], ascending=[True, False, True])


def marker_figure(ov, adata, top):
    from matplotlib import pyplot as plt

    shown = list(dict.fromkeys(gene for row in top for gene in row["genes"][:3]))
    if not shown:
        return []
    title = "Top cluster marker genes"
    figure = ov.pl.dotplot(adata, var_names=shown, groupby="cluster", use_raw=False,
                           layer=None, log=False, expression_cutoff=0.0, mean_only_expressed=False,
                           standard_scale="var", cmap="Spectral_r", dendrogram=False, title=title,
                           show=False, save=False, return_fig=True)
    if figure is None:
        raise GuideProblem("OmicVerse did not draw the marker dot plot.")
    plt.close(figure)
    return [("marker-dotplot", title, figure)]


def sc_markers_python(request, context, figures, directory=None):
    facts = runtime(context, samples=False)
    need_packages(("anndata", "numpy", "pandas", "scipy", "statsmodels", "matplotlib", "marsilea", "h5py"))
    path = Path(request["input"])
    output = (directory or path.parent) / MARKER_FILE
    stdout = sys.stdout
    print("Finding marker genes…", file=stdout, flush=True)
    with warnings.catch_warnings(), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        import anndata as ad
        import numpy as np
        import omicverse as ov
        import pandas as pd
        from scipy import sparse

        adata, ids = read_clustered_object(path, ad, np, sparse)
        cells = adata.obs["cluster"].value_counts()
        tested = [cluster for cluster in ids if min(cells[cluster], adata.n_obs - cells[cluster]) >= 3]
        rows = []
        if tested:
            print(f"Finding marker genes… testing {adata.n_vars:,} genes with Wilcoxon", file=stdout, flush=True)
            ov.single.find_markers(
                adata, groupby="cluster", method="wilcoxon", n_genes=adata.n_vars, key_added=MARKER_KEY,
                use_raw=False, layer=None, groups=tested, reference="rest", corr_method="benjamini-hochberg",
                rankby_abs=False, tie_correct=False, pts=True, backend=GUIDE_BACKEND,
            )
            ranks = adata.uns.get(MARKER_KEY, {})
            if not {"names", "pvals", "pvals_adj", "logfoldchanges", "pts", "pts_rest"} <= ranks.keys():
                raise GuideProblem("OmicVerse did not return the Wilcoxon marker statistics.")
            detected = adata.X > 0
            overall = np.asarray(detected.sum(axis=0)).ravel()
            rows = [cluster_markers(adata, cluster, ranks, detected, overall, np, pd) for cluster in tested]
            facts["checks"].append(check("pass", f"Marker detection fractions and adjusted p-values were checked against all {adata.n_vars:,} kept genes."))
        table = pd.concat(rows, ignore_index=True) if rows else pd.DataFrame(columns=MARKER_COLUMNS)
        by_cluster = {cluster: group for cluster, group in table.groupby("cluster", sort=False)}
        top = []
        for cluster in ids:
            genes = by_cluster[cluster]["gene"].head(5).to_list() if cluster in by_cluster else []
            top.append({"cluster": cluster, "genes": genes})
            if not genes:
                if len(ids) == 1:
                    reason = "there is no other cluster to compare it with."
                elif cluster not in tested:
                    reason = "the Wilcoxon test needs at least three cells on each side."
                else:
                    reason = "no markers were returned with these filters."
                facts["checks"].append(check("warning", f"Cluster {cluster}: {reason}"))

        with guide_plot_style(ov):
            saved = publish_guided_object(output, None, figures, marker_figure(ov, adata, top) if figures else [],
                                          tables=[(output, table)])
        display_guide_figures(output.parent.parent, saved)

    leaders = "; ".join(f"Cluster {row['cluster']}: {row['genes'][0] if row['genes'] else 'none'}" for row in top)
    count = adata.n_vars if tested else 0
    facts.update(rows=len(table), top=top, genes_tested=count, method="wilcoxon", exploratory=True,
                 outputs=[f"results/{MARKER_FILE}"])
    if tested:
        facts["methods"] += (f" OmicVerse’s Wilcoxon rank-sum test compared each testable cluster with the other cells "
                             f"on the log values of all {count:,} kept genes. Benjamini–Hochberg adjustment used all "
                             "genes in each comparison. Exported genes had raw p < 0.01, log2 fold change at least "
                             "0.25 and detection in at least 25% of cells in the cluster.")
        method = "by OmicVerse’s Wilcoxon test on all kept genes"
    else:
        facts["methods"] += " No cluster had enough cells on both sides for the Wilcoxon test."
        method = "with too few cells for a Wilcoxon comparison"
    facts["methods"] += " Markers describe the clusters formed from these cells. They aren’t evidence that a condition changed a gene."
    sentence = (f"{len(table):,} exploratory markers from {path.name}, {method}. {leaders}. "
                "Markers describe clusters. They aren’t evidence that a condition changed a gene.")
    return {"facts": facts, "sentence": sentence, "table": describe_guide_csv(output.stem, table, ("cluster", "gene")),
            "figures": saved}
