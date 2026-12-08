"""The Python Guide's Clusters step, reusing the saved PCA or Harmony."""
import re


RESOLUTIONS = [value / 10 for value in range(2, 16)]
MIN_AUTO_CLUSTERS = 3


class ResolutionProgress(io.StringIO):
    """Translate the real and shuffled-data progress printed by OmicVerse."""

    def __init__(self, progress):
        super().__init__()
        self.progress = progress
        self.completed = {"real": 0, "null": 0}

    def write(self, text):
        for phase in re.findall(r"^\s*\[(real|null)\] r=", text, re.MULTILINE):
            self.completed[phase] += 1
            label = "Choosing a resolution" if phase == "real" else "Checking shuffled data"
            self.progress(f"{label}: {self.completed[phase]} of {len(RESOLUTIONS)} tried…")
            # The Guide's thin bar for the phase (Juanjose, 2026-12-07, Q927).
            self.progress(f"SANDHILL_QUICK_PROGRESS {self.completed[phase]} {len(RESOLUTIONS)} {label}")
        return super().write(text)


def cluster_graph(adata, automatic, ov, ad, np):
    info = adata.uns.get(NORMALISE_INFO, {})
    key = info.get("embedding")
    dims = int(info.get("dims", 0))
    if not dims or key not in ("X_pca", "X_pca_harmony", "X_harmony") or SIZE_FACTOR not in adata.obs:
        raise GuideProblem("Run Normalise before finding clusters.")
    if automatic:
        if adata.n_obs < 50:
            raise GuideProblem("Choose Set It to find clusters with fewer than 50 cells.")
        if "highly_variable" not in adata.var or not adata.var["highly_variable"].any():
            raise GuideProblem("The normalised object is missing its variable genes. Run Normalise again.")
        # OmicVerse permutes each column of X when building its null. Use
        # exactly the scaled variable genes that supplied the real PCA.
        graph = scaled_variable_copy(adata, ov, ad)
        graph.X = graph.layers["scaled"]
        del graph.layers["scaled"]
    else:
        graph = ad.AnnData(obs=adata.obs[[]].copy(), shape=(adata.n_obs, 0))
    for basis in dict.fromkeys(("X_pca", key)):
        graph.obsm[basis] = require_embedding(
            adata, basis, dims, "The normalised object is missing its PCA or Harmony coordinates. Run Normalise again.", np,
        )
    neighbors = min(15, adata.n_obs - 1)
    ov.pp.neighbors(
        graph, n_neighbors=neighbors, n_pcs=dims, use_rep=key, knn=True,
        random_state=GUIDE_SEED, n_jobs=1, method="umap", transformer=None,
        metric="euclidean", metric_kwds={}, key_added=None, copy=False, backend=GUIDE_BACKEND,
    )
    if not {"distances", "connectivities"}.issubset(graph.obsp) or "neighbors" not in graph.uns:
        raise GuideProblem("OmicVerse did not return the neighbour graph.")
    return graph, key, dims, neighbors


def choose_resolution(ov, graph, progress, np):
    with contextlib.redirect_stdout(ResolutionProgress(progress)):
        graph, resolution, scores = ov.single.auto_resolution(
            graph, resolutions=RESOLUTIONS, method="bootstrap-ari", n_subsamples=5,
            subsample_frac=0.8, use_null_correction=True, n_null_subsamples=3, null_seed=42,
            null_layer=None, gamma_min=0.05, gamma_max=3.0, n_partitions=30,
            min_clusters=MIN_AUTO_CLUSTERS, key_added="cluster", random_state=GUIDE_SEED, verbose=True,
        )
    fields = ["stability_real", "stability_null", "excess_stability", "std_real", "n_clusters"]
    if (list(scores.index) != RESOLUTIONS or not set(fields).issubset(scores.columns)
            or not np.isfinite(scores[fields]).all().all()):
        raise GuideProblem("OmicVerse did not return the stability curve for all 14 resolutions.")
    observed = scores["stability_real"] - scores["stability_null"]
    eligible = scores[scores["n_clusters"] >= MIN_AUTO_CLUSTERS]
    if (not np.allclose(observed, scores["excess_stability"]) or eligible.empty
            or resolution != eligible["excess_stability"].idxmax()
            or graph.uns.get("autoResolution", {}).get("best_resolution") != resolution
            or "cluster" not in graph.obs or graph.obs["cluster"].nunique() != scores.at[resolution, "n_clusters"]):
        raise GuideProblem("OmicVerse's chosen resolution did not match the stability curve and cluster labels.")
    return graph, float(resolution), scores


