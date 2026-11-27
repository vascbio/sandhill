"""The Python Guide's Quality check, called after the privacy bootstrap."""
import functools
import warnings


FINAL_MIN_GENES = 200
MIN_CELLS_PER_GENE = 3
NMADS = 5
HB_DISPLAY_PERCENT = 5
QC_METRICS = ("nUMIs", "detected_genes", "mito_perc", "hb_perc", "ribo_perc")
QC_REASONS = {
    "low_genes": "Few genes",
    "low_counts": "Few counts",
    "high_genes": "Too many genes",
    "high_counts": "Too many counts",
    "high_mito": "High % mitochondrial",
    "below_final_min_genes": f"Fewer than {FINAL_MIN_GENES} genes after the first checks",
    "doublets": "Doublets",
}
DOUBLET_LABELS = {"scdblfinder": "scDblFinder (Python)", "scrublet": "Scrublet", "off": "Not checked"}


def quality_input(samples, ad, sc, pd, np, sparse, progress):
    matrices = []
    symbols = {}
    for sample in samples:
        name = sample["name"]
        progress(f"reading {name}")
        try:
            matrix, _, _ = sample_matrix(sample, sc, pd)
            counts = sparse.csr_matrix(matrix.X)
            if not whole_counts(counts.data, np):
                raise GuideProblem("Quality check needs whole, nonnegative raw counts.")
            counts.sum_duplicates()
            counts.eliminate_zeros()
            ids = matrix.var["gene_ids"]
            for gene_id, symbol in zip(ids, matrix.var_names):
                if symbol:
                    symbols.setdefault(gene_id, symbol)
            barcodes = matrix.obs_names
            obs = pd.DataFrame(
                {"barcode": barcodes, "sample": name, "condition": sample.get("condition")},
                index=pd.Index([f"{name}_{barcode}" for barcode in barcodes]),
            )
            matrices.append(ad.AnnData(counts, obs=obs, var=pd.DataFrame(index=pd.Index(ids))))
        except ModuleNotFoundError:
            raise
        except Exception as error:
            raise GuideProblem(f"Sample '{name}': {error}") from error
    joined = ad.concat(matrices, join="outer", fill_value=0) if len(matrices) > 1 else matrices[0]
    if not joined.obs_names.is_unique:
        raise GuideProblem("The sample names and barcodes do not make unique cell names.")
    joined.obs["sample"] = pd.Categorical(joined.obs["sample"], [s["name"] for s in samples])
    joined.obs["condition"] = pd.Categorical(joined.obs["condition"])
    joined.var["gene_id"] = joined.var_names
    joined.var["gene_symbol"] = [symbols.get(gene_id, gene_id) for gene_id in joined.var_names]
    # OmicVerse can make duplicated symbols unique. Keep the original
    # symbols in a column separate from the index used for analysis.
    joined.var_names = pd.Index(joined.var["gene_symbol"]).rename(None)
    return joined


