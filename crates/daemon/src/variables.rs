//! A session's variables, listed by running a short piece of code in it,
//! quietly (no history, no execution count), that prints one line per
//! variable. Summaries know the usual bioinformatics objects: Seurat,
//! SingleCellExperiment and other SummarizedExperiments, AnnData, data
//! frames and arrays. A variable's parts are listed the same way, by
//! walking a path of names from the variable: a data frame's columns, a
//! list's items, a Seurat object's `meta.data`, an AnnData's `obs` and
//! `var`. The Variables pane and the agents' `list_variables` both use it.

use std::time::Duration;

use anyhow::{Result, bail};
use sandhill_proto::{CellMapTarget, EVENT_RUN_FINISHED, Variable};
use tokio::sync::broadcast::error::RecvError;

use crate::cellmap;
use crate::journal::Journal;
use crate::session::SessionHandle;

/// Each variable's line starts with this, then name, kind, class, size in
/// bytes (-1 if unknown), 1 if it has parts, 1 if it is a table, and a
/// summary, separated by tabs.
pub const MARK: &str = "SANDHILL_VAR";
/// Then how many parts were left out.
pub const MORE: &str = "SANDHILL_MORE";

/// How long listing may take before the session is taken to be busy.
pub const TIMEOUT: Duration = Duration::from_secs(30);

/// How long a read for the cell map may take: one gene of millions of cells
/// means going through a whole sparse matrix.
const MAP_TIMEOUT: Duration = Duration::from_secs(300);

/// A quiet read that didn't end in time.
#[derive(Debug, thiserror::Error)]
#[error("it took too long; the session may be busy")]
struct TookTooLong;

/// Finds an object by its path in R: `.find(path)` returns the object and
/// R code for it. `.kids(x)` gives an object's parts by name, `.is_table(x)`
/// says whether the Data Explorer shows it.
pub const R_WALK: &str = r#"  .kids <- function(x) {
    .try <- function(e) tryCatch(e, error = function(err) NULL)
    .some <- function(l) Filter(function(v) length(v) > 0, l)
    if (inherits(x, "Seurat")) return(.some(list(meta.data = .try(x@meta.data),
      assays = .try(x@assays), reductions = .try(x@reductions), active.ident = .try(x@active.ident))))
    if (inherits(x, "Assay5")) return(setNames(lapply(SeuratObject::Layers(x),
      function(k) SeuratObject::LayerData(x, layer = k)), SeuratObject::Layers(x)))
    if (inherits(x, "Assay")) return(setNames(lapply(c("counts", "data", "scale.data"),
      function(k) methods::slot(x, k)), c("counts", "data", "scale.data")))
    if (inherits(x, "SummarizedExperiment")) return(.some(list(
      colData = .try(as.data.frame(SummarizedExperiment::colData(x))),
      rowData = .try(as.data.frame(SummarizedExperiment::rowData(x))),
      assays = .try(as.list(SummarizedExperiment::assays(x))),
      reducedDims = .try(as.list(SingleCellExperiment::reducedDims(x))))))
    if (is.data.frame(x) || inherits(x, "DataFrame")) return(.try(as.list(x)))
    if (is.list(x)) {
      y <- unclass(x)
      n <- names(y)
      if (is.null(n)) n <- rep("", length(y))
      blank <- is.na(n) | n == ""
      n[blank] <- paste0("[[", which(blank), "]]")
      names(y) <- n
      return(y)
    }
    NULL
  }
  .is_table <- function(x) {
    is.data.frame(x) || inherits(x, "DataFrame") ||
      (is.matrix(x) && (is.numeric(x) || is.character(x) || is.logical(x)))
  }
  .code_name <- function(k) if (identical(make.names(k), k)) k else paste0("`", gsub("`", "\\`", k), "`")
  .code_part <- function(x, code, k) {
    q <- encodeString(k, quote = '"')
    if (inherits(x, "Seurat")) return(paste0(code, "@", k))
    if (inherits(x, "Assay5")) return(paste0("SeuratObject::LayerData(", code, ", layer = ", q, ")"))
    if (inherits(x, "Assay")) return(paste0(code, "@", k))
    if (inherits(x, "SummarizedExperiment")) return(switch(k,
      colData = paste0("as.data.frame(SummarizedExperiment::colData(", code, "))"),
      rowData = paste0("as.data.frame(SummarizedExperiment::rowData(", code, "))"),
      assays = paste0("SummarizedExperiment::assays(", code, ")"),
      reducedDims = paste0("SingleCellExperiment::reducedDims(", code, ")")))
    if (grepl("^\\[\\[[0-9]+\\]\\]$", k)) return(paste0(code, k))
    if (identical(make.names(k), k)) paste0(code, "$", k) else paste0(code, "[[", q, "]]")
  }
  .find <- function(path) {
    if (!exists(path[[1]], envir = globalenv(), inherits = FALSE)) stop("no variable named ", path[[1]])
    x <- get(path[[1]], envir = globalenv())
    code <- .code_name(path[[1]])
    for (k in path[-1]) {
      kk <- .kids(x)
      if (!(k %in% names(kk))) stop("no part named ", k)
      code <- .code_part(x, code, k)
      x <- kk[[k]]
    }
    list(x = x, code = code)
  }
