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
  # The answer's line. A count is written out: Seurat counts its cells in
  # doubles, and cat() says 100000 as 1e+05.
  .say <- function(...) {
    said <- vapply(list(...), function(x) if (is.numeric(x)) sprintf("%.0f", x) else x, "")
    cat("SANDHILL_CELLMAP", said, "\n", sep = "\t")
  }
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

  .found <- .find(.path)
  .x <- .found$x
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
  # The positions of two components as the map draws them, written to a
  # file; how many cells have none.
  .write_positions <- function(file, embedding, components) {
    m <- .map_embedding(.x, .kind, embedding)
    if (!.map_matrix(m) || max(components) > ncol(m)) stop("these components are not available in the embedding")
    pos <- .positions(m, seq_len(.cells), components)
    # Values beyond the round-to-nearest f32 range become infinities.
    missing <- rowSums(!is.finite(pos) | abs(pos) >= 2^128 - 2^103) > 0L
    pos[missing, ] <- NaN
    writeBin(as.double(t(pos)), file, size = 4L, endian = "little")
    sum(missing)
  }
  # Beside what was asked for, the positions as they are in the same
  # moment, for the map to compare with those it shows.
  .positions_too <- function(embedding = .embedding, components = .components) {
    if (!nzchar(embedding) || !(embedding %in% .map_embeddings(.x, .kind))) return()
    m <- .map_embedding(.x, .kind, embedding)
    if (.map_matrix(m) && max(components) <= ncol(m))
      .write_positions(paste0(.file, ".positions"), embedding, components)
  }

  # A Seurat assay's layers with values, by the name each shows under: a
  # layer split by sample (data.1, data.2) is one, under the name they share.
  .layers <- function(assay) {
    if (inherits(assay, "Assay")) {
      n <- Filter(function(s) {
        d <- dim(methods::slot(assay, s))
        all(d > 0L) && !(all(d == 1L) && is.na(methods::slot(assay, s)[1L, 1L]))
      }, c("counts", "data", "scale.data"))
    } else {
      n <- names(methods::slot(assay, "layers"))
    }
    base <- n
    for (b in c("counts", "data", "scale.data")) {
      if (!(b %in% n)) base[startsWith(n, paste0(b, "."))] <- b
    }
    # What FeaturePlot draws comes first.
    first <- intersect(c("data", "scale.data", "counts"), base)
    split(n, factor(base, levels = c(first, setdiff(base, first))))
  }
  .layer_genes <- function(assay, layer) {
    if (inherits(assay, "Assay")) return(rownames(methods::slot(assay, layer)))
    SeuratObject::Features(assay, layer = layer)
  }
  # The places with expression values, the one the object's own tool plots
  # from first: Seurat's default assay, or logcounts.
  .matrices <- function() {
    if (.kind != "seurat") {
      if (is.null(rownames(.x))) return(list())
      n <- SummarizedExperiment::assayNames(.x)
      n <- n[!is.na(n) & nzchar(n)]
      return(lapply(c(intersect("logcounts", n), setdiff(n, "logcounts")), function(name)
        list(kind = "assay", name = name)))
    }
    first <- SeuratObject::DefaultAssay(.x)
    assays <- c(first, setdiff(SeuratObject::Assays(.x), first))
    unlist(lapply(assays, function(a) lapply(names(.layers(.x[[a]])), function(l)
      list(kind = "seurat_layer", assay = a, layer = l))), recursive = FALSE)
  }
  .has_matrix <- function(m) any(vapply(.matrices(), identical, NA, m))
  .matrix_genes <- function(m) {
    if (m$kind == "assay") return(rownames(.x))
    assay <- .x[[m$assay]]
    n <- lapply(.layers(assay)[[m$layer]], .layer_genes, assay = assay)
    if (length(n) == 1L) return(n[[1L]])
    all <- rownames(assay)
    all[all %in% unlist(n)]
  }
  # One gene's row of a matrix: sparse, dense or kept on disk.
  .row <- function(m, j) as.double(as.matrix(m[j, , drop = FALSE]))
  # One gene's value in every cell, in the object's order of cells. A cell
  # that the assay, or a split layer without the gene, doesn't cover has none.
  .gene_values <- function(m, gene, nth) {
    if (m$kind == "assay") {
      return(.row(SummarizedExperiment::assay(.x, m$name, withDimnames = FALSE), which(rownames(.x) == gene)[[nth]]))
    }
    assay <- .x[[m$assay]]
    cells <- colnames(.x)
    out <- rep(NaN, .cells)
    # Seurat lets the first of the split layers have the last word.
    for (layer in rev(.layers(assay)[[m$layer]])) {
      genes <- .layer_genes(assay, layer)
      j <- which(genes == gene)
      if (!length(j)) next
      if (inherits(assay, "Assay")) {
        values <- methods::slot(assay, layer)
        there <- colnames(values)
      } else {
        values <- methods::slot(assay, "layers")[[layer]]
        there <- SeuratObject::Cells(assay, layer = layer)
        if (!identical(as.numeric(dim(values)), as.numeric(c(length(genes), length(there))))) {
          values <- SeuratObject::LayerData(assay, layer = layer, features = gene)
          there <- colnames(values)
          j <- 1L
        }
      }
      values <- .row(values, j[[1L]])
      if (identical(there, cells)) {
        out <- values
      } else {
        at <- match(there, cells)
        out[at[!is.na(at)]] <- values[!is.na(at)]
      }
    }
    out
  }
  # The genes' symbols, when their names are Ensembl IDs.
  .gene_symbols <- function(m, names) {
    if (2 * sum(grepl("^ENS[A-Z]*G[0-9]", names)) <= length(names)) return(NULL)
    about <- if (m$kind == "assay") SummarizedExperiment::rowData(.x) else .x[[m$assay]][[]]
    here <- if (m$kind == "assay") seq_along(names) else match(names, rownames(about))
    for (wanted in c("gene_symbols", "gene_symbol", "gene_name", "gene_names", "feature_name",
                     "symbol", "symbols", "gene_short_name", "hgnc_symbol")) {
      i <- which(tolower(names(about)) == wanted)
      if (!length(i)) next
      v <- .column_data(about[[i[[1L]]]])
      if (is.null(dim(v)) && (is.character(v) || is.factor(v))) return(as.character(v)[here])
    }
    NULL
  }
  if (.mode == "describe") {
    embeddings <- columns <- matrices <- character()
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
      matrices <- vapply(.matrices(), function(m) sprintf('{"matrix":{%s},"genes":%d}',
        paste(.quote(names(m)), .quote(unlist(m)), sep = ":", collapse = ","), length(.matrix_genes(m))), "")
    }
    desc <- sprintf('{"kind":%s,"cells":%d,"too_large":%s,"has_genes":%s,"embeddings":%s,"columns":%s,"matrices":%s}',
      .quote(.kind), .cells, tolower(.too_large), tolower(length(rownames(.x)) > 0L),
      .array(embeddings[nzchar(embeddings)]), .array(columns[nzchar(columns)]), .array(matrices))
    writeLines(desc, .file, useBytes = TRUE)
    cat("SANDHILL_CELLMAP\tdescribe\n")
  } else if (.mode == "points") {
    missing <- .write_positions(.file, .embedding, .components)
    if (!is.null(.beside)) .positions_too(.beside[[1L]], .beside[[2L]])
    .say(.cells, missing)
  } else if (.mode == "genes") {
    if (!.has_matrix(.matrix)) return(cat("SANDHILL_CELLMAP\tabsent\n"))
    names <- .matrix_genes(.matrix)
    symbols <- .gene_symbols(.matrix, names)
    writeLines(paste0('{"names":', .array(.quote(names)), ',"symbols":',
      if (is.null(symbols)) "null" else .array(.quote(symbols)), "}"), .file, useBytes = TRUE)
    .say(length(names))
  } else if (.mode == "gene") {
    found <- if (.has_matrix(.matrix)) sum(.matrix_genes(.matrix) == .column, na.rm = TRUE) else 0L
    if (found > 1L && .nth == 0L) return(.say("shared", found))
    if (found == 0L || .nth > found) return(cat("SANDHILL_CELLMAP\tabsent\n"))
    data <- .gene_values(.matrix, .column, max(.nth, 1L))
    data[!is.finite(data)] <- NaN
    writeBin(data, .file, size = 8L, endian = "little")
    .positions_too()
    .say(.cells, "number")
  } else if (.mode == "column") {
    if (!(.column %in% names(.metadata()))) return(cat("SANDHILL_CELLMAP\tabsent\n"))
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
    .positions_too()
    .say(.cells, k)
  } else {
    barcodes <- colnames(.x)
    if (is.null(barcodes)) barcodes <- rep(NA_character_, .cells)
    writeLines(.array(.quote(barcodes)), .file, useBytes = TRUE)
    if (nzchar(.embedding)) {
      .positions_too()
      own <- c("T", "F", "pi", "letters", "LETTERS", "month.abb", "month.name", "version", "R.version")
      have <- Filter(function(p) nzchar(system.file(package = p)),
        c("ggplot2", "ggrastr", "scattermore", "SeuratObject"))
      have <- vapply(have, function(p) as.character(utils::packageVersion(p)), "")
      keys <- if (.kind == "seurat") vapply(SeuratObject::Assays(.x), function(a) SeuratObject::Key(.x[[a]]), "")
      .fields <- function(x) {
        if (!length(x)) return("{}")
        paste0("{", paste(.quote(names(x)), .quote(x), sep = ":", collapse = ","), "}")
      }
      about <- list(variables = ls(globalenv(), all.names = TRUE), reserved = c(own, .path[[1L]]),
        columns = names(.metadata()), reserved_columns = if (.kind == "seurat") names(.x))
      writeLines(paste0('{"code":', .quote(.found$code), ',"folder":', .quote(getwd()),
        paste0(',"', names(about), '":', vapply(about, function(n) .array(.quote(n)), ""), collapse = ""),
        ',"packages":', .fields(have), ',"keys":', .fields(keys),
        "}"), paste0(.file, ".object"), useBytes = TRUE)
    }
    .say(.cells)
  }
