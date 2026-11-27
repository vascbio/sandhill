"""The Python Guide's Normalise step, keeping the filtered gene panel."""


NORMALISE_TOTAL = 500_000
GUIDE_SEED = 0
GUIDE_BACKEND = "cpp"
SIZE_FACTOR = "normalisation_factor"
NORMALISE_INFO = "sandhill_normalise"


def read_guide_object(path, ad, np, sparse):
    adata = ad.read_h5ad(path)
    counts = adata.layers.get("counts")
    if (not sparse.issparse(counts) or not whole_counts(counts.data, np)
            or not sparse.issparse(adata.X) or not np.isfinite(adata.X.data).all()):
        raise GuideProblem(f"{Path(path).name} needs sparse expression and a layer of whole raw counts.")
    if (not adata.obs_names.is_unique or not adata.var_names.is_unique
            or "gene_id" not in adata.var or not adata.var["gene_id"].is_unique
            or adata.var["gene_id"].isna().any()
            or "sample" not in adata.obs or adata.obs["sample"].isna().any()):
        raise GuideProblem(f"{Path(path).name} did not preserve the cell, sample and gene names.")
    return adata


def guide_species(adata):
    symbols = adata.var.get("gene_symbol", adata.var_names)
    human = sum(name.startswith("MT-") for name in symbols)
    mouse = sum(name.startswith("mt-") for name in symbols)
    return "mouse" if mouse > human else "human"


def preprocess_guide(ov, adata, features, ad, np):
    from omicverse.pp import _preprocess

    counts = adata.layers["counts"]
    if (adata.X != counts).nnz:
        raise GuideProblem("The quality-filtered object needs raw counts in both X and the counts layer.")
    work = ad.AnnData(counts.tocsr(copy=True), obs=adata.obs[[]].copy(), var=adata.var.copy())
    normalize_total = _preprocess.normalize_total

    def with_size_factors(obj, **kwargs):
        return normalize_total(obj, key_added=SIZE_FACTOR, **kwargs)

    # Preprocess drops genes seen in fewer than 0.05% of cells. Record its
    # size factors in order to extend the same log transform to every gene.
    with patch.object(_preprocess, "normalize_total", with_size_factors):
        work = ov.pp.preprocess(
            work, mode="shiftlog|pearson", target_sum=NORMALISE_TOTAL, n_HVGs=features,
            organism=guide_species(adata), no_cc=False, batch_key=None, identify_robust=True,
            exclude_highly_expressed=True, backend=GUIDE_BACKEND,
        )
    factor = work.obs.get(SIZE_FACTOR)
    if not work.obs_names.equals(adata.obs_names) or factor is None:
        raise GuideProblem("OmicVerse did not return a size factor for every filtered cell.")
    if not np.isfinite(factor).all() or (factor <= 0).any():
        raise GuideProblem("Some cells had no counts to set a normalisation size. Review the Quality check.")
    positions = adata.var_names.get_indexer(work.var_names)
    kept_counts = work.layers.get("counts")
    if kept_counts is None or np.any(positions < 0) or (counts[:, positions] != kept_counts).nnz:
        raise GuideProblem("OmicVerse did not preserve the raw counts of the genes it used.")
    full_log = counts.astype(work.X.dtype).multiply(1 / factor.to_numpy()[:, None]).tocsr()
    np.log1p(full_log.data, out=full_log.data)
    if not np.isfinite(full_log.data).all() or np.max(np.abs((full_log[:, positions] - work.X).data), initial=0) > 2e-5:
        raise GuideProblem("The log values do not match OmicVerse's normalisation factors.")
    adata.X = full_log
    adata.obs[SIZE_FACTOR] = factor
    return work