"#;

const R: &str = r#"local({
  .path <- __PATH__
  .clean <- function(s) gsub("[\t\r\n]+", " ", paste(s, collapse = " "))
  .n <- function(n) format(n, big.mark = ",", scientific = FALSE, trim = TRUE)
  .by <- if (isTRUE(l10n_info()[["UTF-8"]])) "×" else "x"
  .more <- if (isTRUE(l10n_info()[["UTF-8"]])) "…" else "..."
  .names <- function(label, v) if (length(v)) paste0("; ", label, ": ", paste(utils::head(v, 8), collapse = ", "), if (length(v) > 8) paste0(", ", .more) else "") else ""
  .values <- function(x) {
    v <- utils::head(x, 5)
    v <- if (is.character(v)) encodeString(v, quote = '"') else format(v, trim = TRUE, digits = 4)
    paste0(paste(v, collapse = ", "), if (length(x) > 5) paste0(", ", .more) else "")
  }
  .describe <- function(x) {
    if (inherits(x, "Seurat")) {
      id <- tryCatch(x@active.ident, error = function(e) NULL)
      return(paste0(.n(ncol(x)), " cells ", .by, " ", .n(nrow(x)), " features",
        if (length(id)) paste0(", ", nlevels(id), " identities") else "",
        .names("assays", tryCatch(names(x@assays), error = function(e) NULL)),
        .names("reductions", tryCatch(names(x@reductions), error = function(e) NULL)),
        .names("meta.data", tryCatch(colnames(x@meta.data), error = function(e) NULL))))
    }
    if (inherits(x, "SummarizedExperiment")) {
      return(paste0(.n(ncol(x)), " columns ", .by, " ", .n(nrow(x)), " rows",
        .names("assays", tryCatch(SummarizedExperiment::assayNames(x), error = function(e) NULL)),
        .names("reducedDims", tryCatch(SingleCellExperiment::reducedDimNames(x), error = function(e) NULL)),
        .names("colData", tryCatch(colnames(SummarizedExperiment::colData(x)), error = function(e) NULL))))
    }
    if (is.data.frame(x) || inherits(x, "DataFrame")) {
      return(paste0(.n(nrow(x)), " ", .by, " ", .n(ncol(x)), .names("columns", names(x))))
    }
    if (is.function(x)) return(paste0("function(", paste(names(formals(x)), collapse = ", "), ")"))
    d <- dim(x)
    if (!is.null(d)) return(paste0(paste(.n(d), collapse = paste0(" ", .by, " ")), " ", typeof(x)))
    if (is.factor(x)) return(paste0(.n(length(x)), " values, ", nlevels(x), " levels: ", .values(levels(x))))
    if (is.list(x)) return(paste0(.n(length(x)), if (length(x) == 1) " item" else " items", .names("names", names(x))))
    if (is.atomic(x)) {
      if (length(x) == 0) return(paste0("empty ", typeof(x)))
      if (length(x) == 1) return(substr(.values(x), 1, 100))
      return(substr(paste0(.n(length(x)), " values: ", .values(x)), 1, 100))
    }
    ""
  }
  .kind <- function(x) {
    if (is.function(x)) return("function")
    if (is.atomic(x) && length(x) <= 1 && is.null(dim(x)) && !is.factor(x)) return("value")
    "data"
  }
  .has <- function(x) {
    if (inherits(x, c("Seurat", "Assay5", "Assay", "SummarizedExperiment"))) return(TRUE)
    if (is.data.frame(x) || inherits(x, "DataFrame")) return(ncol(x) > 0)
    is.list(x) && length(x) > 0
  }
