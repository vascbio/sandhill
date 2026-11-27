"""The Guide's saved Quality check figures."""
import shutil


@contextlib.contextmanager
def quality_plot_style(ov):
    import matplotlib as mpl
    from matplotlib_inline.backend_inline import InlineBackend
    from omicverse import _monitor
    from omicverse.pl import _plot_backend

    old_mode = ov.settings.mode
    monitor = _monitor.get_monitor_display()
    inline = InlineBackend.instance()
    formats = set(inline.figure_formats)
    printed_logo = _plot_backend._has_printed_logo
    vector_friendly = _plot_backend._vector_friendly
    with mpl.rc_context(), patch.object(ov.settings, "verbosity", 3, create=True):
        try:
            ov.settings.mode = "cpu"
            ov.plot_set(
                verbosity=3, dpi=80, facecolor="white", ipython_format="retina",
                dpi_save=300, scanpy=True, fontsize=14, show_monitor=False,
            )
            yield
        finally:
            ov.settings.mode = old_mode
            inline.figure_formats = formats
            _monitor.set_monitor_display(monitor)
            _plot_backend._has_printed_logo = printed_logo
            _plot_backend._vector_friendly = vector_friendly


def quality_figure(width, height):
    from matplotlib.backends.backend_agg import FigureCanvasAgg
    from matplotlib.figure import Figure

    figure = Figure(figsize=(width, height), layout="constrained")
    FigureCanvasAgg(figure)
    return figure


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
    figure = quality_figure(max(10, min(20, 2.7 + 0.75 * len(order))), 4.2)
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
    figure = quality_figure(max(6, min(16, 4 + 0.48 * obs["sample"].nunique())), 4)
    axis = figure.subplots()
    ov.pl.stackplot(
        counts.rename("cells").reset_index(), x="sample", y="cells", hue="outcome",
        order=list(obs["sample"].cat.categories), hue_order=order, normalize=False,
        ax=axis, ylabel="Cells", xlabel="Sample", legend_title="Outcome",
    )
    axis.set_title("Kept or first reason for removal", fontsize=14)
    return figure


@contextlib.contextmanager
def quality_write_lock(output):
    import fcntl
    import os

    path = output.parent.parent / ".sandhill" / "python-quality.lock"
    fd = os.open(path, os.O_CREAT | os.O_WRONLY | os.O_NOFOLLOW | os.O_NONBLOCK, 0o600)
    with os.fdopen(fd, "wb") as file:
        try:
            fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise GuideProblem("Another Quality check is saving results for this analysis. Run again.") from error
        yield


def publish_quality(output, filtered, figures, ov, obs, reasons, rows, mads, ad, pd):
    reported = []
    with tempfile.TemporaryDirectory(prefix=".quality-", dir=output.parent) as temporary:
        staging = Path(temporary)
        data = staging / output.name
        if filtered is not None:
            filtered.write_h5ad(data)
        pending = []
        if figures:
            designs = [
                ("cell-quality-metrics", "Cell quality metrics", quality_violins(ov, obs, rows, mads, ad)),
                ("filter-outcomes", "Quality check outcomes", quality_outcomes(ov, obs, reasons, pd)),
            ]
            for suffix, label, figure in designs:
                name = f"{figures['prefix']}-{suffix}.png"
                temporary_png = staging / name
                figure.savefig(temporary_png, dpi=300, facecolor="white", transparent=False)
                target = Path(figures["directory"]) / name
                pending.append((temporary_png, target))
                reported.append({"file": f"results/figures/{name}", "label": label})

        with quality_write_lock(output):
            # Roll back the small PNGs if publishing the object fails.
            written = []
            try:
                for temporary_png, target in pending:
                    backup = None
                    if target.exists() or target.is_symlink():
                        if not target.is_file() or target.is_symlink():
                            raise GuideProblem(f"{target.name} is not a regular quality figure file.")
                        backup = staging / f"previous-{target.name}"
                        shutil.copyfile(target, backup)
                    temporary_png.replace(target)
                    written.append((target, backup))
                if filtered is not None:
                    data.replace(output)
            except (OSError, GuideProblem):
                for target, backup in reversed(written):
                    if backup is None:
                        target.unlink(missing_ok=True)
                    else:
                        backup.replace(target)
                raise
    return reported


def display_quality(project, figures):
    from IPython import get_ipython
    from IPython.display import Image, display

    shell = get_ipython()
    if shell is not None and getattr(shell, "kernel", None) is not None:
        for figure in figures:
            display(Image(filename=str(project / figure["file"])))
