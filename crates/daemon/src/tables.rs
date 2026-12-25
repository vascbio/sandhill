//! Tables for the Data Explorer: a data frame or matrix in a session, read a
//! page of rows at a time. Filtering, sorting and the column summaries run in
//! the kernel, quietly, as the variable listing does, so only the rows on
//! screen leave it. Objects are found by the same paths as the Variables
//! pane's (`seu`, `meta.data`), with the walk shared with `variables`.

use sandhill_proto::{
    ColumnSummary, TableColumn, TableCopyLabels, TableFilter, TableSort, ValueCount,
};
use serde_json::Value;

use crate::variables::{PYTHON_WALK, R_WALK};

mod copy;
mod filter_code;
pub(crate) use copy::read_copy;
pub use copy::{MAX_COPY_CELLS, copy_cell_text, copy_text};
pub use filter_code::filters_as_code;

/// Rows a page has unless asked otherwise, and at most.
pub const ROWS: u32 = 200;
pub const MAX_ROWS: u32 = 2000;
/// Columns a page has cells of, or a summary covers, unless asked
/// otherwise, and at most: a wide table is read a block of columns at a
/// time, as it is a page of rows.
pub const COLUMNS: u32 = 100;
pub const MAX_COLUMNS: u32 = 1000;

/// What the code is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Rows,
    Copy(TableCopyLabels),
    Summary,
    Export,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Mode::Rows => "rows",
            Mode::Copy(_) => "copy",
            Mode::Summary => "summary",
            Mode::Export => "export",
        }
    }

    fn labels(self) -> &'static str {
        match self {
            Mode::Copy(TableCopyLabels::Named) => "named",
            Mode::Copy(TableCopyLabels::Shown) => "shown",
            _ => "none",
        }
    }
}

/// What to read from the table.
pub struct Ask<'a> {
    pub mode: Mode,
    pub path: &'a [String],
    pub sort: &'a [TableSort],
    pub filters: &'a [TableFilter],
    pub search: &'a str,
    pub offset: u64,
    pub limit: u32,
    /// The columns to read cells of, or summarize.
    pub column_offset: u32,
    pub column_limit: u32,
    /// Explicit original positions; overrides the contiguous window.
    pub columns: Option<&'a [u32]>,
    /// Whether rows include column metadata, or a copy includes titles.
    pub headers: bool,
    /// The file to write for copy or CSV export.
    pub file: &'a str,
}

const R: &str = r#"local({
  .path <- __PATH__
  .mode <- __MODE__
  .sort_col <- __SORT_COL__
  .sort_desc <- __SORT_DESC__
  .filters <- __FILTERS__
  .search <- __SEARCH__
  .offset <- __OFFSET__
  .limit <- __LIMIT__
  .label_mode <- __LABEL_MODE__
  .col_offset <- __COL_OFFSET__
  .col_limit <- __COL_LIMIT__
  .projection <- __COLUMNS__
  .headers <- __HEADERS__
  .file <- __FILE__
