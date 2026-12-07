"""Compare conditions on sample-level counts in the Python Guide."""
import re


COMPARE_COLUMNS = ("gene", "log2FoldChange", "pvalue", "padj", "baseMean", "pct_higher", "pct_lower")
SUMMARY_COLUMNS = ("cell_type", "comparison", "samples", "cells", "tested", "higher", "lower", "reason")
SHARES_LABEL = "Each sample’s share of each cell type"
SHARES_NOTE = "The figure shows each sample’s share of each cell type, without a test."
# OmicVerse 2.4.3's volcano colours, passed to it so each group's name
# above the plot matches its dots (Juanjose, 2026-12-07, Q910).
VOLCANO_UP = "#e25d5d"
VOLCANO_DOWN = "#7388c1"
ONE_CONDITION = ("Your samples are all in one condition, so there is nothing to compare. "
                 "Give each sample its condition in Your samples to compare them.")


def compare_sample_groups(adata, samples, conditions):
    names = [sample["name"] for sample in samples]
    assigned = {sample["name"]: sample.get("condition") for sample in samples}
    if len(names) != len(assigned) or set(names) != set(adata.obs["sample"]):
        raise GuideProblem("The samples in Your samples do not match the named cells. Run the single-cell steps again.")
    assigned = {name: value for name, value in assigned.items() if value and value.strip()}
    if (len(conditions) != len(set(conditions)) or any(not name.strip() for name in conditions)
            or not set(assigned.values()) <= set(conditions)):
        raise GuideProblem("The conditions in the comparison must match the assignments in Your samples.")
    ordered = [name for condition in conditions for name in names if assigned.get(name) == condition]
    return assigned, ordered


def compare_cell_types(adata, ids):
    names = adata.obs.get("cell_type")
    if names is None or names.isna().any() or not names.astype(str).str.strip().all():
        raise GuideProblem("Name the clusters before comparing conditions.")
    labels = {}
    for cluster in ids:
        matching = names.loc[adata.obs["cluster"] == cluster].unique()
        if len(matching) != 1:
            raise GuideProblem("The saved names do not agree within each cluster.")
        labels[cluster] = str(matching[0])
    # Keep Unknown clusters separate, including when a typed name matches
    # the generated display label.
    known = set(labels.values())
    types = []
    keys = {}
    captions = []
    for cluster, name in labels.items():
        key = ("unknown", cluster) if name == "Unknown" else ("named", name)
        if key not in keys:
            keys[key] = len(types)
            label = f"Unknown (cluster {cluster})" if name == "Unknown" else name
            if name == "Unknown":
                suffix = 1
                while label in known:
                    label = f"Unknown (cluster {cluster}) #{suffix}"
                    suffix += 1
                known.add(label)
            types.append(label)
        captions.append(keys[key])
    codes = adata.obs["cluster"].map(dict(zip(ids, captions))).astype(int).to_numpy()
    return types, codes


def compare_names(values, limit, *, table=False):
    used = set()
    names = []
    for value in values:
        if table:
            base = value.replace("-", ".")
        else:
            base = re.sub("[^A-Za-z0-9_-]", "_", value)
        name = base[:limit]
        number = 1
        while name.lower() in used:
            number += 1
            suffix = f"_{number}"
            name = base[:limit - len(suffix)] + suffix
        names.append(name)
        used.add(name.lower())
    return names