class QualityDoublets:
    """Observe calls before OmicVerse removes their rows from the result."""

    def __init__(self, runtime, progress):
        self.pinned = runtime["environment"] == "sandhill-omicverse"
        self.progress = progress
        self.scored = {}
        self.scrublet = None
        self.fallback = None

    @contextlib.contextmanager
    def observe(self):
        from omicverse.pp import _qc, _scrublet
        from omicverse.utils._versions import version_at_least

        version = package_version("pyscdblfinder")
        self.fallback = f"OmicVerse declined pyscdblfinder {version}"
        try:
            from pyscdblfinder import ScDblFinder
        except ImportError as error:
            loaded = None
            self.fallback = f"pyscdblfinder could not be loaded: {error}"
        else:
            loaded = ScDblFinder
            minimum = _qc._MIN_PYSCDBLFINDER
            if not version_at_least("pyscdblfinder", minimum)[0]:
                self.fallback = f"pyscdblfinder {version} is older than OmicVerse needs ({minimum})"

        with contextlib.ExitStack() as stack:
            if loaded is not None:
                run = loaded.run

                @functools.wraps(run)
                def observed_run(finder, *args, **kwargs):
                    groups = finder.adata.obs["sample"].unique()
                    if len(groups) != 1 or groups[0] in self.scored:
                        raise GuideProblem("scDblFinder did not score each sample separately.")
                    sample = groups[0]
                    self.progress(f"finding doublets in {sample}")
                    # Some own environments can supply a CUDA neighbour
                    # callback even when OmicVerse's QC is in CPU mode.
                    kwargs.pop("knn_fn", None)
                    try:
                        result = run(finder, *args, **kwargs)
                    except ModuleNotFoundError:
                        raise
                    except Exception as error:
                        raise GuideProblem(f"scDblFinder (Python) stopped in {sample}: {error}") from error
                    obs = finder.adata.obs
                    labels = obs.get("scDblFinder_class")
                    if labels is None or not labels.isin(("singlet", "doublet")).all() or "scDblFinder_score" not in obs:
                        raise GuideProblem(f"scDblFinder (Python) did not return calls and scores in {sample}.")
                    self.scored[sample] = obs["scDblFinder_score"].to_frame("score").assign(called=labels == "doublet")
                    return result

                stack.enter_context(patch.object(loaded, "run", observed_run))

            scrublet = _scrublet.scrublet

            @functools.wraps(scrublet)
            def observed_scrublet(adata, *args, **kwargs):
                if self.pinned:
                    raise GuideProblem(
                        "The doublet finder fell back to Scrublet, so the step stopped: "
                        f"scDblFinder (Python) couldn’t start in sandhill-omicverse ({self.fallback}).",
                        doublet_fallback=self.fallback,
                    )
                self.progress("finding doublets with Scrublet")
                result = scrublet(adata, *args, **kwargs)
                if {"doublet_score", "predicted_doublet"}.issubset(adata.obs.columns):
                    self.scrublet = adata.obs[["doublet_score", "predicted_doublet"]].copy()
                    self.scrublet.columns = ["score", "called"]
                return result

            stack.enter_context(patch.object(_scrublet, "scrublet", observed_scrublet))
            yield

    def result(self, filtered, eligible, source, pd, np):
        method = filtered.uns.get("status_args", {}).get("qc", {}).get("doublets_method")
        if method == "scdblfinder" and self.scored and self.scrublet is None:
            for sample, calls in self.scored.items():
                expected = source.index[eligible & (source["sample"] == sample)]
                if not calls.index.equals(expected):
                    raise GuideProblem(f"scDblFinder (Python) did not score the eligible cells in {sample}.")
            calls = pd.concat(self.scored.values())
        elif method == "scrublet" and self.scrublet is not None and not self.scored:
            calls = self.scrublet
        else:
            raise GuideProblem("OmicVerse did not confirm which doublet method produced the calls and scores.")
        if not calls.index.is_unique or set(calls.index) != set(source.index[eligible]):
            raise GuideProblem("The doublet scores do not match the cells that passed the quality cutoffs.")
        if (not pd.api.types.is_bool_dtype(calls["called"]) or calls["called"].isna().any()
                or not np.isfinite(calls["score"]).all()
                or not calls["score"].between(0, 1).all()):
            raise GuideProblem(f"{DOUBLET_LABELS[method]} did not return valid doublet calls and scores.")
        kept_scores = filtered.obs.get("doublet_score")
        kept_calls = filtered.obs.get("predicted_doublet")
        if (kept_scores is None or kept_calls is None or kept_calls.isna().any() or kept_calls.any()
                or not filtered.obs_names.isin(calls.index).all()
                or not np.allclose(kept_scores, calls["score"].loc[filtered.obs_names], rtol=1e-6, atol=1e-8)):
            raise GuideProblem("The filtered result did not keep the expected doublet scores and calls.")
        return method, calls


def quality_bounds(obs, cov, minimum, mads, np):
    if not mads:
        return minimum, None
    centre = np.median(obs[cov])
    spread = NMADS * np.median(np.abs(obs[cov] - centre))
    low = centre - spread
    return float(low if low > 0 else minimum), float(centre + spread)