__WALK__
  .found <- .find(.path)
  .x <- .found$x
  if (!.is_table(.x)) stop(
    if (grepl("^[aeiou]", class(.x)[1], ignore.case = TRUE)) "an " else "a ",
    class(.x)[1], " can't be shown as a table")
  .rn <- if (is.matrix(.x) || inherits(.x, "DataFrame")) rownames(.x) else
    if (!inherits(.x, c("tbl_df", "data.table")) && .row_names_info(.x) > 0) rownames(.x) else NULL
  if (inherits(.x, "DataFrame")) .x <- as.data.frame(.x)
  .matrix <- is.matrix(.x)
  .n <- NROW(.x)
  .width <- NCOL(.x)
  .names <- colnames(.x)
  if (is.null(.names)) .names <- paste0("[,", seq_len(.width), "]")
  .col <- function(j) if (.matrix) .x[, j] else .x[[j]]
  # Rows i of column j, without copying a matrix's whole column.
  .part <- function(j, i) if (.matrix) .x[i, j] else .x[[j]][i]
  .esc <- function(s) {
    s <- gsub("\\", "\\\\", s, fixed = TRUE)
    s <- gsub("\t", "\\t", s, fixed = TRUE)
    s <- gsub("\n", "\\n", s, fixed = TRUE)
    gsub("\r", "\\r", s, fixed = TRUE)
  }
  .line <- function(...) {
    cat(..., sep = "\t")
    cat("\n")
  }
  .kind <- function(v) {
    if (is.factor(v)) return("category")
    if (is.logical(v)) return("logical")
    if (inherits(v, c("Date", "POSIXt"))) return("date")
    if (is.numeric(v)) return("number")
    if (is.character(v)) return("text")
    "other"
  }
  .type <- function(v) {
    if (is.factor(v)) return(if (is.ordered(v)) "ord" else "fct")
    if (inherits(v, "Date")) return("date")
    if (inherits(v, "POSIXt")) return("dttm")
    switch(typeof(v), double = "dbl", integer = "int", character = "chr", logical = "lgl",
      complex = "cplx", list = "list", typeof(v))
  }
  .stringify <- function(v) {
    if (is.list(v)) vapply(v, function(e) paste(format(e), collapse = ", "), "") else as.character(v)
  }
  .cells <- function(v, out) {
    out <- .esc(out)
    out[is.na(v)] <- "\\N"
    out
  }
  .labels <- function(i) if (is.null(.rn)) as.character(i) else .rn[i]
  .mask <- rep(TRUE, .n)
  for (.f in .filters) {
    .v <- .col(.f$col)
    .a <- .f$values
    .num <- is.numeric(.v) && !is.factor(.v)
    .val <- function(i) if (.num) as.numeric(.a[[i]]) else .a[[i]]
    if (.f$op %in% c("not between", "abs >")) {
      if (.kind(.v) != "number") stop(.f$op, " needs a number column")
      .limits <- suppressWarnings(as.numeric(.a))
      if (length(.limits) != (if (.f$op == "not between") 2L else 1L) ||
          any(!is.finite(.limits))) stop("invalid limits for ", .f$op)
    }
    .s <- as.character(.v)
    .m <- switch(.f$op,
      "<" = .v < .val(1), "<=" = .v <= .val(1), ">" = .v > .val(1), ">=" = .v >= .val(1),
      "=" = if (.num) .v == .val(1) else .s == .a[[1]],
      "!=" = if (.num) .v != .val(1) else .s != .a[[1]],
      "between" = .v >= .val(1) & .v <= .val(2),
      "not between" = .v < .limits[[1]] | .v > .limits[[2]],
      "abs >" = abs(.v) > .limits[[1]],
      "in" = .s %in% .a,
      "not in" = !(.s %in% .a) & !is.na(.v),
      "contains" = grepl(tolower(.a[[1]]), tolower(.s), fixed = TRUE),
      "missing" = is.na(.v),
      "present" = !is.na(.v),
      stop("unknown filter: ", .f$op))
    .m[is.na(.m)] <- FALSE
    .mask <- .mask & .m
  }
  if (nzchar(.search)) {
    .keyword <- tolower(.search)
    .matches <- rep(FALSE, .n)
    for (.j in seq_len(.width)) {
      .v <- .col(.j)
      .matches <- .matches | (!is.na(.v) & grepl(.keyword, tolower(as.character(.v)), fixed = TRUE))
    }
    .mask <- .mask & .matches
  }
  .idx <- which(.mask)
  if (length(.sort_col)) {
    .keys <- lapply(seq_along(.sort_col), function(i) {
      k <- xtfrm(.col(.sort_col[[i]])[.idx])
      if (.sort_desc[[i]]) -k else k
    })
    .idx <- .idx[do.call(order, c(.keys, list(na.last = TRUE)))]
  }
  .cols <- if (is.null(.projection)) seq_len(max(0, min(.col_limit, .width - .col_offset))) + .col_offset else .projection
  if (any(.cols < 1 | .cols > .width)) stop("projected column is outside the table")
  # Each column's kind and type: a matrix's are all its first column's.
  .each <- function(f, js) {
    if (!length(js)) return(character(0))
    if (.matrix) rep(f(.x[0, 1]), length(js)) else vapply(js, function(j) f(.col(j)), "")
  }
  if (.mode == "rows") {
    .line("SANDHILL_TABLE", .n, length(.idx), .width, .esc(.found$code), as.integer(.matrix), as.integer(!is.null(.rn)))
    if (.headers && .width && (is.null(.projection) || length(.projection))) {
      .all <- if (is.null(.projection)) seq_len(.width) else .cols
      writeLines(paste("SANDHILL_COL", .esc(.names[.all]), .each(.kind, .all), .each(.type, .all), sep = "\t"))
    }
    .line("SANDHILL_KINDS", .each(.kind, .cols))
    .page <- .idx[seq_len(max(0, min(.limit, length(.idx) - .offset))) + .offset]
    if (length(.page)) {
      .out <- lapply(.cols, function(j) {
        v <- .part(j, .page)
        .cells(v, substr(.stringify(v), 1, 500))
      })
      writeLines(do.call(paste, c(list("SANDHILL_ROW", .esc(.labels(.page))), .out, list(sep = "\t"))))
    }
  }
  if (.mode == "copy") {
    .include_labels <- .label_mode == "shown" || (.label_mode == "named" && !is.null(.rn))
    .wide <- length(.cols) + as.integer(.include_labels)
    if (.limit * .wide > __MAX_COPY_CELLS__) stop("too many cells to copy")
    .page <- .idx[seq_len(max(0, min(.limit, length(.idx) - .offset))) + .offset]
    .copy_file <- function() {
      .bytes <- 0
      .check_size <- function(s) {
        .bytes <<- .bytes + sum(nchar(enc2utf8(s), type = "bytes", keepNA = FALSE))
        if (.bytes > __MAX_COPY_BYTES__) stop("Copy takes at most 64 MB of text. Select fewer cells, or save the table as CSV.")
        s
      }
      .out_file <- file(.file, "wb")
      on.exit(close(.out_file), add = TRUE)
      .write <- function(rows) writeLines(enc2utf8(rows), .out_file, useBytes = TRUE)
      .kinds <- .each(.kind, .cols)
      .write(paste(c(if (.include_labels) "text" else character(), .kinds), collapse = "\t"))
      if (.headers) {
        .titles <- c(if (.include_labels) "" else character(), .names[.cols])
        .write(paste(.esc(.check_size(.titles)), collapse = "\t"))
      }
      .batch <- max(1L, 65536L %/% .wide)
      for (.i in seq_len(ceiling(length(.page) / .batch))) {
        .start <- 1L + (.i - 1L) * .batch
        .chunk <- .page[.start:min(length(.page), .start + .batch - 1L)]
        .prefix <- if (.include_labels) list(.esc(.check_size(.labels(.chunk)))) else list()
        .out <- lapply(seq_along(.cols), function(k) {
          v <- .part(.cols[k], .chunk)
          out <- .stringify(v)
          out[is.na(v)] <- ""
          .cells(v, if (.kinds[k] == "number") out else .check_size(out))
        })
        .write(do.call(paste, c(.prefix, .out, list(sep = "\t"))))
      }
    }
    if (.wide) .copy_file()
    .line("SANDHILL_COPY", length(.page), .wide)
  }
  if (.mode == "summary") {
    .line("SANDHILL_TABLE", .n, length(.idx), .width)
    for (.j in .cols) {
      .v <- .part(.j, .idx)
      .k <- .kind(.v)
      .w <- .v[!is.na(.v)]
      .d <- tryCatch(length(unique(.w)), error = function(e) NA)
      .stats <- rep("", 4)
      .hist <- ""
      if (.k == "number" && length(.w)) {
        .w <- as.numeric(.w)
        .w <- .w[is.finite(.w)]
        if (length(.w)) {
          .lo <- min(.w)
          .hi <- max(.w)
          .stats <- as.character(c(.lo, .hi, mean(.w), stats::median(.w)))
          .bins <- if (.hi > .lo) 20 else 1
          .at <- if (.hi > .lo) pmin(floor((.w - .lo) / (.hi - .lo) * 20) + 1, 20) else rep(1, length(.w))
          .hist <- paste(tabulate(.at, .bins), collapse = ",")
        }
      }
      .line("SANDHILL_SUM", .j - 1, sum(is.na(.v)), if (is.na(.d)) "" else .d, .stats, .hist)
      if (.k != "number" && .k != "other" && !is.na(.d) && .d <= 1000 && length(.w)) {
        .tab <- table(if (is.factor(.w)) droplevels(.w) else as.character(.w))
        if (!is.factor(.w) || length(.tab) > 10) .tab <- sort(.tab, decreasing = TRUE)
        .tab <- utils::head(.tab, 10)
        for (.i in seq_along(.tab)) .line("SANDHILL_TOP", .j - 1, .tab[[.i]], .esc(names(.tab)[[.i]]))
      }
      # The values in a plot's order, over all rows (so a filter never
      # recolours them): a factor's levels in use, text sorted as factor()
      # sorts it, FALSE before TRUE; at most 20, and not one per row.
      if (.k %in% c("category", "text", "logical")) {
        .a <- .part(.j, seq_len(.n))
        .a <- .a[!is.na(.a)]
        .lv <- tryCatch(
          if (is.factor(.a)) levels(droplevels(.a)) else sort(unique(as.character(.a))),
          error = function(e) character(0))
        if (length(.lv) && length(.lv) <= 20 && length(.lv) < length(.a))
          .line("SANDHILL_LEVELS", .j - 1, .esc(.lv))
      }
    }
  }
  if (.mode == "export") {
    .all <- lapply(seq_len(.width), function(j) .col(j)[.idx])
    names(.all) <- .names
    dir.create(dirname(.file), recursive = TRUE, showWarnings = FALSE)
    utils::write.csv(as.data.frame(.all, optional = TRUE, stringsAsFactors = FALSE), .file,
      row.names = if (is.null(.rn)) FALSE else .rn[.idx], fileEncoding = "UTF-8")
    .line("SANDHILL_WROTE", length(.idx))
  }
  invisible(NULL)
})
"#;

