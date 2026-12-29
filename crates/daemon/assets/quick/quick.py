"""The Python Guide runner. Its bootstrap loads Sandhill's privacy hook first."""
import contextlib
import gzip
import importlib.util
import io
import json
from importlib import metadata
from pathlib import Path


RAW_MATRIX = "This is the raw matrix, with empty droplets. Choose filtered_feature_bc_matrix."


class GuideProblem(Exception):
    def __init__(self, message, missing_packages=(), python_compatibility=None, doublet_fallback=None):
        super().__init__(message)
        self.missing_packages = list(missing_packages)
        self.python_compatibility = python_compatibility
        self.doublet_fallback = doublet_fallback

    def reply(self):
        return {
            "problem": {
                "message": str(self),
                "missing_packages": self.missing_packages,
                "python_compatibility": self.python_compatibility,
                "doublet_fallback": self.doublet_fallback,
            },
        }


def package_version(name):
    try:
        return metadata.version(name)
    except metadata.PackageNotFoundError:
        return None


def missing_problem(names, python_compatibility=None):
    return GuideProblem(f"Missing Python packages: {', '.join(names)}.", names, python_compatibility)


def need_packages(names):
    missing = [name for name in names if package_version(name) is None]
    if missing:
        raise missing_problem(missing)


def check(outcome, text):
    return {"outcome": outcome, "text": text}


def runtime(context, *, samples=True):
    if context.get("needs_openmp_repair"):
        raise GuideProblem("Use Check and Repair on R and Python for sandhill-omicverse. Repair makes its packages share one OpenMP library.")
    version = package_version("omicverse")
    tested = context["tested"]
    compatibility = version_compatibility(version, tested)
    if compatibility == "missing":
        raise missing_problem(["omicverse"], compatibility)
    if compatibility == "too_old":
        raise GuideProblem(
            f"OmicVerse {version} is older than the guided analysis needs (2.4 or newer).",
            python_compatibility=compatibility,
        )
    if compatibility == "unchecked":
        raise GuideProblem(
            f"Couldn't read the OmicVerse version ({version}). Use sandhill-omicverse.",
            python_compatibility=compatibility,
        )

    prefix = Path(sys.prefix)
    environment = None
    if (prefix / "conda-meta").is_dir() or sys.prefix != sys.base_prefix:
        environment = prefix.name
    pinned_prefix = context["pinned_prefix"]
    pinned = bool(
        pinned_prefix and prefix.resolve() == Path(pinned_prefix).resolve() and version == tested
    )
    if context["protection_confirmed"] and _sandhill_had_guard:
        privacy = guard.review(importlib.util.find_spec("omicverse"))
    else:
        privacy = "protection_not_confirmed"
    pinned = pinned and privacy == "reviewed"

    python_version = ".".join(map(str, sys.version_info[:3]))
    kernel_name = "Python " + ".".join(map(str, sys.version_info[:2]))
    if environment:
        kernel_name += f" ({environment})"
    checks = []
    if pinned and samples:
        checks.append(check("pass", f"OmicVerse {version} in sandhill-omicverse, the version Sandhill tested."))
    elif compatibility == "untested":
        note = f"Tested with OmicVerse {tested}; this Python has {version}."
        if not samples:
            note += " The methods say which version ran."
        checks.append(check("warning", note))
    elif samples:
        where = f" in {environment}" if environment else ""
        checks.append(check("pass", f"OmicVerse {version}{where}, the version Sandhill tested."))
    if privacy == "protection_not_confirmed":
        checks.append(check(
            "warning",
            f"Protection not confirmed for this kernel ({kernel_name}): its launcher may drop "
            "Sandhill's OmicVerse block. The methods will say so.",
        ))
    methods = f"Python {python_version}, CPU mode, with OmicVerse {version}."
    if pinned:
        methods += " Environment: Sandhill's pinned sandhill-omicverse."
    elif environment:
        methods += f" Environment: {environment}."
    if context.get("shared_pin_name") and environment == "sandhill-omicverse":
        home = Path.home()
        folder = f"~/{prefix.relative_to(home)}" if prefix.is_relative_to(home) else str(prefix)
        owner = "the one Sandhill made at " if pinned and context.get("made_by_sandhill") else ""
        choice = f"More than one environment is named sandhill-omicverse. This run used {owner}{folder}."
        checks.append(check("pass", choice))
        methods += " " + choice
    privacy_methods = {
        "reviewed": "Sandhill blocked OmicVerse’s location lookup and usage report during this analysis.",
        "not_reviewed": "Sandhill blocked the known OmicVerse usage report, but this version has not been reviewed for other reporting.",
        "protection_not_confirmed": "Sandhill could not confirm OmicVerse usage reporting was blocked during this analysis.",
    }
    if privacy in privacy_methods:
        methods += " " + privacy_methods[privacy]
    return {
        "checks": checks,
        "methods": "",
        "python": {
            "environment": environment,
            "pinned": pinned,
            "python_version": python_version,
            "omicverse_version": version,
            "compatibility": compatibility,
            "omicverse_privacy": privacy,
            "mode": "cpu",
            "methods": methods,
        },
    }