def quality_reasons(obs, samples, cutoffs, pd, np):
    columns = set(QC_METRICS) | {"passing_mt", "passing_nUMIs", "passing_ngenes"}
    if not columns.issubset(obs.columns) or obs[list(QC_METRICS[:2])].isna().any().any():
        raise GuideProblem("OmicVerse did not return the expected per-cell quality measurements and checks.")
    reasons = pd.DataFrame(False, index=obs.index, columns=list(QC_REASONS))
    bounds = {}
    for sample in samples:
        name = sample["name"]
        group = obs.loc[obs["sample"] == name]
        mads = cutoffs["mode"] == "mads"
        bounds[name] = {}
        for metric, label, flag in (
            ("nUMIs", "counts", "passing_nUMIs"),
            ("detected_genes", "genes", "passing_ngenes"),
        ):
            low, high = quality_bounds(group, metric, cutoffs[f"min_{label}"], mads, np)
            bounds[name].update({f"min_{label}": low, f"max_{label}": high})
            below = group[metric] <= low
            above = (group[metric] >= high) if high is not None else False
            reasons.loc[group.index, f"low_{label}"] = below
            reasons.loc[group.index, f"high_{label}"] = above
            if not np.array_equal(~(below | above), group[flag]):
                raise GuideProblem(f"OmicVerse's {label} checks do not match the cutoffs for {name}.")
    mitochondrial = obs["mito_perc"]
    if not np.array_equal(mitochondrial < cutoffs["max_mito"] / 100, obs["passing_mt"]):
        raise GuideProblem("OmicVerse's mitochondrial checks do not match the cutoff.")
    reasons["high_mito"] = ~obs["passing_mt"] & np.isfinite(mitochondrial)
    passed = obs["passing_mt"] & obs["passing_nUMIs"] & obs["passing_ngenes"]
    reasons["below_final_min_genes"] = passed & (obs["detected_genes"] < FINAL_MIN_GENES)
    return reasons, bounds, passed & ~reasons["below_final_min_genes"]


def check_filtered_counts(filtered, original, counts, gene_ids, kept, np, sparse):
    if not filtered.obs_names.equals(original.obs_names[kept]):
        raise GuideProblem("OmicVerse's filtered cells do not agree with its quality and doublet calls.")
    if not filtered.n_vars:
        raise GuideProblem(f"No genes were expressed in at least {MIN_CELLS_PER_GENE} cells after filtering.")
    if "gene_id" not in filtered.var or not filtered.var["gene_id"].is_unique:
        raise GuideProblem("OmicVerse did not preserve the gene IDs in the filtered result.")
    positions = gene_ids.get_indexer(filtered.var["gene_id"])
    if "counts" not in filtered.layers or np.any(positions < 0):
        raise GuideProblem("OmicVerse did not preserve the raw counts layer and its gene IDs.")
    if not sparse.issparse(filtered.X) or not sparse.issparse(filtered.layers["counts"]):
        raise GuideProblem("OmicVerse did not preserve the sparse raw counts.")
    rows = np.flatnonzero(kept)
    for start in range(0, len(rows), 2048):
        end = start + 2048
        expected = counts[rows[start:end]][:, positions]
        for matrix in (filtered.X, filtered.layers["counts"]):
            if (matrix[start:end] != expected).nnz:
                raise GuideProblem("OmicVerse changed raw counts in the filtered result.")
    if not filtered.obs[["sample", "barcode", "condition"]].equals(
        original.obs.loc[filtered.obs_names, ["sample", "barcode", "condition"]]
    ):
        # AnnData can drop unused categories during slicing. Values must agree.
        if not filtered.obs[["sample", "barcode", "condition"]].astype(object).equals(
            original.obs.loc[filtered.obs_names, ["sample", "barcode", "condition"]].astype(object)
        ):
            raise GuideProblem("OmicVerse changed which samples or conditions the filtered cells belong to.")