__WALK__
__MAP_OBJECT__
  .hex <- function(s) paste(sprintf("%02x", as.integer(charToRaw(enc2utf8(s)))), collapse = "")
  .emit <- function(name, x, code, path = character(0), target = NULL, embedding = NULL) {
    .size <- tryCatch(as.numeric(utils::object.size(x)), error = function(e) -1)
    .d <- tryCatch(.describe(x), error = function(e) "")
    .h <- isTRUE(tryCatch(.has(x), error = function(e) FALSE))
    .tb <- isTRUE(tryCatch(.is_table(x), error = function(e) FALSE))
    cat("SANDHILL_VAR", .clean(name), .kind(x), .clean(class(x)[1]), format(.size, scientific = FALSE),
      if (.h) 1 else 0, if (.tb) 1 else 0, .clean(.d), .clean(code), sep = "\t")
    if (length(path)) cat("", vapply(path, .hex, ""), sep = "\t")
    if (length(target)) cat("", "@cellmap", if (is.null(embedding)) "-" else .hex(embedding),
      vapply(target, .hex, ""), sep = "\t")
    cat("\n")
  }
  .map_target <- function(x, path) tryCatch({
    kind <- .map_kind(x)
    if (is.null(kind)) return(NULL)
    for (name in .map_embeddings(x, kind)) {
      if (.map_matrix(.map_embedding(x, kind, name))) return(path)
    }
    NULL
  }, error = function(e) NULL)
  if (!length(.path)) {
    for (.v in ls(envir = globalenv())) {
      .x <- get(.v, envir = globalenv())
      .emit(.v, .x, .code_name(.v), target = .map_target(.x, .v))
    }
  } else {
    .found <- .find(.path)
    .x <- .found$x
    .kk <- .kids(.x)
    .owner <- NULL
    .part <- tail(.path, 1L)
    if (length(.path) > 1L && .part %in% c("reductions", "reducedDims")) {
      .parent <- .path[-length(.path)]
      .parent_kind <- .map_kind(.find(.parent)$x)
      if (identical(.parent_kind, if (.part == "reductions") "seurat" else "single_cell_experiment")) .owner <- .parent
    }
    for (.i in seq_len(min(length(.kk), 200))) {
      .k <- names(.kk)[[.i]]
      .child <- .kk[[.i]]
      .matrix <- if (!is.null(.owner) && .part == "reductions" && inherits(.child, "DimReduc"))
        SeuratObject::Embeddings(.child) else .child
      .embedding <- !is.null(.owner) && .map_matrix(.matrix)
      .target <- if (.embedding) .owner else .map_target(.child, c(.path, .k))
      .emit(.k, .child, .code_part(.x, .found$code, .k), target = .target,
        embedding = if (.embedding) .k else NULL)
    }
    if (length(.kk) > 200) cat("SANDHILL_MORE", length(.kk) - 200, "\n", sep = "\t")
  }
  invisible(NULL)
})
"#;