def matrix_file(folder, names):
    for name in names:
        candidate = folder / name
        if candidate.is_file():
            return candidate
    raise GuideProblem(f"Missing {names[0]} in the Cell Ranger matrix folder.")


def read_mex(folder, sc, pd):
    features = matrix_file(folder, ("features.tsv", "features.tsv.gz", "genes.tsv"))
    barcodes = matrix_file(folder, ("barcodes.tsv", "barcodes.tsv.gz"))
    matrix = matrix_file(folder, ("matrix.mtx", "matrix.mtx.gz"))
    kwargs = dict(sep="\t", header=None, dtype=str, keep_default_na=False)
    genes = pd.read_csv(features, **kwargs)
    cells = pd.read_csv(barcodes, **kwargs).iloc[:, 0]
    if genes.shape[1] < 2:
        raise GuideProblem("The feature file needs a gene ID and name for each row.")
    open_header = gzip.open if matrix.suffix == ".gz" else open
    with open_header(matrix, "rb") as handle:
        if not handle.readline(4096).lower().startswith(b"%%matrixmarket matrix coordinate "):
            raise GuideProblem("The matrix must contain sparse Matrix Market counts.")
    adata = sc.read_mtx(matrix, dtype="float64").T
    if adata.shape != (len(cells), len(genes)):
        raise GuideProblem("Matrix dimensions do not match the features and barcodes.")
    adata.obs_names = cells.to_numpy()
    adata.var_names = genes.iloc[:, 1].to_numpy()
    adata.var["gene_ids"] = genes.iloc[:, 0].to_numpy()
    if genes.shape[1] >= 3:
        adata.var["feature_types"] = genes.iloc[:, 2].to_numpy()
    return adata


def sample_matrix(sample, sc, pd):
    path = Path(sample["path"])
    if path.suffix.lower() == ".h5":
        import h5py

        # Check the mask even with Scanpy releases that do not expose it.
        with h5py.File(path, "r") as handle:
            filtered = handle.get("matrix/filtered_barcodes")
            if filtered is not None and not filtered[()].all():
                raise GuideProblem(RAW_MATRIX)
        adata = sc.read_10x_h5(path, gex_only=False, backup_url=None)
    else:
        adata = read_mex(path, sc, pd)

    antibodies = other = 0
    if "feature_types" in adata.var:
        types = adata.var["feature_types"]
        keep = types == "Gene Expression"
        antibodies = int((types == "Antibody Capture").sum())
        other = int((~keep).sum()) - antibodies
        adata = adata[:, keep]
    if not adata.n_vars:
        raise GuideProblem("The matrix has no Gene Expression features.")
    ids = adata.var["gene_ids"]
    if not ids.is_unique or not ids.str.len().gt(0).all():
        raise GuideProblem("Gene Expression feature IDs must be present and unique.")
    cells = adata.obs_names
    if not len(cells) or not cells.is_unique or any(not name for name in cells):
        raise GuideProblem("The Gene Expression matrix needs nonempty, unique barcodes.")
    return adata, antibodies, other


def whole_counts(values, np):
    return bool(np.all(np.isfinite(values) & (values >= 0) & (np.trunc(values) == values)))


def sample_facts(sample, sc, pd, np):
    adata, antibodies, other = sample_matrix(sample, sc, pd)
    ids = adata.var["gene_ids"]
    symbols = [label or gene for label, gene in zip(adata.var_names, ids)]
    stats = {
        "sample": sample["name"],
        "cells": adata.n_obs,
        "genes": adata.n_vars,
        "raw": whole_counts(adata.X.data, np),
        "mito_genes": sum(symbol.startswith(("MT-", "mt-")) for symbol in symbols),
        "antibody_rows_set_aside": antibodies,
        "other_feature_rows_set_aside": other,
    }
    return stats, any(s.startswith("MT-") for s in symbols), any(s.startswith("mt-") for s in symbols)