def record_variable_genes(ov, adata, work, features, np):
    selected = work.var.get("highly_variable")
    if selected is None or selected.isna().any() or not selected.any():
        raise GuideProblem("OmicVerse did not return variable genes for PCA.")
    adata.var["highly_variable"] = selected.reindex(adata.var_names, fill_value=False)
    adata.var["highly_variable_features"] = adata.var["highly_variable"]
    # Measure the full panel for the plot if preprocess selected variable
    # genes from a smaller panel. Keep preprocess's actual selection.
    measured = work.var
    if work.n_vars < adata.n_vars:
        measured = ov.pp.experimental.highly_variable_genes(
            adata, theta=100, clip=None, n_top_genes=min(features, adata.n_vars),
            batch_key=None, chunksize=1000, flavor="pearson_residuals", check_values=True,
            layer="counts", subset=False, inplace=False, backend=GUIDE_BACKEND,
        )
    no_reads = np.asarray(adata.layers["counts"].sum(axis=0)).ravel() == 0
    for key in ("means", "residual_variances"):
        if key not in measured or not measured.index.equals(adata.var_names):
            raise GuideProblem("OmicVerse did not measure mean and residual variance for every gene.")
        values = measured[key].to_numpy().copy()
        values[no_reads] = 0
        if not np.isfinite(values).all():
            raise GuideProblem("OmicVerse returned invalid variable-gene measurements.")
        adata.var[key] = values
    return int(selected.sum())


def scaled_variable_copy(adata, ov, ad):
    selected = adata.var["highly_variable"].to_numpy()
    part = ad.AnnData(
        adata.X[:, selected].astype("float32", copy=True),
        obs=adata.obs[["sample"]].copy(), var=adata.var.iloc[selected].copy(),
    )
    ov.pp.scale(
        part, max_value=10, layers_add="scaled", to_sparse=False,
        use_implicit_centering=False, backend=GUIDE_BACKEND, zero_center=True,
    )
    if "scaled" not in part.layers:
        raise GuideProblem("OmicVerse did not return the scaled variable genes.")
    return part


def require_embedding(adata, key, dims, reason, np):
    coords = adata.obsm.get(key)
    if coords is None or coords.shape != (adata.n_obs, dims) or not np.isfinite(coords).all():
        raise GuideProblem(reason)
    return coords


def guide_pca(ov, adata, dims, ad, np):
    part = scaled_variable_copy(adata, ov, ad)
    ov.pp.pca(
        part, n_pcs=dims, layer="scaled", inplace=True, random_state=GUIDE_SEED,
        backend=GUIDE_BACKEND, zero_center=True, svd_solver="covariance_eigh", mask_var=None,
        dtype="float32", chunked=False, chunk_size=None, key_added=None, copy=False,
        return_info=False,
    )
    adata.obsm["X_pca"] = require_embedding(part, "X_pca", dims, "OmicVerse did not return the expected PCA coordinates.", np)
    pca = part.uns.get("pca", {})
    loadings = part.varm.get("PCs")
    ratios = np.asarray(pca.get("variance_ratio"))
    if (ratios.shape != (dims,) or not np.isfinite(ratios).all()
            or loadings is None or loadings.shape != (part.n_vars, dims) or not np.isfinite(loadings).all()):
        raise GuideProblem("OmicVerse did not return the expected PCA variance and gene loadings.")
    all_loadings = np.zeros((adata.n_vars, dims), dtype=loadings.dtype)
    all_loadings[adata.var["highly_variable"].to_numpy()] = loadings
    adata.varm["PCs"] = all_loadings
    adata.uns["pca"] = pca
    return ratios