def cluster_membership(graph, adata, checks, integrated, pd):
    labels = graph.obs.get("cluster")
    if labels is None or labels.isna().any() or not labels.astype(str).str.fullmatch(r"[0-9]+").all():
        raise GuideProblem("OmicVerse did not return numeric cluster labels for all cells.")
    old = sorted(labels.astype(str).unique(), key=int)
    order = [str(i) for i in range(1, len(old) + 1)]
    adata.obs["cluster"] = pd.Categorical(labels.astype(str).map(dict(zip(old, order))), order)
    sample = adata.obs["sample"].astype("category").cat.remove_unused_categories()
    by_sample = pd.crosstab(adata.obs["cluster"], sample)
    rows = []
    suggest = False
    for label, row in by_sample.iterrows():
        cells = int(row.sum())
        main_sample = row.idxmax()
        count = int(row[main_sample])
        if len(row) > 1 and cells >= 20 and count * 10 >= 9 * cells:
            suggest = True
            text = f"Cluster {label} has {count:,} of {cells:,} cells from {main_sample}."
            if not integrated:
                text += " Correct for Sample Differences may help, unless this is a sample-specific cell type."
            checks.append(check("warning", text))
        rows.append({"cluster": label, "cells": cells, "samples": {name: int(n) for name, n in row.items()}})
    if len(by_sample.columns) > 1 and (by_sample > 0).all().all():
        n = len(by_sample.columns)
        word = {2: "two", 3: "three", 4: "four"}.get(n, str(n))
        checks.append(check("pass", f"Every cluster mixes cells from all {word} samples."))
    return rows, suggest


def guide_cell_cycle(ov, adata, checks, np, pd):
    species = guide_species(adata)
    random_state = np.random.get_state()
    try:
        ov.pp.score_genes_cell_cycle(adata, species=species, s_genes=None, g2m_genes=None)
    except (ValueError, RuntimeError) as error:
        if not str(error).startswith(("No valid genes were passed", "No control genes found")):
            raise
        for key in ("S_score", "G2M_score"):
            if key in adata.obs:
                del adata.obs[key]
        adata.obs["phase"] = pd.Categorical(["Unscored"] * adata.n_obs)
        checks.append(check("warning", "Cell-cycle phase could not be scored with the available genes."))
        return False, species
    finally:
        np.random.set_state(random_state)
    if (not {"S_score", "G2M_score", "phase"}.issubset(adata.obs)
            or not np.isfinite(adata.obs[["S_score", "G2M_score"]]).all().all()
            or not adata.obs["phase"].isin(("G1", "S", "G2M")).all()):
        raise GuideProblem("OmicVerse did not return valid cell-cycle scores and phases.")
    return True, species


def cluster_figures(ov, adata, scores, resolution):
    designs = []
    if scores is not None:
        figure = guide_figure(6.8, 4.2)
        ov.pl.auto_resolution_curve(
            scores=scores, best=resolution, show_real=True, show_null=True, show_excess=True,
            ax=figure.subplots(), title="Resolution stability", show=False,
        )
        designs.append(("resolution-stability", "Resolution stability", figure))
    maps = [("cluster", "cluster", "UMAP by cluster"), ("phase", "cell-cycle", "UMAP by cell-cycle phase")]
    if adata.obs["sample"].nunique() > 1:
        maps.append(("sample", "sample", "UMAP by sample"))
    if "condition" in adata.obs and adata.obs["condition"].nunique() > 1:
        maps.append(("condition", "condition", "UMAP by condition"))
    for field, suffix, title in maps:
        figure = guide_figure(7.0, 4.6)
        ov.pl.embedding(adata, basis="X_umap", color=field, ax=figure.subplots(),
                        frameon="small", use_raw=False, title=title, show=False)
        designs.append((f"umap-by-{suffix}", title, figure))
    return designs


