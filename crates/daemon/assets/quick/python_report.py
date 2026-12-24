"""Replay Guide requests for Quarto, with private outputs for each step."""
from base64 import b64encode
from html import escape


def report_path(project, name):
    relative = Path(name)
    if relative.is_absolute() or ".." in relative.parts:
        raise GuideProblem(f"The report needs a project-relative file: {name}.")
    return project / relative


def replay_report(request_json):
    project = Path.cwd().resolve()
    request = json.loads(request_json)
    runtime_context = json.loads(os.environ.get("SANDHILL_REPORT_PYTHON", "{}"))
    runtime_context.setdefault("tested", REPORT_TESTED_OMICVERSE)
    runtime_context.setdefault("pinned_prefix", None)
    runtime_context.setdefault("protection_confirmed", _sandhill_had_guard)
    # The report shows the saved composition table. Redrawing the shares
    # figure has no need to fit the model or load the optional add-on.
    runtime_context["sccoda"] = "not_installed"
    # A report can be rendered manually with Quarto too. The built-in
    # hook above is installed before any template can import OmicVerse.
    with tempfile.TemporaryDirectory(prefix="sandhill-report-") as folder:
        scratch = Path(folder).resolve()
        (scratch / ".sandhill").mkdir()
        results = scratch / "results"
        figures = results / "figures"
        figures.mkdir(parents=True)
        for sample in request.get("samples", []):
            sample["path"] = str(report_path(project, sample["path"]))
        if "input" in request:
            path = report_path(project, request["input"])
            if not guide_place(project, path) or not path.is_file():
                raise GuideProblem(f"The saved input for this step is missing: {request['input']}.")
            request["input"] = str(path)
        if "output" in request:
            request["output"] = str(results / Path(request["output"]).name)
        if "directory" in request:
            request["directory"] = str(results / Path(request["directory"]).name)
        # The Guide displays its plots in the live kernel. The report
        # displays the same bytes under its own comparison headings.
        with (contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()),
              patch.dict(globals(), {"display_guide_figures": lambda *args: None})):
            reply = run_guide(request, runtime_context, {"prefix": "report", "directory": str(figures)}, project)
        return [(item["label"], report_path(scratch, item["file"]).read_bytes())
                for item in reply.get("figures", [])]


def report_figures(pictures, labels=None):
    from IPython.display import HTML, display

    for title, data in pictures:
        if labels is None or title in labels:
            caption = escape(title)
            picture = b64encode(data).decode("ascii")
            display(HTML(f'<figure><img src="data:image/png;base64,{picture}" alt="{caption}">'
                         f"<figcaption>{caption}</figcaption></figure>"))


def report_table(file, rows=6):
    import pandas as pd
    from IPython.display import HTML, display

    project = Path.cwd().resolve()
    path = report_path(project, file)
    if not guide_place(project, path) or not path.is_file():
        raise GuideProblem(f"The saved report table is missing: {file}.")
    table = pd.read_csv(path, nrows=rows, keep_default_na=False)
    display(HTML(f"<p>From <code>{escape(file)}</code></p>"
                 + table.to_html(index=False, escape=True).replace('border="1"', '')))
