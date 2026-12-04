  # Quote a whole character vector using base R, including JSON's escapes
  # for control characters and nulls for names that are absent.
  .quote <- function(x) {
    s <- enc2utf8(as.character(x))
    s <- gsub("\\", "\\\\", s, fixed = TRUE)
    s <- gsub('"', '\\"', s, fixed = TRUE)
    if (any(grepl("[[:cntrl:]]", s))) {
      for (i in seq_len(31L)) s <- gsub(intToUtf8(i), sprintf("\\u%04x", i), s, fixed = TRUE)
    }
    out <- paste0('"', s, '"')
    out[is.na(s)] <- "null"
    out
  }
  .array <- function(x) paste0("[", paste(x, collapse = ","), "]")
  .column_kind <- function(x) {
    if (!is.null(dim(x))) return(NULL)
    if (is.factor(x) || is.character(x) || is.logical(x)) return("category")
    if (is.numeric(x) && !is.complex(x) && !inherits(x, c("Date", "POSIXt", "difftime"))) return("number")
    NULL
  }
  .labels <- function(x) {
    if (is.factor(x)) x <- levels(x)
    unique(x[!is.na(x)])
  }
  .column_data <- function(x) if (inherits(x, "Rle")) as.vector(x) else x
  .sample <- function(n, limit) {
    if (n == 0L) return(integer())
    floor(seq.int(1, n, length.out = min(n, limit)))
  }

  .x <- .find(.path)$x
  .kind <- .map_kind(.x)
  if (is.null(.kind)) stop("the variable is neither a Seurat object nor a SingleCellExperiment")
  .cells <- ncol(.x)
  .too_large <- .cells > .max_cells
  if (.too_large && .mode != "describe") stop("this object has more than 10 million cells and is too large to map")

  # A Seurat reduction may cover only some of the object's cells.
  # Index by barcode so every payload follows the metadata's cell order.
  .positions <- function(m, rows, cols) {
    if (.kind == "seurat" && !identical(colnames(.x), rownames(m))) {
      rows <- match(colnames(.x)[rows], rownames(m))
    }
    as.matrix(m[rows, cols, drop = FALSE])
  }
  .metadata <- function() {
    if (.kind == "seurat") return(.x[[]])
    SummarizedExperiment::colData(.x)
  }
  if (.mode == "describe") {
    embeddings <- columns <- character()
    if (!.too_large) {
      embeddings <- vapply(.map_embeddings(.x, .kind), function(name) {
        m <- .map_embedding(.x, .kind, name)
        if (!.map_matrix(m)) return("")
        d <- dim(m)
        sample <- .positions(m, .sample(.cells, 32L), .sample(d[[2L]], 64L))
        bytes <- writeBin(as.double(sample), raw(), size = 8L, endian = "little")
        sprintf('{"name":%s,"components":%d,"fingerprint":{"cells":%d,"shape":[%d,%d],"sample_hash":"%s"}}',
          .quote(name), d[[2L]], .cells, d[[1L]], d[[2L]], paste(format(bytes), collapse = ""))
      }, "")
      meta <- .metadata()
      columns <- vapply(seq_len(ncol(meta)), function(i) {
        v <- .column_data(meta[[i]])
        k <- .column_kind(v)
        if (is.null(k)) return("")
        n <- if (k == "number") sum(is.finite(v)) else length(.labels(v))
        sprintf('{"name":%s,"kind":%s,"values":%d}', .quote(names(meta)[[i]]), .quote(k), n)
      }, "")
    }
    desc <- sprintf('{"kind":%s,"cells":%d,"too_large":%s,"has_genes":%s,"embeddings":%s,"columns":%s}',
      .quote(.kind), .cells, tolower(.too_large), tolower(length(rownames(.x)) > 0L),
      .array(embeddings[nzchar(embeddings)]), .array(columns[nzchar(columns)]))
    writeLines(desc, .file, useBytes = TRUE)
    cat("SANDHILL_CELLMAP\tdescribe\n")
  } else if (.mode == "points") {
    m <- .map_embedding(.x, .kind, .embedding)
    if (!.map_matrix(m) || max(.components) > ncol(m)) stop("these components are not available in the embedding")
    pos <- .positions(m, seq_len(.cells), .components)
    # Values beyond the round-to-nearest f32 range become infinities.
    missing <- rowSums(!is.finite(pos) | abs(pos) >= 2^128 - 2^103) > 0L
    pos[missing, ] <- NaN
    writeBin(as.double(t(pos)), .file, size = 4L, endian = "little")
    cat("SANDHILL_CELLMAP", .cells, sum(missing), "\n", sep = "\t")
  } else if (.mode == "column") {
    data <- .column_data(.metadata()[[.column]])
    k <- .column_kind(data)
    if (is.null(k) || length(data) != .cells) stop("this column cannot colour the map")
    if (k == "number") {
      data <- as.double(data)
      data[!is.finite(data)] <- NaN
      writeBin(data, .file, size = 8L, endian = "little")
    } else {
      labels <- .labels(data)
      codes <- match(data, labels, nomatch = 0L) - 1L
      con <- file(.file, "wb")
      on.exit(close(con))
      writeBin(codes, con, size = 4L, endian = "little")
      writeLines(.array(.quote(labels)), con, useBytes = TRUE)
    }
    cat("SANDHILL_CELLMAP", .cells, k, "\n", sep = "\t")
  } else {
    barcodes <- colnames(.x)
    if (is.null(barcodes)) barcodes <- rep(NA_character_, .cells)
    writeLines(.array(.quote(barcodes)), .file, useBytes = TRUE)
    cat("SANDHILL_CELLMAP", .cells, "\n", sep = "\t")
  }