@contextlib.contextmanager
def omicverse_harmony_cpu(ov):
    """Let the 2.4.3 dispatcher reach its NumPy backend without torch."""
    import builtins
    from types import ModuleType, SimpleNamespace

    if package_version("omicverse") != "2.4.3":
        raise missing_problem(["torch"])

    class CpuDevice:
        type = "cpu"

        def __init__(self, device):
            if device != "cpu":
                raise GuideProblem("Sandhill uses Harmony's CPU backend.")

    # Only the installed dispatcher sees these two attributes. No other
    # import sees a torch module. The numerical code is OmicVerse's own
    # _harmony_cpu.HarmonyCPU, which uses NumPy and scikit-learn.
    cpu = SimpleNamespace(device=CpuDevice, manual_seed=lambda _: None)

    def harmony_import(name, *args, **kwargs):
        if name == "torch":
            return cpu
        return builtins.__import__(name, *args, **kwargs)

    name = "omicverse.external.harmony"
    folder = Path(ov.__file__).parent / "external" / "harmony"
    spec = importlib.util.spec_from_file_location(f"{name}.harmony", folder / "harmony.py")
    if spec is None or spec.loader is None or not (folder / "_harmony_cpu.py").is_file():
        raise GuideProblem("OmicVerse did not include its NumPy Harmony backend.")
    package = ModuleType(name)
    package.__path__ = [str(folder)]
    dispatcher = importlib.util.module_from_spec(spec)
    dispatcher.__builtins__ = dict(vars(builtins), __import__=harmony_import)
    modules = (name, spec.name, f"{name}._harmony_cpu")
    previous = {key: sys.modules[key] for key in modules if key in sys.modules}
    try:
        sys.modules.update({name: package, spec.name: dispatcher})
        with patch.object(sys, "dont_write_bytecode", True):
            spec.loader.exec_module(dispatcher)
            dispatcher.normalize_torch_device = CpuDevice
            package.run_harmony = dispatcher.run_harmony
            yield
    finally:
        for key in modules:
            sys.modules.pop(key, None)
        sys.modules.update(previous)


def guide_harmony(ov, adata, dims, ad, np):
    # Harmony needs coordinates and sample names. It copies its input.
    part = ad.AnnData(obs=adata.obs[["sample"]].copy(), shape=(adata.n_obs, 0))
    part.obsm["X_pca"] = adata.obsm["X_pca"].copy()

    def correct():
        # The normal default rounds the number of cells / 30, which can
        # be zero for a small analysis. Harmony always needs a centroid.
        centroids = max(1, min(round(adata.n_obs / 30), 100))
        return ov.single.batch_correction(
            part, batch_key="sample", use_rep="X_pca", methods="harmony", n_pcs=dims,
            theta=None, lamb=None, sigma=0.1, nclust=centroids, tau=0, block_size=0.05,
            max_iter_harmony=10, max_iter_kmeans=20, epsilon_cluster=1e-5, epsilon_harmony=1e-4,
            alpha=0.2, verbose=False, random_state=GUIDE_SEED, device="cpu",
        )

    random_state = np.random.get_state()
    try:
        try:
            result = correct()
        except ModuleNotFoundError as error:
            if error.name != "torch":
                raise
            with omicverse_harmony_cpu(ov):
                result = correct()
    finally:
        np.random.set_state(random_state)
    if result is None:
        result = part  # OmicVerse 2.4.3 writes the Harmony result in place.
    if not result.obs_names.equals(adata.obs_names):
        raise GuideProblem("Harmony did not return the same cells in the same order.")
    keys = [key for key in ("X_pca_harmony", "X_harmony") if key in result.obsm]
    reason = "Harmony did not return valid corrected coordinates (X_pca_harmony or X_harmony)."
    if not keys:
        raise GuideProblem(reason)
    for key in keys:
        adata.obsm[key] = require_embedding(result, key, dims, reason, np)
    if len(keys) == 2 and not np.allclose(adata.obsm[keys[0]], adata.obsm[keys[1]]):
        raise GuideProblem("Harmony returned two different sets of corrected coordinates.")
    return keys[0]


def normalise_figures(ov, adata, ratios):
    genes = guide_figure(6.3, 4.4)
    axis = genes.subplots()
    ov.pl.highly_variable_genes_scatter(
        adata, hv_col="highly_variable", mean_col="means", disp_col="residual_variances",
        ax=axis, title="Variable genes", show=False,
    )
    axis.set(xlabel="Mean counts", ylabel="Pearson residual variance")
    if (adata.var["means"] == 0).any():
        axis.set_xscale("symlog", linthresh=1e-4)
    elbow = guide_figure(6.3, 4.0)
    axis = elbow.subplots()
    axis.plot(range(1, len(ratios) + 1), 100 * ratios, color=ov.pl.sc_color[0], marker=".")
    axis.set(xlabel="PCA dimension", ylabel="Variation explained (%)", title="PCA elbow plot")
    return [("variable-genes", "Variable genes", genes), ("pca-elbow", "PCA elbow plot", elbow)]


