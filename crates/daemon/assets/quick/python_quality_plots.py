"""The Guide's Quality check figures."""


def quality_violins(ov, obs, rows, mads, ad):
    metrics = [
        ("nUMIs", "Counts per cell", "min_counts", "max_counts"),
        ("detected_genes", "Genes per cell", "min_genes", "max_genes"),
        ("mito_perc", "% mitochondrial", "max_mito", None),
    ]
    order = [row["sample"] for row in rows]
    plot_obs = obs[["sample", *(metric[0] for metric in metrics)]].copy()
    plot_obs["mito_perc"] *= 100
    plot = ad.AnnData(obs=plot_obs, shape=(len(plot_obs), 0))
    figure = guide_figure(max(10, min(20, 2.7 + 0.75 * len(order))), 4.2)
    for axis, (metric, label, limit, upper) in zip(figure.subplots(1, 3), metrics):
        ov.pl.violin(
            plot, keys=metric, groupby="sample", order=order, ax=axis,
            use_raw=False, stripplot=False, show=False, rotation=45,
            grid_lines=False, ylabel=label, fontsize=14,
        )
        if mads and upper:
            for x, row in zip(axis.get_xticks(), rows):
                axis.hlines([row[limit], row[upper]], x - 0.4, x + 0.4,
                            colors="#CB3E35", linestyles="--", linewidth=1.1)
        else:
            axis.axhline(rows[0][limit], color="#CB3E35", linestyle="--", linewidth=1.1)
    return figure


def quality_outcomes(ov, obs, reasons, pd):
    import numpy as np

    labels = list(QC_REASONS.values())
    # A stacked bar counts each cell once. The table counts every reason.
    primary = np.select([reasons[key] for key in QC_REASONS], labels, default="Kept")
    order = ["Kept", *(label for label in labels if label in primary)]
    counts = pd.DataFrame({"sample": obs["sample"], "outcome": primary})
    counts = counts.groupby(["sample", "outcome"], observed=True, sort=False).size()
    figure = guide_figure(max(6, min(16, 4 + 0.48 * obs["sample"].nunique())), 4)
    axis = figure.subplots()
    ov.pl.stackplot(
        counts.rename("cells").reset_index(), x="sample", y="cells", hue="outcome",
        order=list(obs["sample"].cat.categories), hue_order=order, normalize=False,
        ax=axis, ylabel="Cells", xlabel="Sample", legend_title="Outcome",
    )
    axis.set_title("Kept or first reason for removal", fontsize=14)
    return figure