def summarize_quality(obs, samples, reasons, bounds, kept, cutoffs, calls, checks, np):
    rows = []
    sentences = []
    high_hb = obs["hb_perc"] > HB_DISPLAY_PERCENT / 100
    for sample in samples:
        name = sample["name"]
        group = obs["sample"] == name
        cells, retained = int(group.sum()), int((group & kept).sum())
        reason_counts = {key: int(n) for key, n in reasons.loc[group].sum().items()}
        if cutoffs["mode"] == "fixed":
            reason_counts.update(high_counts=None, high_genes=None)
        if calls is None:
            reason_counts["doublets"] = None
        hb_cells = int((group & high_hb).sum())
        median = obs.loc[group, ["hb_perc", "ribo_perc"]].median() * 100
        rows.append({
            "sample": name, "cells": cells, "kept": retained, "removed": cells - retained,
            **reason_counts, **bounds[name], "max_mito": cutoffs["max_mito"],
            "high_hb": hb_cells, "high_hb_kept": int((group & kept & high_hb).sum()),
            "max_hb": HB_DISPLAY_PERCENT,
            "median_hb": float(median["hb_perc"]) if np.isfinite(median["hb_perc"]) else None,
            "median_ribo": float(median["ribo_perc"]) if np.isfinite(median["ribo_perc"]) else None,
            "cells_scored": int(obs.loc[calls.index, "sample"].eq(name).sum()) if calls is not None else None,
        })
        text = kept_cells(retained, cells, name)
        causes = [f"{counted(reason_counts[key], 'cell', 'cells')} with {label.lower()}"
                  if key != "doublets" else counted(reason_counts[key], "doublet", "doublets")
                  for key, label in QC_REASONS.items() if reason_counts[key]]
        sentences.append(text + (f": {', '.join(causes)}." if causes else "."))
        if not retained:
            checks.append(check("fail", f"Sample '{name}' kept no cells. Review its quality cutoffs."))
        elif 2 * retained <= cells:
            compared = "fewer than half" if 2 * retained < cells else "half"
            checks.append(check("warning", f"Sample '{name}' kept {compared} of its cells "
                                          f"({retained:,} of {cells:,}). Review its quality cutoffs."))
        if hb_cells * 100 >= cells:
            checks.append(check("warning", f"Sample '{name}': {hb_cells:,} of {counted(cells, 'cell', 'cells')} had more "
                                          f"than {HB_DISPLAY_PERCENT}% hemoglobin. Hemoglobin is measured only."))
    if all(2 * row["kept"] > row["cells"] for row in rows):
        checks.append(check("pass", "Every sample kept more than half of its cells."))
    return rows, sentences


def run_omicverse_quality(ov, adata, mode, thresholds, doublets):
    return ov.pp.qc(
        adata, mode=mode, min_cells=MIN_CELLS_PER_GENE, min_genes=FINAL_MIN_GENES,
        nmads=NMADS, max_cells_ratio=1, max_genes_ratio=1, batch_key="sample",
        doublets=doublets, doublets_method="scdblfinder", filter_doublets=True,
        path_viz=None, tresh=thresholds, mt_startswith="auto", mt_genes=None,
        ribo_startswith=("RPS", "RPL"), ribo_genes=None, hb_startswith="^HB[^(P)]",
        hb_genes=None, use_gpu=False, batch_wise_mad=None, backend="cpp",
    )