def compare_profiles(ov, adata, selected, metadata, profile_counts, min_cells, ad, np, pd):
    # Pass only assigned cells and the two grouping columns. Compare on raw
    # counts and use float64 in OmicVerse to retain integer sums.
    variables = adata.var.copy()
    raw = adata.layers["counts"][selected]
    work = ad.AnnData(obs=metadata, var=variables, layers={"counts": raw})
    bulk = ov.single.pseudobulk(
        adata=work, sample_col="sample", groups_col="cell_type", layer="counts",
        raw=False, mode="sum", min_cells=min_cells, min_counts=0, dtype=np.float64,
    )
    profiles = pd.MultiIndex.from_frame(bulk.obs[["sample", "cell_type"]])
    expected = profile_counts.stack()
    expected = expected[expected >= min_cells]
    counts = np.asarray(bulk.X)
    # Check the retained keys and cell counts against the named cells.
    if (not bulk.var_names.equals(adata.var_names) or not profiles.is_unique
            or set(profiles) != set(expected.index)
            or not whole_counts(counts, np) or (counts >= 2**53).any()
            or not np.array_equal(bulk.obs["psbulk_n_cells"].to_numpy(), expected.loc[profiles].to_numpy())):
        raise GuideProblem("OmicVerse did not return the expected raw pseudobulk profiles.")
    # The total in each row must also match the raw cells that belong to it.
    libraries = pd.Series(np.asarray(raw.sum(axis=1, dtype=np.float64)).ravel(), index=metadata.index)
    totals = libraries.groupby([metadata["sample"], metadata["cell_type"]], observed=True).sum()
    if not np.array_equal(counts.sum(axis=1), totals.loc[profiles].to_numpy()):
        raise GuideProblem("The pseudobulk counts did not match the raw counts of the named cells.")
    return pd.DataFrame(counts.astype(np.int64), index=profiles, columns=bulk.var_names)


def compare_table(ov, counts, higher, lower, cutoffs, np, pd):
    use = counts[higher + lower]
    use = use.loc[(use > 0).any(axis=1)]
    if use.empty:
        return pd.DataFrame({name: pd.Series(dtype="str" if name == "gene" else "float64")
                             for name in COMPARE_COLUMNS})
    model = ov.bulk.pyDEG(raw_data=use)
    result = model.deg_analysis(
        group1=higher, group2=lower, method="DEseq2", alpha=cutoffs["padj"],
        multipletests_method="fdr_bh", n_cpus=1, cooks_filter=True, independent_filter=True,
    )
    columns = {"log2FC": "log2FoldChange", "pvalue": "pvalue", "qvalue": "padj", "BaseMean": "baseMean"}
    if not set(columns) <= set(result.columns) or not result.index.is_unique or set(result.index) != set(use.index):
        raise GuideProblem("PyDESeq2 did not return the expected gene statistics.")
    table = result[list(columns)].rename(columns=columns)
    for key in ("pvalue", "padj"):
        values = table[key].dropna().to_numpy()
        if not ((0 <= values) & (values <= 1)).all():
            raise GuideProblem("PyDESeq2 returned a p-value outside zero to one.")
    table = table.loc[np.isfinite(table["pvalue"])].copy()
    table["pct_higher"] = (use.loc[table.index, higher] > 0).mean(axis=1).round(3)
    table["pct_lower"] = (use.loc[table.index, lower] > 0).mean(axis=1).round(3)
    return table.rename_axis("gene").reset_index().sort_values(["padj", "pvalue", "gene"])


def compare_volcano(ov, title, tested, cutoffs, np, higher=None, lower=None):
    figure = guide_figure(6.5, 4.6)
    ax = figure.subplots()
    if tested.empty:
        ax.text(0.5, 0.5, "No genes had a fold change and an adjusted p-value.", ha="center")
        ax.set(title=title, xticks=[], yticks=[])
        return figure
    # A machine zero is meaningful in the exported table. It needs a
    # positive floor for the plot's logarithm.
    tested = tested.set_index("gene").copy()
    tested["padj"] = tested["padj"].clip(lower=np.finfo(float).tiny)
    ov.pl.volcano(tested, pval_name="padj", fc_name="log2FoldChange", title=title,
                  pval_threshold=cutoffs["padj"], fc_max=cutoffs["lfc"], fc_min=-cutoffs["lfc"],
                  up_color=VOLCANO_UP, down_color=VOLCANO_DOWN, up_fontcolor=VOLCANO_UP,
                  down_fontcolor=VOLCANO_DOWN, ax=ax)
    ax.set(xlabel="Log2 fold change", ylabel="−log10 adjusted p-value")
    volcano_group_names(ax, title, lower, higher)
    return figure