/// Finds an object by its path in Python, inside a function that has set
/// `ns` to the user's namespace: `walk(path)` returns the object and Python
/// code for it. `part(v, key)` gives one of an object's parts, `keys(v)` a
/// mapping's own keys, `is_table(v)` says whether the Data Explorer shows
/// it. For a matrix of an AnnData's subset, `v` says where to read it
/// (`is_subset(v)`, `read(v, rows, columns)`): anndata makes a copy of all of
/// it whenever it is asked for one. No classes here: each would stay in the
/// session with this code until Python next looks for what to clear away.
pub const PYTHON_WALK: &str = r#"    maps = ("obsm", "varm", "obsp", "varp", "layers")
    from collections.abc import Mapping
    from types import SimpleNamespace

    def from_anndata(v):
        # The class says it is from "anndata" since 0.14, before that from
        # "anndata._core.anndata".
        return [cls for cls in type(v).__mro__ if cls.__module__.split(".")[0] == "anndata"]

    def is_anndata(v):
        return any(cls.__name__ == "AnnData" for cls in from_anndata(v))

    def is_subset(v):
        return type(v) is SimpleNamespace and hasattr(v, "subset_of")

    def is_a(v, name):
        # anndata has classes of its own for a subset's tables, over those
        # of pandas and NumPy.
        if is_subset(v):
            v = v.subset_of
        kinds = type(v).__mro__ if from_anndata(v) else (type(v),)
        return any(cls.__name__ == name for cls in kinds)

    def subset(whole, index):
        """Where to read a matrix of an AnnData's subset: from that of the
        object it is a subset of, at these rows and columns."""
        import numpy as np
        def places(n, at):
            return np.arange(n)[at if isinstance(at, slice) else np.asarray(at)]
        index = tuple(index) + (slice(None),) * (2 - len(index))
        rows, columns = map(places, whole.shape, index)
        v = SimpleNamespace(subset_of=whole, rows=rows, columns=columns, dtype=whole.dtype,
                            shape=(len(rows), len(columns)), ndim=2)
        if is_a(v, "ndarray"):
            v.nbytes = len(rows) * len(columns) * v.dtype.itemsize
        return v

    def read(v, rows, columns):
        """Rows and columns of a subset's matrix, the only ones copied."""
        import numpy as np
        rows, columns = v.rows[rows], v.columns[columns]
        if not is_a(v, "ndarray"):
            return v.subset_of[rows][:, columns]
        block = np.ndim(rows) and np.ndim(columns)
        return v.subset_of[np.ix_(rows, columns) if block else (rows, columns)]

    def stored(v, key):
        """X of an AnnData, or what one of its mappings holds as `key`."""
        try:
            if is_anndata(v):
                whole, index = v._adata_ref.X if v.is_view else None, (v._oidx, v._vidx)
            else:
                whole, index = v.parent_mapping[key], v.subset_idx
            if len(whole.shape) == 2 and not hasattr(whole, "columns"):
                return subset(whole, index if isinstance(index, tuple) else (index,))
        except AttributeError:
            pass
        return v.X if is_anndata(v) else v[key]

    def keys(mapping):
        # Since 0.13 anndata has X among an object's layers, as None. A
        # layer named "None" is another, and a dictionary's None its own.
        if from_anndata(mapping):
            return [k for k in mapping.keys() if k is not None]
        return mapping.keys()

    def part(v, key):
        if is_anndata(v) and key == "X":
            return stored(v, key)
        if type(v).__name__ == "Raw" or is_anndata(v):
            return getattr(v, key)
        if is_a(v, "DataFrame") and hasattr(v, "columns"):
            return v.iloc[:, [str(c) for c in v.columns].index(key)]
        if isinstance(v, Mapping):
            found = next(k for k in keys(v) if str(k) == key)
            return stored(v, found) if from_anndata(v) else v[found]
        if isinstance(v, (list, tuple)) and key.startswith("[") and key.endswith("]"):
            return v[int(key[1:-1])]
        if is_a(v, "ndarray") and getattr(v, "ndim", 0) == 2:
            column = int(key[3:-1])
            return read(v, slice(None), column) if is_subset(v) else v[:, column]
        raise KeyError(f"no part named {key}")

    def code_part(v, code, key):
        if type(v).__name__ == "Raw" or is_anndata(v):
            return f"{code}.{key}"
        if is_a(v, "DataFrame") and hasattr(v, "columns"):
            column = next(c for c in v.columns if str(c) == key)
            return f"{code}[{column!r}]"
        if is_a(v, "ndarray") and getattr(v, "ndim", 0) == 2:
            return f"{code}[:, {int(key[3:-1])}]"
        if isinstance(v, Mapping):
            return f"{code}[{next(k for k in keys(v) if str(k) == key)!r}]"
        return f"{code}{key}"

    def walk(path):
        if path[0] not in ns:
            raise NameError(f"no variable named {path[0]}")
        v, code = ns[path[0]], path[0]
        for key in path[1:]:
            v, code = part(v, key), code_part(v, code, key)
        return v, code

    def is_table(v):
        if is_a(v, "DataFrame") and hasattr(v, "iloc"):
            return True
        return is_a(v, "ndarray") and getattr(v, "ndim", 0) == 2

"#;