const PYTHON: &str = r#"def _sandhill_table(path, mode, sort, filters, offset, limit, col_offset, col_limit, headers, file, projection, search, label_mode):
    ip = globals().get("get_ipython", lambda: None)()
    ns = ip.user_ns if ip is not None else globals()
__WALK__
    v, code = walk(path)
    if not is_table(v):
        name = type(v.subset_of if is_subset(v) else v).__name__
        article = "an" if name[0] in "AEIOUaeiou" else "a"
        raise TypeError(f"{article} {name} can't be shown as a table")
    import numpy as np
    import pandas as pd
    if is_subset(v):
        # What is asked of its data frame below, without a copy of it all.
        t = SimpleNamespace(shape=v.shape, index=pd.RangeIndex(v.shape[0]), columns=pd.RangeIndex(v.shape[1]),
                            dtypes=pd.Series([v.dtype] * v.shape[1], dtype=object))
        column = lambda c, rows=slice(None): pd.Series(read(v, rows, c))
    else:
        # A plain data frame over the same values: since pandas 3 one of an
        # array is a copy unless told otherwise.
        t = v if type(v).__name__ == "DataFrame" else pd.DataFrame(v, copy=False)
        column = lambda c, rows=slice(None): t.iloc[rows, c]
    n, width = t.shape
    named_rows = not t.index.equals(pd.RangeIndex(n))
    cols = range(min(col_offset, width), min(width, col_offset + col_limit)) if projection is None else projection
    if any(c < 0 or c >= width for c in cols):
        raise IndexError("projected column is outside the table")
    types = pd.api.types

    def esc(s):
        return s.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n").replace("\r", "\\r")

    def line(*fields):
        print(*fields, sep="\t")

    def kind(s):
        return kind_of(s.dtype)

    def kind_of(d):
        if isinstance(d, pd.CategoricalDtype):
            return "category"
        if types.is_bool_dtype(d):
            return "logical"
        if types.is_datetime64_any_dtype(d) or types.is_timedelta64_dtype(d):
            return "date"
        if types.is_numeric_dtype(d) and not types.is_complex_dtype(d):
            return "number"
        if d == object or types.is_string_dtype(d):
            return "text"
        return "other"

    def cells(s, check_size=None):
        out = []
        for x, missing in zip(s.tolist(), s.isna().to_numpy()):
            if missing:
                out.append("\\N")
            elif isinstance(x, float):
                out.append(repr(x))
            else:
                text = str(x)
                out.append(esc(text[:500] if check_size is None else check_size(text)))
        return out

    mask = np.ones(n, dtype=bool)
    for col, op, values in filters:
        s = column(col)
        k = kind(s)

        def val(i):
            if k == "number":
                return float(values[i])
            return pd.Timestamp(values[i]) if k == "date" else values[i]

        if op in ("not between", "abs >"):
            if k != "number":
                raise ValueError(f"{op} needs a number column")
            if len(values) != (2 if op == "not between" else 1) or not all(np.isfinite(float(v)) for v in values):
                raise ValueError(f"invalid limits for {op}")

        text = s.astype(str)
        present = s.notna()
        if op == "<":
            m = s < val(0)
        elif op == "<=":
            m = s <= val(0)
        elif op == ">":
            m = s > val(0)
        elif op == ">=":
            m = s >= val(0)
        elif op == "=":
            m = (s == val(0)) if k == "number" else (text == values[0]) & present
        elif op == "!=":
            m = ((s != val(0)) if k == "number" else (text != values[0])) & present
        elif op == "between":
            m = (s >= val(0)) & (s <= val(1))
        elif op == "not between":
            m = (s < val(0)) | (s > val(1))
        elif op == "abs >":
            # Comparing both tails also handles the smallest signed integer.
            threshold = val(0)
            m = (s < -threshold) | (s > threshold)
        elif op == "in":
            m = text.isin(values) & present
        elif op == "not in":
            m = ~text.isin(values) & present
        elif op == "contains":
            m = text.str.lower().str.contains(values[0].lower(), regex=False) & present
        elif op == "missing":
            m = ~present
        elif op == "present":
            m = present
        else:
            raise ValueError(f"unknown filter: {op}")
        mask &= m.fillna(False).to_numpy(dtype=bool)
    if search:
        keyword = search.lower()
        matches = np.zeros(n, dtype=bool)
        for c in range(width):
            s = column(c)
            m = s.notna() & s.astype(str).str.lower().str.contains(keyword, regex=False)
            matches |= m.fillna(False).to_numpy(dtype=bool)
        mask &= matches
    idx = np.flatnonzero(mask)
    if sort:
        keys = pd.DataFrame({i: column(c, idx).reset_index(drop=True) for i, (c, _) in enumerate(sort)})
        ascending = [not d for _, d in sort]
        try:
            order = keys.sort_values(list(keys.columns), ascending=ascending, na_position="last", kind="stable")
        except TypeError:
            order = keys.astype(str).sort_values(list(keys.columns), ascending=ascending, kind="stable")
        idx = idx[order.index.to_numpy()]

    if mode == "rows":
        dtypes = t.dtypes.tolist() if headers else None
        line("SANDHILL_TABLE", n, len(idx), width, esc(code), int(not is_a(v, "DataFrame")), int(named_rows))
        if headers:
            for c in (range(width) if projection is None else cols):
                line("SANDHILL_COL", esc(str(t.columns[c])), kind_of(dtypes[c]), str(dtypes[c]))
        line("SANDHILL_KINDS", *[kind_of(dtypes[c] if dtypes is not None else column(c).dtype) for c in cols])
        page = idx[offset:offset + limit]
        if len(page):
            labels = [esc(str(x)) for x in t.index[page]]
            columns = [cells(column(c, page)) for c in cols]
            print("\n".join("\t".join(["SANDHILL_ROW", label] + [col[r] for col in columns]) for r, label in enumerate(labels)))
    if mode == "copy":
        include_labels = label_mode == "shown" or (label_mode == "named" and named_rows)
        wide = len(cols) + include_labels
        if limit * wide > __MAX_COPY_CELLS__:
            raise ValueError("too many cells to copy")
        page = idx[offset:offset + limit]
        size = 0

        def check_size(text):
            nonlocal size
            size += len(text.encode("utf-8"))
            if size > __MAX_COPY_BYTES__:
                raise ValueError("Copy takes at most 64 MB of text. Select fewer cells, or save the table as CSV.")
            return text

        if wide:
            with open(file, "w", encoding="utf-8", newline="\n") as output:
                kinds = (["text"] if include_labels else []) + [kind(column(c)) for c in cols]
                output.write("\t".join(kinds) + "\n")
                if headers:
                    titles = ([""] if include_labels else []) + [esc(check_size(str(t.columns[c]))) for c in cols]
                    output.write("\t".join(titles) + "\n")
                batch = max(1, 65536 // wide)
                for start in range(0, len(page), batch):
                    chunk = page[start:start + batch]
                    columns = [[esc(check_size(str(x))) for x in t.index[chunk]]] if include_labels else []
                    columns.extend(cells(column(c, chunk), check_size) for c in cols)
                    output.write("\n".join("\t".join(row) for row in zip(*columns)) + "\n")
        line("SANDHILL_COPY", len(page), wide)
    if mode == "summary":
        line("SANDHILL_TABLE", n, len(idx), width)
        for c in cols:
            s = column(c, idx)
            k = kind(s)
            present = s.dropna()
            try:
                distinct = int(present.nunique())
            except TypeError:
                distinct = ""
            stats, hist = ["", "", "", ""], ""
            if k == "number" and len(present):
                w = pd.to_numeric(present, errors="coerce").to_numpy(dtype=float)
                w = w[np.isfinite(w)]
                if len(w):
                    lo, hi = float(w.min()), float(w.max())
                    stats = [repr(lo), repr(hi), repr(float(w.mean())), repr(float(np.median(w)))]
                    counts = np.histogram(w, bins=20, range=(lo, hi))[0] if hi > lo else [len(w)]
                    hist = ",".join(str(int(x)) for x in counts)
            line("SANDHILL_SUM", c, len(s) - len(present), distinct, *stats, hist)
            if k not in ("number", "other") and distinct != "" and distinct <= 1000 and len(present):
                if k == "category":
                    counts = present.value_counts(sort=False)
                    counts = counts[counts > 0]
                    if len(counts) > 10:
                        counts = counts.sort_values(ascending=False, kind="stable")
                else:
                    counts = present.astype(str).value_counts()
                for value, count in list(counts.items())[:10]:
                    line("SANDHILL_TOP", c, int(count), esc(str(value)))
            # The values in a plot's order, over all rows (a filter never
            # recolours them): a category's own order of those in use, text
            # sorted, False before True; at most 20, and not one per row.
            if k in ("category", "text", "logical"):
                whole = column(c).dropna()
                try:
                    if k == "category":
                        levels = list(whole.cat.remove_unused_categories().cat.categories)
                    elif k == "logical":
                        levels = sorted(set(bool(x) for x in whole.tolist()))
                    else:
                        levels = sorted(set(whole.astype(str).tolist()))
                except Exception:
                    levels = []
                if 0 < len(levels) <= 20 and len(levels) < len(whole):
                    line("SANDHILL_LEVELS", c, *[esc(str(v)) for v in levels])
    if mode == "export":
        import os
        os.makedirs(os.path.dirname(file) or ".", exist_ok=True)
        if is_subset(v):
            batch = max(1, 1_000_000 // max(width, 1))
            for start in range(0, max(len(idx), 1), batch):
                chunk = pd.DataFrame(read(v, idx[start:start + batch], slice(None)))
                chunk.to_csv(file, index=False, header=start == 0, mode="a" if start else "w")
        else:
            t.iloc[idx].to_csv(file, index=named_rows)
        line("SANDHILL_WROTE", len(idx))

_sandhill_table(__PATH__, __MODE__, __SORT__, __FILTERS__, __OFFSET__, __LIMIT__, __COL_OFFSET__, __COL_LIMIT__, __HEADERS__, __FILE__, __COLUMNS__, __SEARCH__, __LABEL_MODE__)
del _sandhill_table
"#;

/// The code that reads `ask` from the table at its path in a session of
/// `language`.
pub fn code(language: &str, ask: &Ask) -> Option<String> {
    match language.to_ascii_lowercase().as_str() {
        "r" => Some(r_code(ask)),
        "python" | "python3" => Some(python_code(ask)),
        _ => None,
    }
}

fn r_code(ask: &Ask) -> String {
    let sort_col: Vec<String> = ask
        .sort
        .iter()
        .map(|s| format!("{}L", s.column + 1))
        .collect();
    let sort_desc: Vec<&str> = ask
        .sort
        .iter()
        .map(|s| if s.descending { "TRUE" } else { "FALSE" })
        .collect();
    let filters: Vec<String> = ask
        .filters
        .iter()
        .map(|f| {
            format!(
                "list(col = {}L, op = {}, values = {})",
                f.column + 1,
                literal(&f.op),
                r_strings(&f.values)
            )
        })
        .collect();
    R.replace("__WALK__", R_WALK)
        .replace("__LABEL_MODE__", &literal(ask.mode.labels()))
        .replace("__MAX_COPY_CELLS__", &MAX_COPY_CELLS.to_string())
        .replace("__MAX_COPY_BYTES__", &copy::MAX_COPY_BYTES.to_string())
        .replace("__PATH__", &r_strings(ask.path))
        .replace("__MODE__", &literal(ask.mode.name()))
        .replace("__SORT_COL__", &format!("c({})", sort_col.join(", ")))
        .replace("__SORT_DESC__", &format!("c({})", sort_desc.join(", ")))
        .replace("__FILTERS__", &format!("list({})", filters.join(", ")))
        .replace("__OFFSET__", &ask.offset.to_string())
        .replace("__LIMIT__", &ask.limit.to_string())
        .replace("__COL_OFFSET__", &ask.column_offset.to_string())
        .replace("__COL_LIMIT__", &ask.column_limit.to_string())
        .replace(
            "__COLUMNS__",
            &ask.columns.map_or_else(
                || "NULL".into(),
                |cols| {
                    format!(
                        "as.integer(c({}))",
                        cols.iter()
                            .map(|c| (u64::from(*c) + 1).to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                },
            ),
        )
        .replace("__HEADERS__", if ask.headers { "TRUE" } else { "FALSE" })
        .replace("__FILE__", &literal(ask.file))
        .replace("__SEARCH__", &literal(ask.search))
}

fn python_code(ask: &Ask) -> String {
    let sort: Vec<String> = ask
        .sort
        .iter()
        .map(|s| {
            format!(
                "({}, {})",
                s.column,
                if s.descending { "True" } else { "False" }
            )
        })
        .collect();
    let filters: Vec<String> = ask
        .filters
        .iter()
        .map(|f| {
            format!(
                "({}, {}, {})",
                f.column,
                literal(&f.op),
                python_strings(&f.values)
            )
        })
        .collect();
    PYTHON
        .replace("__WALK__", PYTHON_WALK)
        .replace("__LABEL_MODE__", &literal(ask.mode.labels()))
        .replace("__MAX_COPY_CELLS__", &MAX_COPY_CELLS.to_string())
        .replace("__MAX_COPY_BYTES__", &copy::MAX_COPY_BYTES.to_string())
        .replace("__PATH__", &python_strings(ask.path))
        .replace("__MODE__", &literal(ask.mode.name()))
        .replace("__SORT__", &format!("[{}]", sort.join(", ")))
        .replace("__FILTERS__", &format!("[{}]", filters.join(", ")))
        .replace("__OFFSET__", &ask.offset.to_string())
        .replace("__LIMIT__", &ask.limit.to_string())
        .replace("__COL_OFFSET__", &ask.column_offset.to_string())
        .replace("__COL_LIMIT__", &ask.column_limit.to_string())
        .replace(
            "__COLUMNS__",
            &ask.columns.map_or_else(
                || "None".into(),
                |cols| serde_json::to_string(cols).expect("column indices serialize"),
            ),
        )
        .replace("__HEADERS__", if ask.headers { "True" } else { "False" })
        .replace("__FILE__", &literal(ask.file))
        .replace("__SEARCH__", &literal(ask.search))
}

/// A JSON string is also an R string literal and a Python one.
pub(crate) fn literal(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn r_strings(items: &[String]) -> String {
    let items: Vec<String> = items.iter().map(|s| literal(s)).collect();
    format!("as.character(c({}))", items.join(", "))
}

fn python_strings(items: &[String]) -> String {
    let items: Vec<String> = items.iter().map(|s| literal(s)).collect();
    format!("[{}]", items.join(", "))
}

/// What the code printed for [`Mode::Rows`].
#[derive(Debug, Default, PartialEq)]
pub struct Rows {
    pub total: u64,
    pub rows: u64,
    pub width: u64,
    pub code: String,
    pub matrix: bool,
    pub columns: Vec<TableColumn>,
    /// The kinds of the columns the cells are of.
    pub kinds: Vec<String>,
    pub labels: Vec<String>,
    pub named_rows: bool,
    pub values: Vec<Vec<Value>>,
}

/// What the code printed for [`Mode::Summary`]: rows that pass, and each
/// column's summary.
#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub rows: u64,
    pub columns: Vec<ColumnSummary>,
}

pub fn parse_rows(stdout: &str) -> Rows {
    let mut parsed = Rows::default();
    for line in stdout.lines() {
        let mut fields = line.split('\t');
        match fields.next() {
            Some("SANDHILL_TABLE") => {
                parsed.total = number(fields.next());
                parsed.rows = number(fields.next());
                parsed.width = number(fields.next());
                parsed.code = unescape(fields.next().unwrap_or(""));
                parsed.matrix = fields.next() == Some("1");
                parsed.named_rows = fields.next() == Some("1");
            }
            Some("SANDHILL_COL") => parsed.columns.push(TableColumn {
                name: unescape(fields.next().unwrap_or("")),
                kind: fields.next().unwrap_or("other").to_string(),
                kind_detail: fields.next().unwrap_or("").to_string(),
            }),
            Some("SANDHILL_KINDS") => parsed.kinds = fields.map(str::to_string).collect(),
            Some("SANDHILL_ROW") => {
                parsed.labels.push(unescape(fields.next().unwrap_or("")));
                let row = fields
                    .enumerate()
                    .map(|(i, text)| {
                        let kind = parsed.kinds.get(i).map_or("other", String::as_str);
                        cell(text, kind)
                    })
                    .collect();
                parsed.values.push(row);
            }
            _ => {}
        }
    }
    parsed
}

pub fn parse_summary(stdout: &str) -> Summary {
    let mut parsed = Summary::default();
    for line in stdout.lines() {
        let mut fields = line.split('\t');
        match fields.next() {
            Some("SANDHILL_TABLE") => {
                fields.next();
                parsed.rows = number(fields.next());
            }
            Some("SANDHILL_SUM") => {
                let column = number(fields.next()) as u32;
                let missing = number(fields.next());
                let distinct = fields.next().and_then(|d| d.trim().parse().ok());
                let mut stat = || {
                    fields
                        .next()
                        .and_then(|s| s.trim().parse::<f64>().ok())
                        .filter(|x| x.is_finite())
                };
                let (min, max, mean, median) = (stat(), stat(), stat(), stat());
                let histogram = fields
                    .next()
                    .unwrap_or("")
                    .split(',')
                    .filter_map(|n| n.trim().parse().ok())
                    .collect();
                parsed.columns.push(ColumnSummary {
                    column,
                    missing,
                    distinct,
                    min,
                    max,
                    mean,
                    median,
                    histogram,
                    top: Vec::new(),
                    levels: Vec::new(),
                });
            }
            Some("SANDHILL_LEVELS") => {
                let column = number(fields.next()) as u32;
                if let Some(summary) = parsed.columns.iter_mut().rfind(|c| c.column == column) {
                    summary.levels = fields.map(unescape).collect();
                }
            }
            Some("SANDHILL_TOP") => {
                let column = number(fields.next()) as u32;
                let count = number(fields.next());
                let value = unescape(fields.next().unwrap_or(""));
                if let Some(summary) = parsed.columns.iter_mut().rfind(|c| c.column == column) {
                    summary.top.push(ValueCount { value, count });
                }
            }
            _ => {}
        }
    }
    parsed
}

/// How many rows an export wrote, if it got that far.
pub fn parse_written(stdout: &str) -> Option<u64> {
    stdout
        .lines()
        .find_map(|line| line.strip_prefix("SANDHILL_WROTE\t"))
        .and_then(|n| n.trim().parse().ok())
}

fn number(field: Option<&str>) -> u64 {
    field
        .and_then(|n| n.trim().parse::<f64>().ok())
        .filter(|n| n.is_finite() && *n >= 0.0)
        .map_or(0, |n| n as u64)
}

/// A cell as JSON: null where missing, a number in a number column when it
/// is one (not Inf or NaN), otherwise its text.
fn cell(text: &str, kind: &str) -> Value {
    if text == "\\N" {
        return Value::Null;
    }
    let text = unescape(text);
    if kind == "number" {
        let number = text.trim();
        // R and pandas can send integer cells as decimal text. Keep all
        // their digits before trying the floating-point representation.
        if let Ok(n) = number.parse::<i64>() {
            return Value::from(n);
        }
        if let Ok(n) = number.parse::<u64>() {
            return Value::from(n);
        }
        if let Ok(n) = number.parse::<f64>()
            && n.is_finite()
        {
            if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
                return Value::from(n as i64);
            }
            return Value::from(n);
        }
    }
    Value::String(text)
}

/// Undoes the kernel's escaping of backslashes, tabs and line ends.
pub(crate) fn unescape(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;

    proptest! {
        #[test]
        fn numeric_table_cells_keep_whole_numbers_exact(signed in any::<i64>(), unsigned in any::<u64>()) {
            for text in [signed.to_string(), unsigned.to_string()] {
                prop_assert_eq!(cell(&text, "number").to_string(), text);
            }
        }

        /// Every decimal R or Python writes reaches the table with exactly
        /// its value, after the trip to the app as JSON (9c190cc3): in the
        /// shortest form that reads back (Python's), in scientific form
        /// (R's `1.27e-24`), and with 17 significant digits.
        #[test]
        fn numeric_table_cells_keep_every_decimal_exact(
            x in any::<f64>().prop_filter("a finite number", |x| x.is_finite()),
        ) {
            for text in [format!("{x}"), format!("{x:e}"), format!("{x:.16e}")] {
                let value = cell(&text, "number");
                prop_assert_eq!(value.as_f64(), Some(x), "{} read as {}", text, value);
                let sent = serde_json::to_string(&value).unwrap();
                let read: serde_json::Value = serde_json::from_str(&sent).unwrap();
                prop_assert_eq!(read.as_f64(), Some(x), "{} sent as {}", text, sent);
            }
        }
    }

    #[test]
    fn table_rows_keep_large_integers_at_and_above_the_float_boundary() {
        let stdout = concat!(
            "SANDHILL_COL\tTP53\tnumber\tint64\n",
            "SANDHILL_KINDS\tnumber\n",
            "SANDHILL_ROW\tGAPDH\t9007199254740992\n",
            "SANDHILL_ROW\tACTB\t9007199254740993\n",
        );
        let parsed = parse_rows(stdout);
        assert_eq!(
            parsed.values,
            [
                vec![json!(9_007_199_254_740_992_u64)],
                vec![json!(9_007_199_254_740_993_u64)],
            ]
        );
    }

    #[test]
    fn parses_rows_with_numbers_text_and_missing_cells() {
        let out = "noise\nSANDHILL_TABLE\t2638\t618\t7\tseu@meta.data\t0\n\
                   SANDHILL_COL\tnCount_RNA\tnumber\tdbl\n\
                   SANDHILL_COL\tcell type\tcategory\tfct\n\
                   SANDHILL_COL\tnote\ttext\tchr\n\
                   SANDHILL_KINDS\tnumber\tcategory\ttext\n\
                   SANDHILL_ROW\tAAAC-1\t2197\tCD14+ Mono\ta\\tb\\\\c\n\
                   SANDHILL_ROW\tAAAG-1\t0.25\t\\N\tInf\n";
        let rows = parse_rows(out);
        assert_eq!((rows.total, rows.rows, rows.width), (2638, 618, 7));
        assert_eq!(rows.code, "seu@meta.data");
        assert!(!rows.matrix);
        assert_eq!(rows.columns[1].name, "cell type");
        assert_eq!(rows.columns[1].kind_detail, "fct");
        assert_eq!(rows.labels, vec!["AAAC-1", "AAAG-1"]);
        assert_eq!(
            rows.values[0],
            vec![json!(2197), json!("CD14+ Mono"), json!("a\tb\\c")]
        );
        assert_eq!(rows.values[1], vec![json!(0.25), Value::Null, json!("Inf")]);
    }

    #[test]
    fn parses_summaries_with_histograms_and_top_values() {
        let out = "SANDHILL_TABLE\t2638\t618\t3\n\
                   SANDHILL_SUM\t0\t2\t600\t548\t15818\t2366.5\t2197\t3,10,0,1\n\
                   SANDHILL_SUM\t1\t0\t2\t\t\t\t\t\n\
                   SANDHILL_TOP\t1\t400\tCD14+ Mono\n\
                   SANDHILL_TOP\t1\t218\tFCGR3A+ Mono\n\
                   SANDHILL_SUM\t2\t0\t\t\t\t\t\t\n";
        let summary = parse_summary(out);
        assert_eq!(summary.rows, 618);
        let numbers = &summary.columns[0];
        assert_eq!((numbers.missing, numbers.distinct), (2, Some(600)));
        assert_eq!(
            (numbers.min, numbers.max, numbers.median),
            (Some(548.0), Some(15818.0), Some(2197.0))
        );
        assert_eq!(numbers.histogram, vec![3, 10, 0, 1]);
        let category = &summary.columns[1];
        assert_eq!(category.min, None);
        assert!(category.histogram.is_empty());
        assert_eq!(
            category
                .top
                .iter()
                .map(|t| (t.value.as_str(), t.count))
                .collect::<Vec<_>>(),
            vec![("CD14+ Mono", 400), ("FCGR3A+ Mono", 218)]
        );
        assert_eq!(summary.columns[2].distinct, None);
        assert_eq!(parse_written("x\nSANDHILL_WROTE\t618\n"), Some(618));
    }

    #[test]
    fn asks_go_in_as_literals() {
        let path = vec!["seu".to_string(), "meta \"data\"".to_string()];
        let sort = vec![TableSort {
            column: 2,
            descending: true,
        }];
        let filters = vec![
            TableFilter {
                column: 0,
                op: "<".into(),
                values: vec!["5".into()],
            },
            TableFilter {
                column: 4,
                op: "missing".into(),
                values: vec![],
            },
        ];
        let ask = Ask {
            mode: Mode::Rows,
            path: &path,
            sort: &sort,
            filters: &filters,
            search: "",
            offset: 200,
            limit: 100,
            column_offset: 100,
            column_limit: 50,
            columns: None,
            headers: false,
            file: "",
        };
        let r = code("R", &ask).unwrap();
        assert!(r.contains(r#".path <- as.character(c("seu", "meta \"data\""))"#));
        assert!(r.contains(".sort_col <- c(3L)"));
        assert!(r.contains(".sort_desc <- c(TRUE)"));
        assert!(r.contains(r#".filters <- list(list(col = 1L, op = "<", values = as.character(c("5"))), list(col = 5L, op = "missing", values = as.character(c())))"#));
        assert!(r.contains(".offset <- 200") && r.contains(".limit <- 100"));
        assert!(r.contains(".col_offset <- 100") && r.contains(".col_limit <- 50"));
        assert!(r.contains(".headers <- FALSE"));
        assert!(r.contains(".find <- function(path)"));
        let py = code("python", &ask).unwrap();
        assert!(py.contains(r#"_sandhill_table(["seu", "meta \"data\""], "rows", [(2, True)], [(0, "<", ["5"]), (4, "missing", [])], 200, 100, 100, 50, False, "", None, "", "none")"#));
        assert!(py.contains("    def walk(path):"));
        assert!(code("julia", &ask).is_none());
    }

    fn search_ask(search: &str) -> Ask<'_> {
        Ask {
            mode: Mode::Rows,
            path: &[],
            sort: &[],
            filters: &[],
            search,
            offset: 0,
            limit: 1,
            column_offset: 0,
            column_limit: 1,
            columns: None,
            headers: false,
            file: "",
        }
    }

    #[test]
    fn r_search_escapes_literal_keywords_and_precedes_sorting() {
        let ask = search_ask("A\"\\\n[.]__FILE__");
        let code = code("r", &ask).unwrap();
        assert!(code.contains(r#".search <- "A\"\\\n[.]__FILE__""#));
        assert!(code.contains("grepl(.keyword, tolower(as.character(.v)), fixed = TRUE)"));
        assert!(code.contains("!is.na(.v) & grepl"));
        let search = code.find("if (nzchar(.search))").unwrap();
        let sort = code.find("if (length(.sort_col))").unwrap();
        let page = code.find(".page <-").unwrap();
        assert!(search < sort && sort < page);
    }

    #[test]
    fn python_search_escapes_literal_keywords_and_precedes_sorting() {
        let ask = search_ask("A\"\\\n[.]__FILE__");
        let code = code("python", &ask).unwrap();
        assert!(code.contains(r#", None, "A\"\\\n[.]__FILE__", "none")"#));
        assert!(
            code.contains(
                "s.notna() & s.astype(str).str.lower().str.contains(keyword, regex=False)"
            )
        );
        let search = code.find("    if search:").unwrap();
        let sort = code.find("    if sort:").unwrap();
        let page = code.find("        page = idx[").unwrap();
        assert!(search < sort && sort < page);
    }

    /// The kernel's escaping of a table cell, as R's `.esc` and Python's
    /// `esc` write it: backslashes first, then tabs and line ends.
    fn kernel_escape(text: &str) -> String {
        text.replace('\\', "\\\\")
            .replace('\t', "\\t")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
    }

    proptest! {
        /// Undoing the kernel's escaping of a table cell gives back the
        /// cell (`unescape`; `docs/design/property-tests-plan.md`, section
        /// 3.6), and the escaped cell holds no tab or line end to split a
        /// row on. The escaping above is pinned to the kernels' own lines.
        #[test]
        fn undoing_the_kernels_escaping_gives_back_the_cell(
            cell in "(TP53|\\\\|\\\\t|\t|\n|\r|\r\n|t|n|r|é|😀){0,8}",
        ) {
            let escaped = kernel_escape(&cell);
            prop_assert!(!escaped.contains(['\t', '\n', '\r']));
            prop_assert_eq!(unescape(&escaped), cell);
        }
    }

    #[test]
    fn the_kernels_escape_backslashes_first_then_tabs_and_line_ends() {
        let r = [
            "gsub(\"\\\\\", \"\\\\\\\\\"",
            "gsub(\"\\t\"",
            "gsub(\"\\n\"",
            "gsub(\"\\r\"",
        ];
        let at: Vec<usize> = r.iter().map(|line| R.find(line).expect(line)).collect();
        assert!(at.is_sorted(), "{at:?}");
        assert!(PYTHON.contains(
            r#"s.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n").replace("\r", "\\r")"#
        ));
    }
}