def volcano_group_names(ax, title, lower, higher):
    """Each group's name over its half of the volcano, coloured as its dots,
    between the title and the plot, as the R Guides' volcanoes do
    (Juanjose, 2026-12-07, Q910). A half off the plot gets no name."""
    from matplotlib.transforms import blended_transform_factory

    left, right = ax.get_xlim()
    place = blended_transform_factory(ax.transData, ax.transAxes)
    drawn = False
    for name, start, end, colour in ((lower, left, min(0.0, right), VOLCANO_DOWN),
                                     (higher, max(0.0, left), right, VOLCANO_UP)):
        if name and start < end:
            ax.text((start + end) / 2, 1.02, name, transform=place, ha="center", va="bottom",
                    color=colour, fontsize=12, clip_on=False)
            drawn = True
    if drawn and title:
        # OmicVerse's own title font, raised above the names.
        ax.set_title(title, fontdict={"weight": "normal", "size": 14}, pad=24)


def compare_shares_figure(ov, metadata, sample_names, cell_types, ad, pd):
    from matplotlib import pyplot as plt
    from matplotlib.ticker import PercentFormatter

    # OmicVerse removes a legacy prefix from its sample tick text. Use
    # internal sample keys and put the real sample names on the axis.
    keys = [f"s{i}" for i in range(len(sample_names))]
    frame = metadata.copy()
    frame["sample"] = pd.Categorical(frame["sample"].map(dict(zip(sample_names, keys))), categories=keys)
    frame["cell_type"] = pd.Categorical(frame["cell_type"], categories=cell_types)
    view = ad.AnnData(obs=frame)
    for palette in (ov.pl.sc_color, ov.pl.palette_56, ov.pl.palette_112):
        if len(cell_types) <= len(palette):
            view.uns["cell_type_colors"] = list(palette[:len(cell_types)])
            break
    figure, ax = ov.pl.cellproportion(
        adata=view, celltype_clusters="cell_type", groupby="sample", groupby_li=keys,
        figsize=(min(22, max(7, len(keys) * 0.65)), 4.8), ticks_fontsize=10, labels_fontsize=12,
        ax=None, legend=True, legend_awargs={"loc": "upper left", "bbox_to_anchor": (1.02, 1)},
        transpose=False, trend=False, trend_kwargs=None, save=None,
    )
    ax.set_xticks(range(len(keys)), sample_names, rotation=35, ha="right")
    ax.yaxis.set_major_formatter(PercentFormatter(1.0))
    ax.set(title=SHARES_LABEL, xlabel="Sample", ylabel="Share of cells", ylim=(0, 1))
    figure.set_layout_engine("constrained")
    plt.close(figure)
    return figure


def compare_bars(records, conditions, np):
    title = "Genes higher and lower by cell type"
    records = [row for row in records if row["comparison"] is not None]
    types = list(dict.fromkeys(row["cell_type"] for row in records))
    figure = guide_figure(min(20, max(7, 0.75 * len(types))), 4 * (len(conditions) - 1))
    axes = figure.subplots(len(conditions) - 1, 1, squeeze=False)[:, 0]
    x = np.arange(len(types))
    for ax, higher in zip(axes, conditions[1:]):
        comparison = f"{higher} vs {conditions[0]}"
        rows = [row for row in records if row["comparison"] == comparison]
        ax.bar(x - 0.2, [row["higher"] for row in rows], width=0.4, color="#e25d5d", label="Higher")
        ax.bar(x + 0.2, [row["lower"] for row in rows], width=0.4, color="#7388c1", label="Lower")
        ax.set_xticks(x, types, rotation=35, ha="right")
        ax.set(title=comparison, ylabel="Genes")
        ax.legend()
    figure.suptitle(title)
    return ("changed-genes-by-cell-type", title, figure)