const PYTHON: &str = r#"def _sandhill_variables(path):
    import sys, types
    ip = globals().get("get_ipython", lambda: None)()
    ns = ip.user_ns if ip is not None else globals()
    hidden = set(getattr(ip, "user_ns_hidden", None) or ())
    functions = (types.FunctionType, types.BuiltinFunctionType, types.MethodType)
    scalars = (int, float, complex, bool, str, bytes, type(None))
    by = "×"
    limit = 200

    def names(label, items):
        items = [str(i) for i in items]
        if not items:
            return ""
        return f"; {label}: " + ", ".join(items[:8]) + (", …" if len(items) > 8 else "")

    def first(values, n):
        shown = ", ".join(repr(v) if isinstance(v, str) else str(v) for v in values)
        return shown + (", …" if n > len(values) else "")

    def describe(v):
        name = type(v).__name__
        shape = getattr(v, "shape", None)
        if name == "AnnData":
            return (f"{v.n_obs:,} obs {by} {v.n_vars:,} vars" + names("obs", v.obs.columns)
                    + names("layers", keys(v.layers)) + names("obsm", keys(v.obsm)))
        if is_a(v, "DataFrame") and isinstance(shape, tuple):
            return f"{shape[0]:,} {by} {shape[1]:,}" + names("columns", v.columns)
        if name == "Series" and isinstance(shape, tuple):
            return f"{shape[0]:,} values, {v.dtype}: " + first(list(v.head(5)), shape[0])
        if isinstance(v, functions):
            try:
                import inspect
                return f"{v.__name__}{inspect.signature(v)}"
            except Exception:
                return getattr(v, "__name__", "function")
        if isinstance(shape, tuple) and shape:
            dtype = getattr(v, "dtype", None)
            text = f" {by} ".join(f"{n:,}" for n in shape) + (f" {dtype}" if dtype is not None else "")
            nnz = getattr(v, "nnz", None)
            return text + (f", {nnz:,} stored" if isinstance(nnz, int) else "")
        if isinstance(v, Mapping):
            own = keys(v)
            return f"{len(own):,} item{'' if len(own) == 1 else 's'}" + names("keys", list(own)[:9])
        if isinstance(v, (list, tuple, set, frozenset)):
            return f"{len(v):,} item{'' if len(v) == 1 else 's'}"
        return repr(v)[:100]

    def kind(v):
        if isinstance(v, functions):
            return "function"
        if isinstance(v, scalars) or getattr(v, "shape", None) == ():
            return "value"
        return "data"

    def class_name(v):
        # A subset's tables as what they are: a DataFrame, an ndarray.
        if is_subset(v):
            return type(v.subset_of).__name__
        return "DataFrame" if is_a(v, "DataFrame") else type(v).__name__

    def size(v):
        name = type(v).__name__
        if is_anndata(v) and v.is_view:
            # anndata would copy each of its matrices to count them.
            return -1
        if (is_a(v, "DataFrame") or name == "Series") and hasattr(v, "memory_usage"):
            used = v.memory_usage(index=True, deep=False)
            return int(used.sum() if hasattr(used, "sum") else used)
        if all(hasattr(v, a) for a in ("data", "indices", "indptr")):
            return int(v.data.nbytes + v.indices.nbytes + v.indptr.nbytes)
        if is_subset(v) or hasattr(v, "nbytes"):
            return int(v.nbytes)
        return sys.getsizeof(v)

    def has_parts(v):
        name = type(v).__name__
        if name in ("AnnData", "Raw"):
            return True
        if is_a(v, "DataFrame") and hasattr(v, "columns"):
            return len(v.columns) > 0
        if is_a(v, "ndarray") and getattr(v, "ndim", 0) == 2:
            return v.shape[1] > 0
        if isinstance(v, Mapping):
            return len(keys(v)) > 0
        return isinstance(v, (list, tuple)) and len(v) > 0

