"""Save the user's cluster names and offer local SCSA suggestions."""

CLUSTER_NAMES = "sc_cluster_names.csv"


def sc_names_python(request, context, figures):
    facts = runtime(context, samples=False)
    need_packages(("anndata", "numpy", "pandas", "scipy", "matplotlib", "h5py"))
    path, output = Path(request["input"]), Path(request["output"])
    table_path = output.with_name(CLUSTER_NAMES)
    print("Saving cluster names…", flush=True)
    with warnings.catch_warnings(), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        import anndata as ad
        import numpy as np
        import omicverse as ov
        import pandas as pd
        from scipy import sparse

        adata, ids = read_clustered_object(path, ad, np, sparse)
        chosen = {}
        for row in request["names"]:
            cluster = row["cluster"]
            if cluster not in ids:
                raise GuideProblem(f"Unknown cluster: {cluster}.")
            if cluster in chosen:
                raise GuideProblem(f"Cluster named more than once: {cluster}.")
            chosen[cluster] = row
        missing = [cluster for cluster in ids if cluster not in chosen]
        if missing:
            raise GuideProblem(f"Missing clusters: {', '.join(missing)}.")

        rows, evidence = [], []
        membership = adata.obs["cluster"]
        for cluster in ids:
            name = chosen[cluster]["name"].strip() or "Unknown"
            genes = list(dict.fromkeys(chosen[cluster].get("markers", [])))
            selected = (membership == cluster).to_numpy()
            row = dict(cluster=cluster, name=name, cells=int(selected.sum()), markers=genes)
            rows.append(row)
            if not genes:
                evidence.append(f"Cluster {cluster}: {name}. No supporting markers were recorded.")
                continue
            positions = adata.var_names.get_indexer(genes)
            if (positions < 0).any():
                raise GuideProblem(f"Cluster {cluster} has markers not found in RNA: "
                                   + ", ".join(gene for gene, pos in zip(genes, positions) if pos < 0) + ".")
            values = adata.X[selected][:, positions]
            fractions = np.asarray((values > 0).mean(axis=0)).ravel()
            means = np.asarray(values.mean(axis=0)).ravel()
            detail = ", ".join(f"{gene} ({pct:.1%} of cells; mean log-normalised expression {mean:.3g})"
                               for gene, pct, mean in zip(genes, fractions, means))
            evidence.append(f"Cluster {cluster}: {name}. Recorded markers: {detail}.")

        labels = {row["cluster"]: row["name"] for row in rows}
        adata.obs["cell_type"] = pd.Categorical(membership.astype(str).map(labels),
                                                categories=list(dict.fromkeys(labels.values())))
        table = pd.DataFrame([dict(row, markers="; ".join(row["markers"])) for row in rows])
        with guide_plot_style(ov):
            designs = []
            if figures:
                require_embedding(adata, "X_umap", 2, "The saved clusters have no valid UMAP.", np)
                figure = guide_figure(7.0, 4.6)
                title = "UMAP by named cluster"
                ov.pl.embedding(adata, basis="X_umap", color="cell_type", ax=figure.subplots(),
                                frameon="small", use_raw=False, title=title, show=False)
                designs.append(("umap-by-cell-type", title, figure))
            saved = publish_guided_object(output, adata, figures, designs, tables=[(table_path, table)])
        display_guide_figures(output.parent.parent, saved)

    unknown = sum(row["name"] == "Unknown" for row in rows)
    named = len(ids) - unknown
    facts.update(names=rows, named=named, unknown=unknown,
                 outputs=[f"results/{output.name}", f"results/{CLUSTER_NAMES}"])
    facts["methods"] += (" Clusters were named by the user from their marker genes. Empty labels were saved as Unknown. "
                         + " ".join(evidence)
                         + " Marker summaries were recalculated on the log expression. The names are the user’s interpretations.")
    remainder = f"; {unknown} left Unknown" if unknown else ""
    sentence = f"Named {named:,} of {len(ids):,} clusters from {path.name}{remainder}. Saved {output.name} and {CLUSTER_NAMES}."
    return {"facts": facts, "sentence": sentence, "figures": saved,
            "table": describe_guide_csv(table_path.stem, table, ("cluster", "name", "markers"))}


def local_scsa_reference(project, directory):
    import hashlib
    import os
    import stat

    relative, bytes_expected, sha256 = SCSA_REFERENCE
    path = project / relative
    try:
        # The reference is a pickle. Validate the same bytes passed to SCSA.
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        with os.fdopen(fd, "rb") as file:
            info = os.fstat(file.fileno())
            if not stat.S_ISREG(info.st_mode) or info.st_size != bytes_expected:
                raise GuideProblem("The SCSA database is incomplete or different from Sandhill’s copy. Use Get the Database.")
            data = file.read(bytes_expected + 1)
    except FileNotFoundError as error:
        raise GuideProblem("SCSA needs its marker database once. Use Get the Database.") from error
    except OSError as error:
        raise GuideProblem("Could not read the local SCSA database. Use Get the Database.") from error
    if len(data) != bytes_expected or hashlib.sha256(data).hexdigest() != sha256:
        raise GuideProblem("The SCSA database is incomplete or different from Sandhill’s copy. Use Get the Database.")
    staged = directory / path.name
    staged.write_bytes(data)
    return str(staged)