def compare_results(directory, bulk, rows, samples, assigned, conditions, cutoffs, ov, np, pd, progress, figures):
    paths = []
    tables = []
    designs = []
    stems = compare_names(conditions, 119)
    stems = [f"{name}_vs_{stems[0]}" for name in stems[1:]]
    pairs = [(row["folder"], stem) for row in rows if row["compared"] for stem in stems]
    table_names = iter(compare_names([f"pb_{folder}_{stem}" for folder, stem in pairs], 241, table=True))
    figure_names = iter(compare_names([f"volcano-{folder}-{stem}" for folder, stem in pairs],
                                     250 - len(figures["prefix"]))) if figures else None
    for row in rows:
        label = row["cell_type"]
        folder = directory / row["folder"]
        left_out = set(row["left_out"])
        keep = [name for name in samples if name not in left_out]
        profiles = pd.MultiIndex.from_product([keep, [label]])
        counts = bulk.loc[profiles].T
        counts.columns = keep
        paths.extend([
            (folder / "counts.csv", counts.rename_axis("gene").reset_index(allow_duplicates=True)),
            (folder / "samples.csv", pd.DataFrame({"sample": keep, "condition": [assigned[name] for name in keep]})),
        ])
        if not row["compared"]:
            continue
        reference = conditions[0]
        lower_group = [name for name in keep if assigned[name] == reference]
        for stem, higher in zip(stems, conditions[1:]):
            progress(f"Comparing {label}… {higher} vs {reference}")
            higher_group = [name for name in keep if assigned[name] == higher]
            table = compare_table(ov, counts, higher_group, lower_group, cutoffs, np, pd)
            tested = table.loc[np.isfinite(table["log2FoldChange"]) & np.isfinite(table["padj"])].copy()
            above = tested["padj"] < cutoffs["padj"]
            up = above & (tested["log2FoldChange"] > cutoffs["lfc"])
            down = above & (tested["log2FoldChange"] < -cutoffs["lfc"])
            tested["sig"] = np.select([up, down], ["up", "down"], default="normal")
            name = next(table_names)
            file = folder / f"changed_{stem}.csv"
            relative = file.relative_to(directory.parent.parent).as_posix()
            row["comparisons"].append(dict(higher=higher, lower=reference, table=name, file=relative,
                                           tested=len(tested), up=int(up.sum()), down=int(down.sum())))
            paths.append((file, table))
            tables.append(dict(describe_guide_csv(name, table, ("gene",)), file=relative))
            if figure_names is not None:
                title = f"{label}: {higher} vs {reference}"
                designs.append((next(figure_names), f"Volcano: {title}",
                                compare_volcano(ov, title, tested, cutoffs, np, higher, reference)))
    return paths, tables, designs


def compare_summary(rows, pd):
    records = []
    for row in rows:
        sample_text = "; ".join(f"{name}: {n}" for name, n in row["samples"].items())
        for comp in row["comparisons"] or [None]:
            records.append(dict(cell_type=row["cell_type"],
                                comparison=f"{comp['higher']} vs {comp['lower']}" if comp else None,
                                samples=sample_text, cells=row["cells"], tested=comp["tested"] if comp else None,
                                higher=comp["up"] if comp else None, lower=comp["down"] if comp else None,
                                reason=row["reason"]))
    summary = pd.DataFrame(records, columns=SUMMARY_COLUMNS)
    for field in ("tested", "higher", "lower"):
        summary[field] = summary[field].astype("Int64")
    return records, summary