__WALK__
__MAP_OBJECT__
    def parts(v):
        """The first `limit` parts as (name, value), and how many there are."""
        name = type(v).__name__
        if is_anndata(v):
            shown = ["X", "obs", "var"] + [k for k in maps if getattr(v, k, None) is not None and keys(getattr(v, k))]
            shown += ["uns"] if len(v.uns) else []
            shown += ["raw"] if v.raw is not None else []
            found = [(k, part(v, k)) for k in shown]
            found = [(k, value) for k, value in found if k != "X" or value is not None]
            return found, len(found)
        if name == "Raw":
            return [("X", v.X), ("var", v.var)], 2
        if is_a(v, "DataFrame") and hasattr(v, "columns"):
            n = len(v.columns)
            return [(str(c), v.iloc[:, i]) for i, c in enumerate(v.columns[:limit])], n
        if is_a(v, "ndarray") and getattr(v, "ndim", 0) == 2:
            shown = range(min(v.shape[1], limit))
            if is_subset(v):
                import numpy as np
                # Listed by its length and type alone.
                column = np.broadcast_to(np.zeros((), v.dtype), v.shape[:1])
                return [(f"[:,{i}]", column) for i in shown], v.shape[1]
            return [(f"[:,{i}]", v[:, i]) for i in shown], v.shape[1]
        if isinstance(v, Mapping):
            import itertools
            own = keys(v)
            shown = itertools.islice(own, limit)
            return [(str(k), stored(v, k) if from_anndata(v) else v[k]) for k in shown], len(own)
        if isinstance(v, (list, tuple)):
            return [(f"[{i}]", x) for i, x in enumerate(v[:limit])], len(v)
        return [], 0

    def emit(key, value, code, path=(), target=(), embedding=None):
        try:
            text = " ".join(describe(value).split())
        except Exception:
            text = ""
        try:
            nbytes = size(value)
        except Exception:
            nbytes = -1
        try:
            more = 1 if has_parts(value) else 0
        except Exception:
            more = 0
        try:
            table = 1 if is_table(value) else 0
        except Exception:
            table = 0
        clean = " ".join(str(key).split())
        def hex_text(p):
            return str(p).encode("utf-8").hex()
        fields = [hex_text(p) for p in path]
        if target:
            fields.extend(("@cellmap", "-" if embedding is None else hex_text(embedding)))
            fields.extend(map(hex_text, target))
        print("SANDHILL_VAR", clean, kind(value), class_name(value), nbytes, more, table, text, code, *fields, sep="\t")

    def map_target(value, path):
        try:
            return path if is_anndata(value) and map_embeddings(value) else ()
        except Exception:
            return ()

    if not path:
        for key, value in list(ns.items()):
            if key.startswith("_") or key in hidden or key in ("In", "Out", "exit", "quit", "get_ipython"):
                continue
            if isinstance(value, (types.ModuleType, type)):
                continue
            emit(key, value, key, target=map_target(value, [key]))
        return
    v, code = walk(path)
    listed, total = parts(v)
    owner = path[:-1] if len(path) > 1 and path[-1] == "obsm" and is_anndata(walk(path[:-1])[0]) else ()
    for key, value in listed:
        if owner and map_matrix(value):
            emit(key, value, code_part(v, code, key), target=owner, embedding=key)
        else:
            emit(key, value, code_part(v, code, key), target=map_target(value, path + [key]))
    if total > len(listed):
        print("SANDHILL_MORE", total - len(listed), sep="\t")

_sandhill_variables(__PATH__)
del _sandhill_variables
"#;

const R_DELETE: &str = r#"local({
  .names <- __NAMES__
  rm(list = intersect(.names, ls(envir = globalenv(), all.names = TRUE)), envir = globalenv())
  invisible(gc())
})
"#;

const PYTHON_DELETE: &str = r#"def _sandhill_delete(names):
    import gc, re
    ip = globals().get("get_ipython", lambda: None)()
    ns = ip.user_ns if ip is not None else globals()
    gone = [ns.pop(n) for n in names if n in ns]
    held = lambda v: any(v is g for g in gone)
    # IPython keeps outputs too (Out, _, _12, and copies of _ and _12 in
    # its hidden names), which would hold on to them.
    for space in (ns, getattr(ip, "user_ns_hidden", None)):
        if isinstance(space, dict):
            for key in [k for k, v in space.items() if re.fullmatch(r"_+|_\d+", k) and held(v)]:
                space[key] = None
    out = ns.get("Out")
    if isinstance(out, dict):
        for key in [k for k, v in out.items() if held(v)]:
            del out[key]
    hook = getattr(ip, "displayhook", None)
    for attr in ("_", "__", "___"):
        if held(getattr(hook, attr, None)):
            setattr(hook, attr, "")
    gone.clear()
    gc.collect()

_sandhill_delete(__NAMES__)
del _sandhill_delete
"#;