def scsa_matches(annotator, markers, ids, checks, progress, np):
    suggestions = []
    for cluster in ids:
        progress(f"Matching marker genes with SCSA… cluster {cluster}")
        use = markers.loc[(markers["cluster"] == cluster) & (markers["avg_log2FC"] >= annotator.foldchange)
                          & (markers["p_val"] <= annotator.pvalue)]
        use = use.sort_values("avg_log2FC", ascending=False, kind="stable").drop_duplicates("symbol")
        scores, _ = annotator.get_cell_matrix(use, "avg_log2FC", "symbol", "gene", "cellName", True)
        if not scores.empty:
            scores = (scores.loc[np.isfinite(scores["Z-score"])]
                      .sort_values(["Z-score", "Cell Type"], ascending=[False, True]))
        if scores.empty:
            checks.append(check("warning", f"Cluster {cluster}: SCSA found no matching marker genes to score."))
            continue
        best = scores.iloc[0]
        label = best["Cell Type"]
        supported = annotator.cmarkers.loc[annotator.cmarkers["cellName"] == label, "gene"]
        evidence = use.loc[use["symbol"].isin(supported), "gene"].head(5).to_list()
        suggestions.append(dict(cluster=cluster, name=label, score=float(best["Z-score"]),
                                markers=evidence, source="scsa"))
    return suggestions


def sc_suggest_scsa(request, context):
    facts = runtime(context, samples=False)
    need_packages(("anndata", "numpy", "pandas", "scipy", "h5py"))
    path = Path(request["input"])
    project = path.parent.parent
    stdout = sys.stdout

    def progress(text):
        print(text, file=stdout, flush=True)

    progress("Checking the local SCSA database…")
    with (tempfile.TemporaryDirectory(prefix="scsa-", dir=project / ".sandhill") as scratch,
          warnings.catch_warnings(), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO())):
        database = local_scsa_reference(project, Path(scratch))
        import anndata as ad
        import numpy as np
        import pandas as pd
        from omicverse.single._SCSA import Annotator
        from scipy import sparse

        adata, ids = read_clustered_object(path, ad, np, sparse)
        species = request.get("species") or guide_species(adata)
        try:
            markers = pd.read_csv(path.with_name(MARKER_FILE), dtype={"cluster": str, "gene": str}, keep_default_na=False)
        except FileNotFoundError as error:
            raise GuideProblem("Run Marker genes before asking SCSA for suggestions.") from error
        if (list(markers.columns) != list(MARKER_COLUMNS) or not markers["cluster"].isin(ids).all()
                or not markers["gene"].isin(adata.var_names).all()):
            raise GuideProblem("The marker table does not match these clusters. Run Marker genes again.")
        symbols = adata.var.get("gene_symbol", adata.var_names.to_series()).astype(str)
        markers["symbol"] = markers["gene"].map(symbols)

        # Use the SCSA scorer with OmicVerse's defaults and the checked local
        # reference. Its convenience wrapper can download and writes temp/rna.csv.
        annotator = Annotator(foldchange=1.5, weight=100, pvalue=0.05, tissue="All", species=species.title(),
                              target="cellmarker", norefdb=False, MarkerDB=None, db=database, noprint=True,
                              input=None, output=None, source="scanpy", cluster="all", fc=1.5, outfmt="txt",
                              celltype="normal", Gensymbol=True, list_tissue=False, cellrange=None)
        # OmicVerse 2.4.3's shim for the older Pandas pickle refers to an
        # unbound sys. Supply the old class just while loading the checked copy.
        base = pd.core.indexes.base
        with (patch.dict(sys.modules, {"pandas.core.indexes.numeric": base}),
              patch.object(base, "Int64Index", getattr(base, "Int64Index", base.Index), create=True)):
            annotator.load_pickle_module(database)
        annotator.read_tissues_species(tissue="All", species=species.title(), celltype="normal")
        suggested = scsa_matches(annotator, markers, ids, facts["checks"], progress, np)

    facts.update(suggestions=suggested, species=species, database=SCSA_REFERENCE[0])
    facts["methods"] += (f" SCSA compared {species} marker genes with the local CellMarker reference for normal cells "
                         "across all tissues. The score is SCSA’s Z-score.")
    sentence = f"SCSA suggested names for {len(suggested):,} of {len(ids):,} clusters using the local {species} reference."
    return {"facts": facts, "sentence": sentence}