def sc_quality_python(request, context, figures):
    facts = runtime(context, samples=False)
    facts["methods"] = "Scanpy read the filtered 10x matrices for quality filtering."
    samples = request["samples"]
    cutoffs = request["cutoffs"]
    doublets = cutoffs["doublets"]
    need_packages(("scanpy", "anndata", "numpy", "pandas", "scipy", "h5py", "matplotlib"))
    if doublets:
        need_packages(("pyscdblfinder",))
    stdout = sys.stdout

    def progress(detail=None):
        text = "Checking cell quality…" + (f" {detail}" if detail else "")
        print(text, file=stdout, flush=True)

    progress()
    with warnings.catch_warnings(), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        import anndata as ad
        import numpy as np
        import omicverse as ov
        import pandas as pd
        import scanpy as sc
        from scipy import sparse

        adata = quality_input(samples, ad, sc, pd, np, sparse, progress)
        gene_ids = pd.Index(adata.var["gene_id"])
        raw = adata.X.copy()
        adata.layers["counts"] = adata.X
        trace = QualityDoublets(facts["python"], progress)
        mads = cutoffs["mode"] == "mads"
        thresholds = {"mito_perc": cutoffs["max_mito"] / 100,
                      "nUMIs": cutoffs["min_counts"], "detected_genes": cutoffs["min_genes"]}
        with guide_plot_style(ov):
            try:
                with trace.observe() if doublets else contextlib.nullcontext():
                    filtered = run_omicverse_quality(ov, adata, "mads" if mads else "seurat", thresholds, doublets)
            except (GuideProblem, ModuleNotFoundError):
                raise
            except Exception as error:
                flags = ["passing_mt", "passing_nUMIs", "passing_ngenes"]
                if set(flags).issubset(adata.obs.columns) and not (
                    adata.obs[flags].all(axis=1) & (adata.obs["detected_genes"] >= FINAL_MIN_GENES)
                ).any():
                    raise GuideProblem("No cells passed the quality cutoffs. Review them and run again.") from error
                raise GuideProblem(f"OmicVerse could not finish the quality check: {error}") from error

            if not isinstance(filtered, ad.AnnData):
                raise GuideProblem("OmicVerse did not return a filtered single-cell object.")
            reasons, bounds, eligible = quality_reasons(adata.obs, samples, cutoffs, pd, np)
            if not eligible.any():
                raise GuideProblem("No cells passed the quality cutoffs. Review them and run again.")
            method, calls = trace.result(filtered, eligible, adata.obs, pd, np) if doublets else ("off", None)
            if calls is not None:
                reasons.loc[calls.index, "doublets"] = calls["called"]
            kept = eligible & ~reasons["doublets"]
            if not np.array_equal(kept, ~reasons.any(axis=1)):
                raise GuideProblem("The quality check and its removal reasons do not agree.")
            check_filtered_counts(filtered, adata, raw, gene_ids, kept, np, sparse)
            checks = facts["checks"]
            if method == "scdblfinder":
                checks.append(check("pass", "Doublets found with scDblFinder (Python), the method asked for."))
            elif method == "scrublet":
                checks.append(check("warning", f"The doublet finder fell back to Scrublet ({trace.fallback})."))
            else:
                checks.append(check("warning", "Doublets were not checked."))
            rows, sentences = summarize_quality(adata.obs, samples, reasons, bounds, kept, cutoffs, calls, checks, np)
            save = all(row["kept"] for row in rows)
            output = Path(request["output"])
            designs = []
            if figures:
                progress("drawing figures")
                designs = [
                    ("cell-quality-metrics", "Cell quality metrics", quality_violins(ov, adata.obs, rows, mads, ad)),
                    ("filter-outcomes", "Quality check outcomes", quality_outcomes(ov, adata.obs, reasons, pd)),
                ]
            saved_figures = publish_guided_object(output, filtered if save else None, figures, designs)

    if saved_figures:
        with warnings.catch_warnings():
            display_guide_figures(output.parent.parent, saved_figures)
    if save:
        sentences.append(f"Saved {output.name}.")
    method_text = {
        "scdblfinder": f"scDblFinder (Python), pyscdblfinder {package_version('pyscdblfinder')}, scored each sample separately after filtering.",
        "scrublet": f"Scrublet was used after filtering ({trace.fallback}).",
        "off": "Doublets were not checked.",
    }
    rules = (
        f"{NMADS} median absolute deviations either way in each sample, using the chosen minimum when a lower bound was zero or negative"
        if mads else f"more than {cutoffs['min_counts']:g} counts and {cutoffs['min_genes']:g} genes"
    )
    facts.update(
        samples=rows, cells=adata.n_obs, kept=filtered.n_obs, removed=adata.n_obs - filtered.n_obs,
        doublets=int(reasons["doublets"].sum()) if doublets else None,
        doublet_method=method, doublet_method_label=DOUBLET_LABELS[method],
        doublet_fallback=trace.fallback if method == "scrublet" else None,
        doublets_per_sample=True if method == "scdblfinder" else None,
        outputs=[f"results/{output.name}"] if save else [],
    )
    facts["methods"] += (f" Quality thresholds were {rules}, with mitochondrial share below "
                         f"{cutoffs['max_mito']:g}%. Final filtering required at least {FINAL_MIN_GENES} genes "
                         f"per cell and expression in at least {MIN_CELLS_PER_GENE} cells per gene. "
                         f"Hemoglobin and ribosomal shares were measured only. {method_text[method]}")
    return {"facts": facts, "sentence": " ".join(sentences), "figures": saved_figures}