def sc_cluster_python(request, context, figures):
    facts = runtime(context, samples=False)
    need_packages(("anndata", "numpy", "pandas", "scipy", "scanpy", "scikit-learn", "umap-learn", "h5py", "matplotlib"))
    settings = request["settings"]
    automatic = settings["mode"] == "automatic"
    output = Path(request["output"])
    stdout = sys.stdout

    def progress(text):
        print(text, file=stdout, flush=True)

    progress("Finding clusters…")
    with warnings.catch_warnings(), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        import anndata as ad
        import numpy as np
        import omicverse as ov
        import pandas as pd
        from scipy import sparse

        with guide_plot_style(ov):
            adata = read_guide_object(request["input"], ad, np, sparse)
            if adata.n_obs < 3:
                raise GuideProblem("Clusters needs at least three cells.")
            progress("Finding clusters… finding neighbours")
            graph, key, dims, neighbors = cluster_graph(adata, automatic, ov, ad, np)
            integrated = key != "X_pca"
            scores = None
            if automatic:
                progress("Choosing a resolution…")
                graph, resolution, scores = choose_resolution(ov, graph, progress, np)
                adata.uns["autoResolution"] = graph.uns["autoResolution"]
            else:
                resolution = settings["resolution"]
                progress(f"Finding clusters… Leiden at resolution {resolution:g}")
                ov.pp.leiden(graph, resolution=resolution, random_state=GUIDE_SEED, key_added="cluster",
                             local_iterations=100, max_levels=10, device=None, symmetrize=None, backend=GUIDE_BACKEND)
            if not graph.obs_names.equals(adata.obs_names):
                raise GuideProblem("OmicVerse changed the set or order of cells while finding clusters.")
            rows, suggested = cluster_membership(graph, adata, facts["checks"], integrated, pd)
            progress("Finding clusters… drawing the UMAP")
            ov.pp.umap(
                graph, min_dist=0.5, spread=1.0, n_components=2, maxiter=None, alpha=1.0, gamma=1.0,
                negative_sample_rate=5, init_pos="random" if adata.n_obs == 3 else None,
                random_state=GUIDE_SEED, a=None, b=None, method=None, key_added=None,
                neighbors_key="neighbors", copy=False, backend=GUIDE_BACKEND,
            )
            adata.obsm["X_umap"] = require_embedding(graph, "X_umap", 2, "OmicVerse did not return two UMAP coordinates per cell.", np)
            for matrix in ("connectivities", "distances"):
                adata.obsp[matrix] = graph.obsp[matrix]
            adata.uns["neighbors"] = graph.uns["neighbors"]
            del graph
            progress("Finding clusters… scoring cell-cycle phase")
            scored, species = guide_cell_cycle(ov, adata, facts["checks"], np, pd)
            progress("Finding clusters… saving results")
            saved = publish_guided_object(output, adata, figures,
                                          cluster_figures(ov, adata, scores, resolution) if figures else [])
        display_guide_figures(output.parent.parent, saved)

    phases = {phase: int(n) for phase, n in adata.obs["phase"].value_counts().items() if n}
    curve = scores.reset_index().to_dict("records") if scores is not None else []
    source = "Harmony" if integrated else "PCA"
    facts.update(cells=adata.n_obs, clusters=rows, cluster_count=len(rows), dims=dims,
                 neighbors=neighbors, resolution=resolution, resolution_mode=settings["mode"],
                 stability=curve, embedding=key, integrated=integrated, integration_suggested=suggested,
                 cell_cycle_scored=scored, cell_cycle=phases, outputs=[f"results/{output.name}"])
    method = ("chosen automatically by stability above the shuffled data at resolutions 0.2 to 1.5"
              if automatic else "set by the user")
    sentence = (f"{len(rows):,} clusters from {adata.n_obs:,} cells at resolution {resolution:g}, {method}, "
                f"using {dims} {source} dimensions and {neighbors} neighbours. Saved {output.name}.")
    facts["methods"] += (f" Leiden at resolution {resolution:g}, {method}. OmicVerse used {dims} {source} "
                         f"dimensions, {neighbors} neighbours with Euclidean distance and UMAP minimum distance 0.5 "
                         f"(seed {GUIDE_SEED}). Clusters were numbered from one.")
    if automatic:
        facts["methods"] += (" Resolution stability used five 80% subsamples. The null shuffled each scaled "
                             "variable gene across cells (seed 42), with three subsamples at each resolution.")
    if scored:
        facts["methods"] += f" OmicVerse scored {species} cell-cycle genes and kept all cells."
    return {"facts": facts, "sentence": sentence, "figures": saved}
