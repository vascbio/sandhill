"""Figures and saved objects shared by the Python Guide steps."""
import shutil
import tempfile
from unittest.mock import patch


@contextlib.contextmanager
def guide_plot_style(ov):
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
    with (mpl.rc_context(), patch.object(ov.settings, "verbosity", 3, create=True),
          patch.object(ov.settings, "backend", "cpp", create=True)):
        try:
            ov.settings.mode = "cpu"
            ov.plot_set(
                verbosity=3, dpi=80, facecolor="white", ipython_format="retina",
                dpi_save=300, scanpy=True, fontsize=14, show_monitor=False,
            )
            # OmicVerse adds a few fonts with Chinese letters by itself.
            for fonts in ("font.family", "font.sans-serif"):
                mpl.rcParams[fonts] = list(dict.fromkeys([*mpl.rcParams[fonts], *lettered_fonts()]))
            yield
        finally:
            ov.settings.mode = old_mode
            inline.figure_formats = formats
            _monitor.set_monitor_display(monitor)
            _plot_backend._has_printed_logo = printed_logo
            _plot_backend._vector_friendly = vector_friendly


def guide_figure(width, height):
    from matplotlib.backends.backend_agg import FigureCanvasAgg
    from matplotlib.figure import Figure

    figure = Figure(figsize=(width, height), layout="constrained")
    FigureCanvasAgg(figure)
    return figure


# No text in a figure is bold (Juanjose, 2026-12-07: "全部不要粗体，任何图都是，
# 粗体不好放文章里", bold is bad for putting figures in a paper). Every Guide
# figure is saved by publish_guided_object, which writes all its text in
# normal weight first, whatever OmicVerse, scanpy or matplotlib chose; their
# own code is left as it is.
PLAIN_WEIGHTS = ("font.weight", "axes.titleweight", "axes.labelweight",
                 "figure.titleweight", "figure.labelweight")


def plain_figure_text(figure):
    """Every text of `figure` in normal weight, bold mathtext upright."""
    for artist in figure.findobj(lambda a: hasattr(a, "set_fontweight") and hasattr(a, "get_text")):
        artist.set_fontweight("normal")
        text = artist.get_text()
        if isinstance(text, str) and "$" in text:
            plain = (text.replace("\\mathbf{", "\\mathrm{").replace("\\boldsymbol{", "\\mathrm{")
                     .replace("\\bf ", "\\rm "))
            if plain != text:
                artist.set_text(plain)
    return figure


@contextlib.contextmanager
def plain_weights():
    """Text made while a figure saves (its tick labels) in normal weight."""
    import matplotlib as mpl

    with mpl.rc_context({key: "normal" for key in PLAIN_WEIGHTS if key in mpl.rcParams}):
        yield


def figure_lacks(figure):
    """The letters of a drawn `figure` that its fonts lack."""
    from matplotlib.text import Text

    words = {}
    for text in figure.findobj(Text):
        if text.get_visible():
            words.setdefault(tuple(text.get_fontfamily()), []).append(text.get_text())
    return list(dict.fromkeys(letter for fonts, said in words.items() for letter in letters_lacking(said, fonts)))


@contextlib.contextmanager
def guide_write_lock(output):
    import fcntl
    import os

    path = output.parent.parent / ".sandhill" / "python-results.lock"
    fd = os.open(path, os.O_CREAT | os.O_WRONLY | os.O_NOFOLLOW | os.O_NONBLOCK, 0o600)
    with os.fdopen(fd, "wb") as file:
        try:
            fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise GuideProblem("Another Guide step is saving results for this analysis. Run again.") from error
        yield


def publish_guided_object(output, adata, figures, designs, tables=()):
    reported = []
    with tempfile.TemporaryDirectory(prefix=".guide-", dir=output.parent) as temporary:
        staging = Path(temporary)
        data = staging / output.name
        if adata is not None:
            adata.write_h5ad(data)
        pending = []
        for index, (target, rows) in enumerate(tables):
            temporary_csv = staging / f"table-{index}.csv"
            rows.to_csv(temporary_csv, index=False)
            pending.append((temporary_csv, target))
        for suffix, label, figure in designs:
            name = f"{figures['prefix']}-{suffix}.png"
            temporary_png = staging / name
            plain_figure_text(figure)
            with plain_weights():
                figure.savefig(temporary_png, dpi=300, facecolor="white", transparent=False)
            target = Path(figures["directory"]) / name
            pending.append((temporary_png, target))
            reported.append({"file": f"results/figures/{name}", "label": label, "lacks": figure_lacks(figure)})

        with guide_write_lock(output):
            # Roll back the CSV and PNGs if publishing the object fails.
            written = []
            try:
                for index, (temporary_file, target) in enumerate(pending):
                    if not target.parent.is_dir() or target.parent.resolve() != target.parent:
                        raise GuideProblem(f"{target.parent.name} is not a regular results folder.")
                    backup = None
                    if target.exists() or target.is_symlink():
                        if not target.is_file() or target.is_symlink():
                            raise GuideProblem(f"{target.name} is not a regular result file.")
                        backup = staging / f"previous-{index}"
                        shutil.copyfile(target, backup)
                    temporary_file.replace(target)
                    written.append((target, backup))
                if adata is not None:
                    data.replace(output)
            except (OSError, GuideProblem):
                for target, backup in reversed(written):
                    if backup is None:
                        target.unlink(missing_ok=True)
                    else:
                        backup.replace(target)
                raise
    return reported


def guide_place(project, path):
    """Whether nothing on the way to a project's file is a link, but the
    results folder itself, which may lead to a data disk."""
    results = project / "results"
    if results in path.parents:
        return path.resolve() == results.resolve() / path.relative_to(results)
    return path.resolve() == path


def display_guide_figures(project, figures):
    from IPython import get_ipython
    from IPython.display import Image, display

    shell = get_ipython()
    if shell is not None and getattr(shell, "kernel", None) is not None:
        for figure in figures:
            file = project / figure["file"]
            # Elsewhere when results/figures is a disk of its own.
            if file.is_file():
                display(Image(filename=str(file)))