def sc_normalise_python(request, context, figures):
    facts = runtime(context, samples=False)
    need_packages(("anndata", "numpy", "pandas", "scipy", "scanpy", "scikit-learn", "h5py", "matplotlib"))
    settings = request["settings"]
    output = Path(request["output"])
    stdout = sys.stdout

    def progress(text):
        print(text, file=stdout, flush=True)

    progress("Normalising cells…")
    with warnings.catch_warnings(), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        import anndata as ad
        import numpy as np
        import omicverse as ov
        from scipy import sparse

        with guide_plot_style(ov):
            adata = read_guide_object(request["input"], ad, np, sparse)
            if min(adata.shape) < 2:
                raise GuideProblem("Normalise needs at least two filtered cells and two genes.")
            progress("Normalising cells… finding variable genes")
            features = min(settings["variable_genes"], adata.n_vars)
            work = preprocess_guide(ov, adata, features, ad, np)
            actual_features = record_variable_genes(ov, adata, work, features, np)
            del work
            dims = min(settings["dims"], adata.n_obs - 1, actual_features - 1)
            if dims < 1:
                raise GuideProblem("OmicVerse needs at least two variable genes for PCA.")
            if actual_features < settings["variable_genes"]:
                facts["checks"].append(check("warning", f"Used {actual_features:,} variable genes. Fewer were available than requested."))
            if dims < settings["dims"]:
                facts["checks"].append(check("warning", f"Used {dims} PCA dimensions. The number of cells and variable genes limits this run."))
            progress("Normalising cells… calculating PCA")
            ratios = guide_pca(ov, adata, dims, ad, np)
            harmony_key = None
            if settings["integrate"]:
                if adata.obs["sample"].nunique() > 1:
                    progress("Normalising cells… correcting for sample differences with Harmony")
                    harmony_key = guide_harmony(ov, adata, dims, ad, np)
                else:
                    facts["checks"].append(check("warning", "Correct for Sample Differences needs at least two samples. Used PCA."))
            adata.uns[NORMALISE_INFO] = {
                "dims": dims, "variable_genes": actual_features, "seed": GUIDE_SEED,
                "embedding": harmony_key or "X_pca", "integrated": harmony_key is not None,
            }
            progress("Normalising cells… saving results")
            saved = publish_guided_object(output, adata, figures, normalise_figures(ov, adata, ratios) if figures else [])
        display_guide_figures(output.parent.parent, saved)

    facts["checks"].append(check("pass", f"Raw counts kept for all {adata.n_vars:,} genes in layers['counts']. Compare conditions reads them."))
    sentence = (f"Normalised {adata.n_obs:,} cells with a target of {NORMALISE_TOTAL:,} counts, then log; "
                f"{actual_features:,} variable genes by Pearson residuals; {dims} PCA dimensions. "
                "Raw counts kept for every gene. ")
    if harmony_key:
        sentence += "Harmony corrected the PCA coordinates for sample differences. "
    facts.update(cells=adata.n_obs, genes=adata.n_vars, variable_genes=actual_features,
                 dims=dims, target_sum=NORMALISE_TOTAL, raw_counts_kept=True,
                 integrated=harmony_key is not None, harmony_key=harmony_key,
                 pca_variance_ratio=ratios.tolist(), outputs=[f"results/{output.name}"])
    facts["methods"] += (f" OmicVerse shift-log normalised with a target of {NORMALISE_TOTAL:,} counts. "
                         "Size factors used robust genes and excluded highly expressed genes. "
                         "The same factors were applied to all kept genes. "
                         f"Pearson residuals selected {actual_features:,} variable genes. Scaling (maximum 10) "
                         f"and PCA used just those genes ({dims} dimensions, seed {GUIDE_SEED}).")
    if harmony_key:
        facts["methods"] += f" Harmony corrected by sample and wrote {harmony_key}."
    return {"facts": facts, "sentence": sentence + f"Saved {output.name}.", "figures": saved}
