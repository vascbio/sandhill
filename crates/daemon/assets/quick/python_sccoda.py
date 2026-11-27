"""The optional scCODA part of Compare conditions."""

SCCODA_FILE = "shares.csv"
SCCODA_COLUMNS = ("cell_type", "higher", "lower", "reference", "outcome", "log2_fold_change")
SCCODA_NOTE = ("scCODA estimates which cell types’ shares changed between conditions, with the samples "
               "as replicates, against a reference cell type it chooses. It reports credible changes.")
SCCODA_WARMUP = 1000
SCCODA_DRAWS = 10000
SCCODA_SEED = 42


def sccoda_pair(ov, obs, counts, assigned, higher, lower, ad, np, pd):
    samples = [sample for sample in counts.index if assigned[sample] in (lower, higher)]
    expected = counts.loc[samples]
    expected = expected.loc[:, (expected > 0).any(axis=0)]
    if len(expected.columns) < 2:
        raise GuideProblem("scCODA needs at least two cell types in this comparison.")
    if not ((expected == 0).mean() < 0.05).any():
        raise GuideProblem("No cell type was present in enough samples for scCODA to choose a reference.")

    # OmicVerse's wrapper builds the model from the supplied object. Give
    # it only cells from this pair, with the control category first.
    pair = obs.loc[obs["sample"].isin(samples)].copy()
    pair["condition"] = pd.Categorical(pair["sample"].map(assigned), categories=[lower, higher])
    data = ad.AnnData(obs=pair, shape=(len(pair), 0))
    model = ov.single.DCT(
        adata=data, condition="condition", ctrl_group=lower, test_group=higher,
        cell_type_key="cell_type", method="sccoda", sample_key="sample", use_rep=None,
    )
    coda = model.sccoda_data["coda"]
    conditions = coda.obs["sample"].map(assigned)
    if (not coda.obs["sample"].is_unique or set(coda.obs["sample"]) != set(samples)
            or set(coda.var_names) != set(expected.columns)
            or not np.array_equal(coda.obsm["covariate_matrix"], (conditions == higher).to_numpy()[:, None])):
        raise GuideProblem("scCODA did not use one sample per replicate in the requested comparison.")
    # pertpy replaces zero counts with a pseudocount of 0.5.
    counts_for_model = expected.loc[coda.obs["sample"], coda.var_names].to_numpy()
    if not np.array_equal(np.asarray(coda.X), np.where(counts_for_model == 0, 0.5, counts_for_model)):
        raise GuideProblem("scCODA did not use the expected cell type counts.")

    model.run(num_samples=SCCODA_DRAWS, num_warmup=SCCODA_WARMUP, rng_key=SCCODA_SEED, copy=False)
    stats = model.get_results(mix_threshold=0.6)
    credible = model.model.credible_effects(model.sccoda_data, modality_key="coda", est_fdr=None)
    reference = coda.uns["scCODA_params"]["reference_cell_type"]
    effects = stats["log2-fold change"] if "log2-fold change" in stats else ()
    if (len(stats) != coda.n_vars or not credible.index.equals(stats.index)
            or not stats.index.is_unique or "Cell Type" not in stats.index.names
            or set(stats.index.get_level_values("Cell Type")) != set(coda.var_names)
            or reference not in coda.var_names or len(effects) != coda.n_vars
            or credible.isna().any() or credible.dtype != bool
            or not np.isfinite(effects).all()):
        raise GuideProblem("scCODA did not return a credible-change result for every cell type.")
    rows = []
    for (_, label), changed, effect in zip(stats.index, credible, effects):
        outcome = "reference" if label == reference else "credible_change" if changed else "no_credible_change"
        rows.append(dict(cell_type=label, higher=higher, lower=lower, reference=reference,
                         outcome=outcome, log2_fold_change=float(effect) if changed and label != reference else None))
    return rows


def compare_sccoda(ov, metadata, counts, conditions, assigned, ad, np, pd, progress):
    # This runs inside the Guide's Python kernel. Use JAX's CPU and restore
    # the precision setting that pertpy changes for its sampler.
    import importlib
    importlib.invalidate_caches()
    import jax

    rows, skipped = [], []
    previous_precision = jax.config.x64_enabled
    lower = conditions[0]
    try:
        with jax.default_device(jax.devices("cpu")[0]):
            for higher in conditions[1:]:
                progress(f"Testing cell type shares with scCODA… {higher} vs {lower}")
                try:
                    rows.extend(sccoda_pair(ov, metadata, counts, assigned, higher, lower, ad, np, pd))
                except (GuideProblem, ImportError, ValueError, RuntimeError, KeyError) as error:
                    reason = str(error).splitlines()[0] if str(error) else type(error).__name__
                    skipped.append(dict(higher=higher, lower=lower, reason=reason))
    finally:
        jax.config.update("jax_enable_x64", previous_precision)
    return rows, skipped