def sc_compare_python(request, context, figures):
    facts = runtime(context, samples=False)
    need_packages(("anndata", "numpy", "pandas", "scipy", "h5py"))
    directory = Path(request["directory"])
    conditions = request["conditions"]
    samples = request["samples"]
    min_cells = request["settings"]["min_cells"]
    cutoffs = request["settings"]["cutoffs"]
    stdout = sys.stdout

    def progress(text):
        print(text, file=stdout, flush=True)

    progress("Checking which samples can be compared…")
    with warnings.catch_warnings(), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        import anndata as ad
        import numpy as np
        import pandas as pd
        from scipy import sparse

        adata, ids = read_clustered_object(request["input"], ad, np, sparse)
        assigned, ordered = compare_sample_groups(adata, samples, conditions)
        addon = context.get("sccoda", "unavailable")
        if not facts["python"]["pinned"]:
            addon = "unavailable"
        composition = {"status": addon, "rows": [], "skipped": [], "file": None, "seed": None}
        facts.update(status="skipped", reason=None, method="pydeseq2", design="~ condition",
                     min_cells=min_cells, min_samples=2, cutoffs=cutoffs,
                     cell_types=[], shares=[], shares_tested=False, shares_note=None,
                     sccoda=composition, outputs=[])
        if len(set(assigned.values())) < 2:
            composition["status"] = "one_condition"
            facts["reason"] = ONE_CONDITION
            facts["checks"].append(check("fail", ONE_CONDITION))
            facts["methods"] += " No differential expression test was run."
            return {"facts": facts, "sentence": ONE_CONDITION, "tables": []}

        need_packages(("matplotlib",))
        import omicverse as ov
        cell_types, codes = compare_cell_types(adata, ids)
        selected = adata.obs["sample"].isin(ordered).to_numpy()
        metadata = pd.DataFrame({
            "sample": adata.obs["sample"].loc[selected].astype(str),
            "cell_type": np.asarray(cell_types)[codes[selected]],
        })
        counts = pd.crosstab(metadata["sample"], metadata["cell_type"]).reindex(
            index=ordered, columns=cell_types, fill_value=0,
        )
        sizes = {condition: sum(assigned[name] == condition for name in ordered) for condition in conditions}
        short = [sample_shortfall(n, name) for name, n in sizes.items() if n < 2]
        global_reason = ("Comparing conditions needs at least 2 samples in each condition. "
                         + " ".join(short)) if short else None
        rows = []
        for label, folder in zip(cell_types, compare_names(cell_types, 255)):
            keep = set(counts.index[counts[label] >= min_cells])
            retained = {condition: sum(assigned[name] == condition for name in keep) for condition in conditions}
            reasons = [sample_shortfall(n, condition, min_cells)
                       for condition, n in retained.items() if n < 2]
            reason = global_reason or (" ".join(reasons) if reasons else None)
            rows.append(dict(cell_type=label, folder=folder, compared=reason is None, reason=reason,
                             cells=int(counts[label].sum()), samples=retained,
                             left_out=[s["name"] for s in samples if s["name"] not in keep], comparisons=[]))
            if reason and not global_reason:
                facts["checks"].append(check("warning", f"Could not compare {label}. {reason}"))

        compared = sum(row["compared"] for row in rows)
        paths, tables, volcanoes, designs = [], [], [], []
        with guide_plot_style(ov):
            if not global_reason:
                progress("Adding up raw counts by sample and cell type…")
                bulk = compare_profiles(ov, adata, selected, metadata, counts, min_cells, ad, np, pd)
                if compared:
                    need_packages(("pydeseq2", "statsmodels"))
                    facts["checks"].append(check("pass",
                        "Raw counts added up from layers['counts']. At least 2 samples in each condition for every compared cell type."))
                paths, tables, volcanoes = compare_results(
                    directory, bulk, rows, ordered, assigned, conditions, cutoffs, ov, np, pd, progress, figures,
                )
            records, summary = compare_summary(rows, pd)
            result_files = [(directory / "summary.csv", summary), *paths]
            if global_reason:
                composition["status"] = "too_few_samples"
            elif addon == "ready":
                try:
                    effects, skipped = compare_sccoda(ov, metadata, counts, conditions, assigned, ad, np, pd, progress)
                except (ImportError, RuntimeError) as error:
                    effects = []
                    skipped = [dict(higher=higher, lower=conditions[0], reason=str(error)) for higher in conditions[1:]]
                composition["skipped"] = skipped
                composition["status"] = "partial" if effects and skipped else "tested" if effects else "could_not_test"
                composition["seed"] = SCCODA_SEED
                for pair in skipped:
                    facts["checks"].append(check("warning", f"scCODA {pair['higher']} vs {pair['lower']}: {pair['reason']}"))
                if effects:
                    file = directory / SCCODA_FILE
                    composition.update(rows=effects, file=file.relative_to(directory.parent.parent).as_posix())
                    result_files.append((file, pd.DataFrame(effects, columns=SCCODA_COLUMNS)))
                    facts.update(shares_tested=True, shares_note=SCCODA_NOTE)
            elif addon == "needs_attention":
                facts["checks"].append(check("warning", "Use Check and Repair for the scCODA add-on."))
            if not facts["shares_tested"]:
                facts["shares_note"] = SHARES_NOTE
                facts["checks"].append(check("warning", SHARES_NOTE))

            if figures:
                if compared:
                    designs.append(compare_bars(records, conditions, np))
                designs.append(("cell-type-shares", SHARES_LABEL,
                                compare_shares_figure(ov, metadata, ordered, cell_types, ad, pd)))
                designs.extend(volcanoes)

            if directory.is_symlink() or directory.parent.resolve() != directory.parent:
                raise GuideProblem("The pseudobulk results must be saved inside the analysis.")
            directory.mkdir(exist_ok=True)
            for folder in {target.parent for target, _ in paths}:
                if folder.is_symlink() or (folder.exists() and not folder.is_dir()):
                    raise GuideProblem(f"{folder.name} must be a real folder inside the pseudobulk results.")
                folder.mkdir(exist_ok=True)
            saved = publish_guided_object(directory, None, figures, designs, tables=result_files)
        display_guide_figures(directory.parent.parent, saved)

    if global_reason:
        status = "shares_only"
        sentence = global_reason
        if 1 in sizes.values():
            sentence += (" With one sample, a difference between conditions can't be told apart "
                         "from a difference between samples.")
        sentence += " The figure shows each sample's share of each cell type."
        facts["checks"].insert(0, check("fail", sentence))
    elif not compared:
        status = "no_eligible_cell_types"
        sentence = "No cell type kept at least 2 samples in every condition."
    else:
        status = "compared"
        best = max([row for row in records if row["comparison"] is not None], key=lambda row: row["higher"] + row["lower"])
        if best["higher"] + best["lower"]:
            sentence = (f"In {compared:,} of {len(rows):,} cell types: most changed in {best['cell_type']} "
                        f"for {best['comparison']} ({counted(best['higher'], 'gene', 'genes')} higher, "
                        f"{counted(best['lower'], 'gene', 'genes')} lower).")
        else:
            sentence = f"Compared {compared:,} of {len(rows):,} cell types. No genes passed the cutoffs."
    facts.update(status=status, reason=sentence if status != "compared" else None,
                 cell_types=rows,
                 outputs=[p.relative_to(directory.parent.parent).as_posix() for p, _ in result_files])
    facts["methods"] += (
        " Each sample contributed one column of raw counts per named cell type. Clusters with the same name were "
        f"combined and Unknown clusters stayed separate. Each sample needed at least {min_cells} cells of that "
        "type and every condition needed at least 2 retained samples."
    )
    if compared:
        facts["methods"] += (f" OmicVerse pyDEG used PyDESeq2 {package_version('pydeseq2')} for an unpaired "
                             "Wald test with ~ condition, Cook’s filtering, independent filtering and "
                             "Benjamini–Hochberg adjustment in each comparison. Fold changes were unshrunk. "
                             f"Changed genes had adjusted p below {cutoffs['padj']:g} and absolute log2 fold "
                             f"change above {cutoffs['lfc']:g}.")
    else:
        facts["methods"] += " No differential expression test was run."
    if facts["shares_tested"]:
        facts["methods"] += (
            f" OmicVerse DCT used a scCODA model in pertpy {package_version('pertpy')} with CPU JAX "
            f"{package_version('jax')}, the automatic reference cell type, 1,000 warmup draws, "
            f"10,000 posterior draws and seed {SCCODA_SEED}. Each model used only the two conditions compared."
        )
    else:
        facts["methods"] += " The shares figure is descriptive."
    return {"facts": facts, "sentence": sentence, "table": describe_guide_csv("pb_summary", summary, SUMMARY_COLUMNS[:3] + ("reason",)),
            "tables": tables, "figures": saved}