def sc_read(samples, context):
    facts = runtime(context)
    facts["methods"] = "Scanpy read the filtered 10x matrices and counted cells and genes in each sample."
    need_packages(("scanpy", "anndata", "numpy", "pandas", "scipy", "h5py"))
    with contextlib.redirect_stdout(io.StringIO()):
        import numpy as np
        import omicverse as ov
        import pandas as pd
        import scanpy as sc

        # Load the settings through OmicVerse's real preprocessing entry point.
        # The reader is CPU-only and doesn't need to set up a figure or a font.
        _ = ov.pp

    human = mouse = False
    rows = []
    sentences = []
    for sample in samples:
        print(f"Reading {sample['name']}…", flush=True)
        try:
            row, human_names, mouse_names = sample_facts(sample, sc, pd, np)
        except ModuleNotFoundError:
            raise
        except Exception as error:
            raise GuideProblem(f"Sample '{sample['name']}': {error}") from error
        rows.append(row)
        human |= human_names
        mouse |= mouse_names
        sentence = f"{row['sample']}: {row['cells']:,} cells, {row['genes']:,} genes"
        if not row["raw"]:
            sentence += " (not whole, nonnegative counts)"
        if row["antibody_rows_set_aside"]:
            sentence += f" (Antibody rows set aside: {row['antibody_rows_set_aside']:,})"
        if row["other_feature_rows_set_aside"]:
            sentence += f" (Other non-gene expression rows set aside: {row['other_feature_rows_set_aside']:,})"
        sentences.append(sentence)
    facts["samples"] = rows
    text = "; ".join(sentences) + "."
    if human != mouse:
        organism = "human" if human else "mouse"
        facts["organism"] = organism
        text += f" Gene names suggest {organism}."
    else:
        text += " Organism could not be determined from the gene names."
    return {"facts": facts, "sentence": text}


def run_guide(request, context, figures, source=None):
    action = request["action"]
    if action == "load":
        return load_guide_sheet(request)
    if action in ("pairs", "factors"):
        return guide_sheet_factors(request)
    if action == "sc_read":
        return sc_read(request["samples"], context)
    if action == "sc_quality_python":
        return sc_quality_python(request, context, figures)
    if action == "sc_normalise_python":
        return sc_normalise_python(request, context, figures)
    if action == "sc_cluster_python":
        return sc_cluster_python(request, context, figures)
    if action == "sc_markers_python":
        return sc_markers_python(request, context, figures, Path(figures["directory"]).parent if source else None)
    if action == "sc_suggest_scsa":
        return sc_suggest_scsa(request, context)
    if action == "sc_names_python":
        return sc_names_python(request, context, figures)
    if action == "sc_compare_python":
        return sc_compare_python(request, context, figures)
    if action == "sc_pathways_python":
        return sc_pathways_python(request, context, figures, source)
    raise GuideProblem("This step is not available in Python yet.")


def keep_answer(answer, text):
    """Leaves the answer in a file too, for a daemon that wasn't there to hear it."""
    try:
        new = Path(answer + ".new")
        new.write_text(text, encoding="utf-8")
        new.replace(answer)
    except OSError:
        pass


def sandhill_quick(request_json, token, context_json, figures_json="null", answer=None, source=None):
    if answer:
        # The request got here, whatever becomes of it.
        try:
            Path(answer + ".begun").touch()
        except OSError:
            pass
    try:
        result = run_guide(json.loads(request_json), json.loads(context_json), json.loads(figures_json),
                           Path(source) if source else None)
        # What the figures' fonts lack is said once, after the step's sentence.
        lacks = dict.fromkeys(letter for figure in result.get("figures") or [] for letter in figure.pop("lacks", []))
        if lacks:
            result["sentence"] = f"{result['sentence']} {no_font_for(list(lacks))}"
        if "methods" in result.get("facts", {}):
            result["facts"]["methods"] = result["facts"]["methods"].strip()
    except GuideProblem as error:
        result = error.reply()
    except ModuleNotFoundError as error:
        if error.name:
            module = error.name.split(".")[0]
            names = {"sklearn": "scikit-learn", "skmisc": "scikit-misc", "PIL": "Pillow"}
            result = missing_problem([names.get(module, module)]).reply()
        else:
            result = {"problem": {"message": str(error)}}
    except Exception as error:
        result = {"problem": {"message": str(error) or type(error).__name__}}
    text = json.dumps(result, allow_nan=False)
    if answer:
        keep_answer(answer, json.dumps({"reply": result}))
    print(f"\nSANDHILL_QUICK_{token}:" + text, flush=True)