/// The code that lists the variables at `path` (empty for all of them) in
/// a session of `language`.
pub fn list_code(language: &str, path: &[String]) -> Option<String> {
    match normalize(language).as_str() {
        "r" => Some(
            R.replace("__WALK__", R_WALK)
                .replace("__MAP_OBJECT__", cellmap::R_OBJECT)
                .replace("__PATH__", &r_strings(path)),
        ),
        "python" => Some(
            PYTHON
                .replace("__WALK__", PYTHON_WALK)
                .replace("__MAP_OBJECT__", cellmap::PYTHON_OBJECT)
                .replace("__PATH__", &python_strings(path)),
        ),
        _ => None,
    }
}

/// The code that deletes `names` from a session of `language` and frees
/// their memory.
pub fn delete_code(language: &str, names: &[String]) -> Option<String> {
    match normalize(language).as_str() {
        "r" => Some(R_DELETE.replace("__NAMES__", &r_strings(names))),
        "python" => Some(PYTHON_DELETE.replace("__NAMES__", &python_strings(names))),
        _ => None,
    }
}

fn normalize(language: &str) -> String {
    match language.to_ascii_lowercase().as_str() {
        "python3" => "python".into(),
        other => other.into(),
    }
}

/// A JSON string is also an R string literal and a Python one: both read
/// `\"`, `\\`, `\n` and `\u00XX`.
pub(crate) fn literal(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

pub(crate) fn r_strings(items: &[String]) -> String {
    if items.is_empty() {
        return "character(0)".into();
    }
    let items: Vec<String> = items.iter().map(|s| literal(s)).collect();
    format!("c({})", items.join(", "))
}

pub(crate) fn python_strings(items: &[String]) -> String {
    let items: Vec<String> = items.iter().map(|s| literal(s)).collect();
    format!("[{}]", items.join(", "))
}

/// The variables in what the listing printed, and how many were left out.
pub fn parse(stdout: &str) -> (Vec<Variable>, u64) {
    let mut more = 0;
    let variables = stdout
        .lines()
        .filter_map(|line| {
            if let Some(n) = line.strip_prefix(MORE) {
                more = n.trim().parse().unwrap_or(0);
                return None;
            }
            let mut fields = line.strip_prefix(MARK)?.strip_prefix('\t')?.split('\t');
            let name = fields.next()?.to_string();
            let kind = fields.next()?.to_string();
            let class = fields.next()?.to_string();
            let size = fields
                .next()?
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|s| *s >= 0.0)
                .map(|s| s as u64);
            let children = fields.next()?.trim() == "1";
            let table = fields.next()?.trim() == "1";
            let summary = fields.next().unwrap_or("").trim().to_string();
            let accessor = fields.next().filter(|s| !s.is_empty()).map(str::to_string);
            let cellmap = if fields.next() == Some("@cellmap") {
                parse_map_target(fields)
            } else {
                None
            };
            Some(Variable {
                name,
                kind,
                class,
                size,
                children,
                table,
                cellmap,
                summary,
                accessor,
            })
        })
        .collect();
    (variables, more)
}

fn parse_map_target(mut fields: std::str::Split<'_, char>) -> Option<CellMapTarget> {
    let decode = |hex: &str| -> Option<String> {
        if !hex.is_ascii() || !hex.len().is_multiple_of(2) {
            return None;
        }
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        String::from_utf8(bytes).ok()
    };
    let embedding = match fields.next()? {
        "-" => None,
        hex => Some(decode(hex)?),
    };
    let path = fields.map(decode).collect::<Option<Vec<_>>>()?;
    (!path.is_empty()).then_some(CellMapTarget { path, embedding })
}

/// What a quiet run printed.
pub struct Printed {
    pub stdout: String,
    /// The error it raised, as "Name: message".
    pub error: Option<String>,
}

/// Runs `code` quietly in a session and waits up to `timeout` for it to
/// finish.
pub async fn run_quietly(
    handle: &SessionHandle,
    journal: &Journal,
    code: String,
    timeout: Duration,
) -> Result<Printed> {
    quiet_output(
        handle,
        journal,
        timeout,
        handle.execute(code, None, true, None, None),
    )
    .await
}

pub(crate) async fn read_map_quietly(
    handle: &SessionHandle,
    journal: &Journal,
    code: String,
) -> Result<Printed> {
    let read = handle.execute_quiet_read(code);
    quiet_output(handle, journal, MAP_TIMEOUT, read)
        .await
        .map_err(|error| match error.downcast_ref::<TookTooLong>() {
            Some(_) => anyhow::anyhow!(sandhill_proto::CELLMAP_SLOW),
            None => error,
        })
}

async fn quiet_output(
    handle: &SessionHandle,
    journal: &Journal,
    timeout: Duration,
    execute: impl Future<Output = Result<sandhill_proto::RunStarted>>,
) -> Result<Printed> {
    // Subscribe first, so the end of a quick run isn't missed.
    let mut events = handle.subscribe();
    let run = execute.await?.run;
    let finished = async {
        loop {
            match events.recv().await {
                Ok(event) if event.run.as_deref() == Some(run.as_str()) => {
                    if event.msg_type == EVENT_RUN_FINISHED {
                        return Ok(event.content["status"] == "aborted");
                    }
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => bail!("the session ended"),
            }
        }
    };
    let dropped = match tokio::time::timeout(timeout, finished).await {
        Ok(result) => result?,
        Err(_) => return Err(TookTooLong.into()),
    };
    if dropped {
        // Asked again in vain, or the user's code went first: it never ran.
        journal.forget_run(&run)?;
        bail!(sandhill_proto::CELLMAP_BUSY);
    }
    // The journal has every event of the run by the time it finishes.
    let mut printed = Printed {
        stdout: String::new(),
        error: None,
    };
    for (msg_type, content) in journal.run_events(&run, i64::MAX)? {
        match msg_type.as_str() {
            "stream" if content["name"] == "stdout" => printed
                .stdout
                .push_str(content["text"].as_str().unwrap_or("")),
            "error" => {
                printed.error = Some(format!(
                    "{}: {}",
                    content["ename"].as_str().unwrap_or("Error"),
                    content["evalue"].as_str().unwrap_or("")
                ))
            }
            _ => {}
        }
    }
    // Read once, it needn't stay: listing after every run would fill the journal.
    journal.forget_run(&run)?;
    Ok(printed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_listing_and_skips_the_rest() {
        let out = "noise\nSANDHILL_VAR\tseu\tdata\tSeurat\t3.12e+08\t1\t0\t2,638 cells × 13,714 features\nSANDHILL_VAR\tx\tvalue\tint\t28\t0\t0\t3\nSANDHILL_VAR\tobs\tdata\tDataFrame\t1200\t1\t1\t3 × 2\nSANDHILL_MORE\t12\t\n";
        let (variables, more) = parse(out);
        assert_eq!(
            variables,
            vec![
                Variable {
                    name: "seu".into(),
                    kind: "data".into(),
                    class: "Seurat".into(),
                    size: Some(312_000_000),
                    children: true,
                    table: false,
                    cellmap: None,
                    summary: "2,638 cells × 13,714 features".into(),
                    accessor: None,
                },
                Variable {
                    name: "x".into(),
                    kind: "value".into(),
                    class: "int".into(),
                    size: Some(28),
                    children: false,
                    table: false,
                    cellmap: None,
                    summary: "3".into(),
                    accessor: None,
                },
                Variable {
                    name: "obs".into(),
                    kind: "data".into(),
                    class: "DataFrame".into(),
                    size: Some(1200),
                    children: true,
                    table: true,
                    cellmap: None,
                    summary: "3 × 2".into(),
                    accessor: None,
                },
            ]
        );
        assert_eq!(more, 12);
    }

    #[test]
    fn paths_and_names_go_in_as_string_literals() {
        let path = vec!["seu".to_string(), "meta \"data\"\\\n".to_string()];
        let r = list_code("R", &path).unwrap();
        assert!(r.contains(r#".path <- c("seu", "meta \"data\"\\\n")"#));
        assert!(
            list_code("r", &[])
                .unwrap()
                .contains(".path <- character(0)")
        );
        let py = list_code("python3", &path).unwrap();
        assert!(py.contains(r#"_sandhill_variables(["seu", "meta \"data\"\\\n"])"#));
        let delete = delete_code("python", &["a".into(), "b".into()]).unwrap();
        assert!(delete.contains(r#"_sandhill_delete(["a", "b"])"#));
        assert!(
            delete_code("r", &["a".into()])
                .unwrap()
                .contains(r#".names <- c("a")"#)
        );
        assert!(list_code("julia", &[]).is_none());
    }
}
