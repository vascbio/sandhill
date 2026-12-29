sandhill_quick <- local({
  fail <- function(message) stop(message, call. = FALSE)

  skip_figure <- function(message) stop(errorCondition(message, class = "sandhill_skip_figure"))

  # A figure with nothing to show because nothing passed the cutoffs: a
  # result, not a problem, so its step still finishes (Q1228, Q1231).
  nothing_changed <- function(message) {
    stop(errorCondition(message, class = c("sandhill_nothing_changed", "sandhill_skip_figure")))
  }

  need_packages <- function(packages) {
    missing <- packages[!vapply(packages, requireNamespace, logical(1), quietly = TRUE)]
    if (length(missing)) {
      stop(structure(list(message = paste0("Missing R packages: ", paste(missing, collapse = ", "), "."),
                          call = NULL, packages = missing),
                     class = c("sandhill_missing_packages", "error", "condition")))
    }
  }

  fix_names <- function(nms) {
    empty <- which(!nzchar(nms) | is.na(nms))
    if (length(empty)) {
      nms[empty] <- paste0("column_", empty)
      nms[empty[1L]] <- "id"
    }
    make.unique(nms)
  }

  text_patterns <- function(x) {
    x <- trimws(x)
    matches <- function(pattern, ignore.case = FALSE) grepl(pattern, x, perl = TRUE, ignore.case = ignore.case)
    human <- sum(matches("^ENSG[0-9]+(?:\\.[0-9]+)?$"))
    mouse <- sum(matches("^ENSMUSG[0-9]+(?:\\.[0-9]+)?$"))
    ensembl <- sum(matches("^ENS[A-Z]*G[0-9]+(?:\\.[0-9]+)?$"))
    month <- paste0("(?:Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|Jun(?:e)?|Jul(?:y)?|",
                    "Aug(?:ust)?|Sep(?:t(?:ember)?)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)")
    day <- "(?:0?[1-9]|[12][0-9]|3[01])"
    datelike <- sum(matches(paste0("^(?:", day, "-", month, "|", month, "-", day, ")$"), TRUE))
    serials <- sum(matches("^(?:[3-5][0-9]{4}|60000)$"))
    if (serials && sum(matches("^[+-]?(?:[0-9]+(?:\\.[0-9]*)?|\\.[0-9]+)(?:[eE][+-]?[0-9]+)?$")) < length(x) / 2) {
      datelike <- datelike + serials
    }
    ratio <- matches("^[0-9]+\\s*/\\s*[0-9]+$")
    gene <- "[A-Za-z0-9][A-Za-z0-9_.-]*"
    list(ensembl_human = human, ensembl_mouse = mouse, ensembl_other = ensembl - human - mouse,
         entrez = sum(matches("^[0-9]+$")), symbol = sum(matches("^[A-Za-z][A-Za-z0-9._-]*$")),
         go = sum(matches("^GO:[0-9]{7}$")),
         pathway = sum(matches("^(?:[a-z]{2,4}[0-9]{5}|R-[A-Z]{3}-[0-9]+|KEGG:[A-Za-z]*[0-9]+|REAC:R-[A-Z]{3}-[0-9]+|WP[0-9]+)$")),
         datelike = datelike,
         gene_lists = sum(!ratio & matches(paste0("^", gene, "(?:\\s*[/,;]\\s*", gene, ")+$"))),
         ratio = sum(ratio))
  }

  describe <- function(name, x) {
    kind <- if (inherits(x, c("Date", "POSIXt"))) "date" else if (is.numeric(x)) "number" else
      if (is.logical(x)) "logical" else "text"
    absent <- is.na(x)
    if (kind == "text") absent <- absent | !nzchar(x)
    present <- x[!absent]
    distinct <- unique(present)
    result <- list(name = name, kind = kind, missing = sum(absent), distinct = length(distinct),
                   examples = I(as.character(utils::head(distinct, 8L))))
    if (kind == "number") {
      finite <- present[is.finite(present)]
      result$whole <- all(finite == trunc(finite))
      if (length(finite)) {
        result$min <- min(finite)
        result$max <- max(finite)
      }
    }
    if (kind == "text") result$patterns <- text_patterns(present)
    result
  }

  table_extension <- function(file) tolower(tools::file_ext(sub("\\.gz$", "", file, ignore.case = TRUE)))

  table_input <- function(file, read) {
    if (!grepl("\\.gz$", file, ignore.case = TRUE)) return(read(file))
    input <- gzfile(file, open = "rt")
    on.exit(close(input))
    read(input)
  }

  table_separator <- function(file, extension, fallback = ",") {
    switch(extension, csv = ",", tsv = "\t", tab = "\t", {
      line <- table_input(file, function(input) readLines(input, n = 8L, warn = FALSE))
      line <- utils::head(line[nzchar(trimws(line))], 1L)
      count <- function(separator) nchar(line) - nchar(gsub(separator, "", line, fixed = TRUE))
      if (length(line) && count("\t") > count(",")) "\t"
      else if (length(line) && count(",") > 0) ","
      else fallback
    })
  }

  describe_table <- function(name, tab) {
    columns <- Map(describe, names(tab), tab)
    assign(name, tab, envir = .GlobalEnv)
    list(name = name, rows = nrow(tab), columns = unname(columns))
  }

  read_sample_counts <- function(file) {
    invalid <- function() fail(paste0(basename(file), " needs two columns: gene IDs and whole, nonnegative counts."))
    tab <- tryCatch({
      sep <- table_separator(file, table_extension(file), fallback = "")
      table_input(file, function(input) {
        utils::read.table(input, header = FALSE, sep = sep, quote = '"', comment.char = "",
                          na.strings = NULL, colClasses = "character", fill = FALSE)
      })
    }, error = function(e) invalid())
    if (ncol(tab) != 2L || !nrow(tab)) invalid()
    tab[] <- lapply(tab, trimws)
    tab[1L, 1L] <- sub("^\ufeff", "", tab[1L, 1L])
    header <- tolower(gsub("[ .-]+", "_", unlist(tab[1L, ])))
    count_names <- c("count", "counts", "reads", "raw_count", "raw_counts")
    gene_names <- c("gene", "gene_id", "geneid", "id", "symbol", "ensembl", "entrez")
    candidates <- c(which(header %in% count_names), 3L - which(header %in% gene_names))
    numbers <- lapply(tab, function(col) suppressWarnings(as.numeric(col)))
    valid <- lapply(numbers, function(x) is.finite(x) & x >= 0 & x == trunc(x))
    if (length(candidates)) {
      count <- candidates[1L]
      # A real gene can be called ID or SYMBOL in a headerless file.
      start <- if (valid[[count]][1L]) 1L else 2L
    } else {
      start <- 1L
      # When both columns contain numbers, the first holds the IDs.
      count <- if (all(valid[[1L]]) && all(is.na(numbers[[2L]]))) 1L else 2L
    }
    if (nrow(tab) < start) invalid()
    rows <- seq.int(start, nrow(tab))
    genes <- tab[[3L - count]][rows]
    if (!all(valid[[count]][rows]) || any(!nzchar(genes))) invalid()
    # HTSeq includes these counters below the gene rows.
    keep <- !genes %in% c("__no_feature", "__ambiguous", "__too_low_aQual",
                          "__not_aligned", "__alignment_not_unique")
    genes <- genes[keep]
    if (!length(genes)) invalid()
    if (anyDuplicated(genes)) fail(paste0(basename(file), " lists a gene ID more than once."))
    list(genes = genes, counts = numbers[[count]][rows][keep])
  }

  sample_names <- function(files) {
    stems <- sub("\\.(csv|tsv|txt|tab)(\\.gz)?$", "", basename(files), ignore.case = TRUE)
    tokens <- strsplit(stems, "[_. -]+")
    common <- function(last) {
      all(lengths(tokens) > 1L) &&
        length(unique(vapply(tokens, function(x) x[if (last) length(x) else 1L], ""))) == 1L
    }
    while (common(FALSE)) tokens <- lapply(tokens, function(x) x[-1L])
    while (common(TRUE)) tokens <- lapply(tokens, function(x) x[-length(x)])
    names <- vapply(tokens, paste, "", collapse = "_")
    names[!nzchar(names)] <- stems[!nzchar(names)]
    make.unique(c("gene", names), sep = "_")[-1L]
  }

  combine_counts <- function(request) {
    files <- unlist(request$files, use.names = FALSE)
    if (length(files) < 2L) fail("Choose at least two samples to combine.")
    samples <- lapply(files, read_sample_counts)
    genes <- Reduce(intersect, lapply(samples, `[[`, "genes"))
    if (!length(genes)) fail("The files have no gene IDs in common.")
    names <- sample_names(files)
    counts <- lapply(samples, function(s) s$counts[match(genes, s$genes)])
    tab <- as.data.frame(c(list(gene = genes), setNames(counts, names)), check.names = FALSE)
    file <- request[["file"]]
    if (is.null(file)) fail("Choose where to save the combined counts table.")
    output <- tempfile(tmpdir = dirname(file))
    on.exit(unlink(output))
    tryCatch({
      utils::write.csv(tab, output, row.names = FALSE)
      if (!file.rename(output, file)) stop("rename failed")
    }, error = function(e) fail("Could not save the combined counts table."))
    inputs <- Map(function(name, sample) list(sample = name, genes = length(sample$genes)),
                  names, samples, USE.NAMES = FALSE)
    list(table = describe_table(request$name, tab),
         facts = list(kept = length(genes), inputs = I(inputs)))
  }

  tximport_counts <- function(request) {
    need_packages("tximport")
    samples <- utils::read.delim(request$samples, colClasses = "character", check.names = FALSE)
    if (!nrow(samples)) fail("There are no completed samples to add up.")
    files <- stats::setNames(samples$quant, samples$sample)
    # Each transcript's id, gene id and gene name, from the annotation's
    # transcript rows: the first `key "value";` of each, "" without one.
    # R reads lines slowly (29 s for GENCODE's 11.5 million, 4.8 GB of
    # text) and then needed 20 s more to take the three values out of the
    # 670,670 rows it kept, so Perl, which every Mac and almost every Linux
    # has, reads the file when it can: 4 s. Without Perl, or with anything
    # unexpected in the file (a carriage return inside a row, a nul), R
    # reads every line as before, which gives the same table
    # (`docs/design/performance-plan.md`, phase 2).
    keys <- c("transcript_id", "gene_id", "gene_name")
    with_perl <- function(path) {
      # The same rule as `field` below, by plain searching (Perl's own
      # pattern matching took 9 s more): the key at the row's start, or
      # after a `;` or a tab and any spaces, then a value that isn't empty
      # and ends in `";`.
      program <- paste0(
        'my $path = shift; my @keys = map { "$_ \\"" } qw(', paste(keys, collapse = " "), ');',
        ' open(my $in, "-|", "gzip", "-dcf", "--", $path) or exit 2; binmode($in); binmode(STDOUT);',
        ' while (my $row = <$in>) { next if index($row, "\\ttranscript\\t") < 0; $row =~ s/\\r?\\n\\z//;',
        ' exit 3 if index($row, "\\r") >= 0;',
        ' for my $key (@keys) { my ($from, $value) = (0, "");',
        ' while ((my $at = index($row, $key, $from)) >= 0) { $from = $at + 1;',
        ' if ($at > 0) { my $before = $at - 1; $before-- while $before >= 0 && substr($row, $before, 1) eq " ";',
        ' next if $before < 0; my $mark = substr($row, $before, 1); next if $mark ne ";" && $mark ne "\\t"; }',
        ' my $start = $at + length($key); my $stop = index($row, "\\"", $start);',
        ' next if $stop <= $start || substr($row, $stop, 2) ne "\\";";',
        ' $value = substr($row, $start, $stop - $start); last; }',
        ' print $value, "\\n"; } }',
        ' close($in) or exit 4; print "end\\n";')
      input <- pipe(paste("perl -e", shQuote(program), shQuote(path)), open = "rb")
      open <- TRUE
      on.exit(if (open) close(input), add = TRUE)
      pieces <- list()
      repeat {
        piece <- readBin(input, "raw", 64e6)
        if (!length(piece)) break
        pieces[[length(pieces) + 1L]] <- piece
      }
      open <- FALSE
      status <- close(input)
      if (!is.null(status) && !identical(as.integer(status), 0L)) stop("perl stopped")
      values <- strsplit(rawToChar(do.call(c, pieces)), "\n", fixed = TRUE)[[1L]]
      n <- length(values)
      # The last line says the whole file was read.
      if (n < 4L || values[n] != "end" || (n - 1L) %% 3L) stop("not the whole table")
      values <- matrix(values[-n], ncol = 3L, byrow = TRUE)
      data.frame(transcript = values[, 1L], gene_id = values[, 2L], gene_name = values[, 3L],
                 stringsAsFactors = FALSE)
    }
    with_r <- function(path) {
      # gzfile also reads an uncompressed annotation.
      input <- gzfile(path, open = "rt")
      on.exit(close(input), add = TRUE)
      field <- function(rows, key) {
        found <- regexpr(paste0('(?:^|[;\\t] *)', key, ' "([^"]+)";'), rows, perl = TRUE)
        start <- attr(found, "capture.start")[, 1L]
        value <- substring(rows, start, start + attr(found, "capture.length")[, 1L] - 1L)
        value[found < 0L] <- ""
        value
      }
      chunks <- list()
      repeat {
        rows <- readLines(input, n = 30000L)
        if (!length(rows)) break
        rows <- grep("\ttranscript\t", rows, fixed = TRUE, value = TRUE)
        if (length(rows)) {
          chunks[[length(chunks) + 1L]] <- data.frame(
            transcript = field(rows, keys[1L]), gene_id = field(rows, keys[2L]),
            gene_name = field(rows, keys[3L]), stringsAsFactors = FALSE
          )
        }
      }
      do.call(rbind, chunks)
    }
    annotation <- if (isTRUE(request$plain_reader)) NULL else
      tryCatch(suppressWarnings(with_perl(request$annotation)), error = function(e) NULL)
    reader <- if (is.null(annotation)) "r" else "perl"
    if (is.null(annotation)) annotation <- with_r(request$annotation)
    if (is.null(annotation) || any(!nzchar(annotation$transcript) | !nzchar(annotation$gene_id))) {
      fail("The reference annotation is missing transcript or gene identifiers.")
    }
    # tximport makes the transcript column a factor, and sorting 670,670
    # names by the language's rules took 4 s; it only looks transcripts up
    # in it, so a factor in the file's own order gives the same table.
    tx2gene <- data.frame(transcript = factor(annotation$transcript, levels = unique(annotation$transcript)),
                          gene_id = annotation$gene_id, stringsAsFactors = FALSE)
    imported <- tximport::tximport(files, type = "salmon",
      tx2gene = tx2gene,
      countsFromAbundance = "lengthScaledTPM", ignoreAfterBar = TRUE, dropInfReps = TRUE)
    ids <- rownames(imported$counts)
    symbols <- gene_display(ids, annotation$gene_name[match(ids, annotation$gene_id)])$labels
    output <- function(values, name) {
      tab <- data.frame(gene_id = ids, gene_name = symbols, values, check.names = FALSE)
      file <- file.path(request$directory, name)
      temporary <- tempfile(".tximport-", tmpdir = request$directory)
      on.exit(unlink(temporary), add = TRUE)
      utils::write.table(tab, temporary, sep = "\t", quote = FALSE, row.names = FALSE)
      if (!file.rename(temporary, file)) fail(paste("Could not save", name))
    }
    output(imported$abundance, "gene_tpm.tsv")
    output(imported$length, "gene_lengths.tsv")
    output(round(imported$counts), "gene_counts.tsv")
    # Which reader read the annotation, for the test that holds the two
    # to the same table.
    list(reader = reader)
  }

  load_table <- function(request) {
    file <- request$file
    extension <- table_extension(file)
    if (extension %in% c("xlsx", "xls")) {
      need_packages("readxl")
      tab <- tryCatch(readxl::read_excel(file, sheet = request$sheet, .name_repair = "minimal"),
                      error = function(e) fail("Could not read the selected sheet."))
      tab <- as.data.frame(tab, check.names = FALSE, stringsAsFactors = FALSE)
    } else {
      tab <- tryCatch({
        sep <- table_separator(file, extension)
        table <- table_input(file, function(input) {
          utils::read.table(input, header = TRUE, sep = sep, quote = '"', comment.char = "",
                            na.strings = c("NA", ""), row.names = NULL, check.names = FALSE,
                            stringsAsFactors = FALSE)
        })
        # read.table uses this name for an extra leading field when the header is short.
        if (identical(names(table)[1L], "row.names")) {
          header <- table_input(file, function(input) {
            scan(input, what = character(), sep = sep, quote = '"', comment.char = "",
                 nlines = 1L, quiet = TRUE)
          })
          if (length(header) < ncol(table)) names(table)[1L] <- ""
        }
        table
      }, error = function(e) fail("Could not read the table. Check that the file has a header and one value per column."))
    }
    names(tab) <- fix_names(names(tab))
    list(table = describe_table(request$name, normalise_gene_names(tab)))
  }

  load_geo_counts <- function(request) {
    read_tsv <- function(file, classes, quote = "", na = "NA") {
      table_input(file, function(input) {
        utils::read.delim(input, check.names = FALSE, quote = quote, comment.char = "",
                          colClasses = classes, na.strings = na, stringsAsFactors = FALSE)
      })
    }
    fields <- table_input(request$file, function(input) {
      scan(input, what = character(), sep = "\t", quote = '"', nlines = 1L, quiet = TRUE)
    })
    if (!length(fields)) fail("The GEO counts table has no header.")
    # Ready NCBI counts use GeneID. The authors' normalized table uses a
    # header describing its identifiers and can supply gene_symbol itself.
    gene <- fields[1L]
    ids <- switch(gene, GeneID = "entrez", EnsemblID = "ensembl", Symbol = "symbol",
                  fail("The GEO counts table has no recognised gene ID column."))
    symbol <- "gene_symbol"
    inline <- symbol %in% fields
    classes <- ifelse(fields %in% c(gene, symbol), "character", NA_character_)
    tab <- read_tsv(request$file, classes, quote = '"',
                    na = if (gene == "GeneID" && !inline) "NA" else NULL)
    facts <- list()
    if (inline) {
      tab <- first_column(tab, symbol, tab[[symbol]])
      facts <- list(column = symbol)
    } else if (!is.null(request$annotation)) {
      fields <- c("GeneID", "Symbol")
      annotation <- table_input(request$annotation, function(input) {
        header <- strsplit(readLines(input, n = 1L), "\t", fixed = TRUE)[[1L]]
        if (!all(fields %in% header)) fail("The GEO gene annotation has no GeneID or Symbol column.")
        setNames(ifelse(header %in% fields, "character", "NULL"), header)
      })
      genes <- read_tsv(request$annotation, annotation)
      tab <- first_column(tab, symbol, genes$Symbol[match(tab$GeneID, genes$GeneID)])
      facts <- list(column = symbol)
    } else if (!is.null(request$fallback_organism) && ids != "symbol") {
      org <- symbols_org(request$fallback_organism)
      if (all(vapply(c("AnnotationDbi", org), requireNamespace, logical(1), quietly = TRUE))) {
        assign(request$name, tab, envir = .GlobalEnv)
        facts <- add_symbols(list(organism = request$fallback_organism, ids = ids,
                                  table = request$name, column = gene, output = symbol))$facts
        tab <- get_table(request$name)
      }
    }
    if (symbol %in% names(tab) && ids != "symbol") tab[[symbol]] <- gene_display(tab[[gene]], tab[[symbol]])$labels
    list(table = describe_table(request$name, tab), facts = facts)
  }

  get_table <- function(name) {
    tab <- get0(name, envir = .GlobalEnv, inherits = FALSE)
    if (!is.data.frame(tab)) fail(paste0("Could not find the table '", name, "'."))
    tab
  }

  column <- function(tab, name, purpose, optional = FALSE, numeric = FALSE) {
    if (is.null(name) && optional) return(NULL)
    if (is.null(name)) fail(paste0("Choose a column for ", purpose, "."))
    if (!name %in% names(tab)) fail(paste0("The table has no column named '", name, "'."))
    x <- tab[[name]]
    if (numeric && !is.numeric(x)) fail(paste0("The column '", name, "' must contain numbers."))
    x
  }

  gene_id_without_version <- function(id) {
    sub("\\.[0-9]+(?=(_PAR_Y)?$)", "", id, perl = TRUE)
  }

  ensembl_gene_id <- function(id) grepl("^ENS[A-Z]*G[0-9]+(_PAR_Y)?$", gene_id_without_version(id))

  named_gene <- function(ids, names) {
    !is.na(names) & nzchar(names) & names != "NA" &
      (is.na(ids) | gene_id_without_version(names) != gene_id_without_version(ids))
  }

  gene_display <- function(ids, names) {
    ids <- trimws(as.character(ids))
    names <- trimws(as.character(names))
    use <- named_gene(ids, names)
    list(named = use, labels = ifelse(use, names, gene_id_without_version(ids)))
  }

  # Read old result files with the same names as newly written tables.
  # Leave the versioned ID intact for joins, export and lookup by ID.
  normalise_gene_names <- function(tab) {
    for (pair in list(c("gene_id", "gene_name"), c("nearest_gene_id", "nearest_gene"))) {
      if (!pair[1L] %in% names(tab)) next
      ids <- tab[[pair[1L]]]
      if (!pair[2L] %in% names(tab) &&
          (!identical(pair[1L], "gene_id") || !any(ensembl_gene_id(ids)) || "gene_symbol" %in% names(tab))) next
      names <- if (pair[2L] %in% names(tab)) tab[[pair[2L]]] else rep(NA_character_, nrow(tab))
      tab[[pair[2L]]] <- gene_display(ids, names)$labels
    }
    tab
  }

  # Find a symbol or an ID, including a versionless Ensembl ID.
  find_gene <- function(name, labels, genes) {
    row <- match(name, labels)
    if (is.na(row)) row <- match(name, genes)
    if (is.na(row)) row <- match(tolower(name), tolower(labels))
    if (is.na(row)) row <- match(tolower(name), tolower(genes))
    if (is.na(row) && ensembl_gene_id(name))
      row <- match(tolower(gene_id_without_version(name)), tolower(gene_id_without_version(genes)))
    row
  }

  gene_label_info <- function(tab, s, rows) {
    id_col <- s[["gene"]]
    ids <- column(tab, id_col, "gene names", optional = TRUE)
    ids <- if (is.null(ids)) rep(NA_character_, length(rows)) else trimws(as.character(ids[rows]))
    symbol_col <- s[["label"]]
    if (isTRUE(s$regions)) {
      if ("nearest_gene_id" %in% names(tab)) ids <- as.character(tab$nearest_gene_id[rows])
      if (is.null(symbol_col) && "nearest_gene" %in% names(tab)) symbol_col <- "nearest_gene"
    } else if (is.null(symbol_col) && identical(id_col, "gene_id") && "gene_name" %in% names(tab)) {
      symbol_col <- "gene_name"
    }
    symbols <- column(tab, symbol_col, "gene symbols", optional = TRUE)
    if (is.null(symbols)) {
      # Some input tables have only a symbol column, with no separate ID.
      id_only <- isTRUE(s$regions) | ensembl_gene_id(ids) | grepl("^[0-9]+$", ids) |
        tolower(if (is.null(id_col)) "" else id_col) %in% c("gene_id", "geneid", "ensembl", "entrez", "entrezid")
      out <- gene_display(ids, ifelse(id_only, NA_character_, ids))
      out$named <- !id_only & !is.na(ids) & nzchar(ids) & ids != "NA"
    } else {
      out <- gene_display(ids, symbols[rows])
      # A region may have a nearest-gene name but no nearest-gene ID.
      out$named <- out$named & !ensembl_gene_id(out$labels)
    }
    absent <- is.na(out$labels) | !nzchar(out$labels)
    out$labels[absent] <- as.character(rows[absent])
    out
  }

  gene_labels <- function(tab, s, rows) gene_label_info(tab, s, rows)$labels

  only_named_genes <- function(s) {
    !identical(as.logical(unlist(figure_value(s, "only_named_genes")))[1L], FALSE)
  }

  # A region heatmap with no gene annotation can still label regions by ID.
  named_heatmap_rows <- function(tab, s, rows) {
    if (!only_named_genes(s) ||
        (isTRUE(s$regions) && is.null(s[["label"]]) && !"nearest_gene" %in% names(tab))) return(rows)
    rows[gene_label_info(tab, s, rows)$named]
  }

  # Each ID's gene symbols from the organism's Bioconductor package, IDs
  # with none left out: Ensembl IDs without their version ending, or
  # Entrez IDs.
  id_symbols <- function(org, keytype, ids) {
    db <- getExportedValue(org, org)
    wanted <- unique(ids[!is.na(ids) & nzchar(ids)])
    known <- intersect(wanted, AnnotationDbi::keys(db, keytype = keytype))
    found <- if (length(known)) {
      suppressMessages(AnnotationDbi::mapIds(db, keys = known, column = "SYMBOL", keytype = keytype,
                                             multiVals = "list"))
    } else list()
    Filter(function(x) length(x) && !all(is.na(x)), found)
  }

  # The first symbol of each of `ids`, NA when it has none.
  first_symbols <- function(found, ids) {
    first <- vapply(found, function(x) as.character(x[!is.na(x)][1L]), character(1))
    unname(first[ids])
  }

  symbols_org <- function(organism) {
    switch(organism, human = "org.Hs.eg.db", mouse = "org.Mm.eg.db",
           fail("Gene symbols are available for human and mouse."))
  }

  first_column <- function(tab, name, values) {
    tab[[name]] <- values
    tab[c(name, names(tab)[names(tab) != name])]
  }

  # Adds the gene symbols for an Ensembl or Entrez ID column, from the
  # organism's Bioconductor package, as the first column.
  add_symbols <- function(request) {
    org <- symbols_org(request$organism)
    need_packages(c("AnnotationDbi", org))
    keytype <- switch(request$ids, ensembl = "ENSEMBL", entrez = "ENTREZID",
                      fail("Gene symbols come from Ensembl or Entrez IDs."))
    tab <- get_table(request$table)
    written <- as.character(column(tab, request$column, "gene IDs"))
    ids <- trimws(written)
    if (keytype == "ENSEMBL") ids <- sub("\\.[0-9]+$", "", ids)
    found <- id_symbols(org, keytype, ids)
    symbol <- first_symbols(found, ids)
    mapped <- sum(!is.na(symbol))
    # Keep the original ID column. The displayed fallback loses its version.
    symbol <- gene_display(written, symbol)$labels
    out <- request$output
    if (is.null(out)) {
      out <- "gene_symbol"
      n <- 1L
      while (out %in% names(tab)) {
        n <- n + 1L
        out <- paste0("gene_symbol_", n)
      }
    }
    assign(request$table, first_column(tab, out, symbol), envir = .GlobalEnv)
    list(facts = list(column = out, package = org, total = length(ids), mapped = mapped,
                      several = sum(lengths(found[names(found) %in% ids]) > 1L)))
  }

  strings <- function(x) vapply(x, identity, character(1))
  pair_side <- function(x, i) vapply(x, `[[`, character(1), i)

  sample_factors <- function(request) {
    tab <- get_table(request$table)
    key <- as.character(column(tab, request$key, "sample names"))
    present <- !is.na(key) & nzchar(key)
    if (anyDuplicated(key[present])) fail("The sample sheet lists the same sample more than once.")
    factors <- lapply(setdiff(names(tab), request$key), function(name) {
      value <- as.character(tab[[name]])
      keep <- present & !is.na(value) & nzchar(value)
      list(name = name, levels = I(unique(value[keep])),
           assignments = I(Map(function(k, v) I(c(k, v)), key[keep], value[keep], USE.NAMES = FALSE)))
    })
    list(factors = I(factors))
  }

  de_formula <- function(text, available) {
    expr <- tryCatch(str2lang(text), error = function(e) NULL)
    if (!is.call(expr) || length(expr) != 2L || !identical(expr[[1L]], as.name("~"))) {
      fail("Start the design with ~, followed by the sample factors to include.")
    }
    # Check the parsed tree before any part is handed to model.matrix.
    check <- function(x) {
      if (is.symbol(x)) {
        if (!as.character(x) %in% available) fail(paste0("There is no sample factor named '", x, "'."))
      } else if (is.call(x)) {
        op <- x[[1L]]
        if (!is.symbol(op) || !as.character(op) %in% c("+", "-", "*", ":", "/", "(", "^")) {
          fail("Use only sample factors and formula operators such as +, * and :.")
        }
        if (identical(op, as.name("^"))) {
          if (length(x) != 3L || !is.numeric(x[[3L]]) || !x[[3L]] %in% 1:4) {
            fail("Use a whole-number interaction order from 1 to 4 after ^.")
          }
          check(x[[2L]])
        } else for (part in as.list(x)[-1L]) check(part)
      } else if (!is.numeric(x) || !x %in% 0:1) {
        fail("Use only sample factors, 0 or 1, and formula operators in the design.")
      }
    }
    check(expr[[2L]])
    stats::as.formula(expr, env = baseenv())
  }

  de_factor <- function(factors, name, samples) {
    spec <- factors[[name]]
    if (is.null(spec)) fail(paste0("There is no sample factor named '", name, "'."))
    ids <- pair_side(spec$assignments, 1L)
    if (anyDuplicated(ids)) fail(paste0("A sample has more than one value for '", name, "'."))
    written <- pair_side(spec$assignments, 2L)[match(samples, ids)]
    values <- factor(written, levels = strings(spec$levels))
    if (anyNA(values)) fail(paste0("Give every sample a value for '", name, "'."))
    if (nlevels(values) < 2L) fail(paste0("The factor '", name, "' needs at least two levels."))
    empty <- which(table(values) == 0L)
    if (length(empty)) fail(paste0("The group '", levels(values)[empty[1L]], "' has no samples."))
    values
  }

  de_matrix <- function(formula, data) {
    used <- all.vars(formula)
    cats <- used[vapply(data[used], is.factor, logical(1))]
    coding <- setNames(rep("contr.treatment", length(cats)), cats)
    mat <- tryCatch(stats::model.matrix(formula, data, contrasts.arg = as.list(coding)),
                    error = function(e) fail("This formula does not describe a valid design. Check its terms and operators."))
    if (ncol(mat)) colnames(mat) <- make.unique(colnames(mat))
    mat
  }

  de_rank <- function(m) if (ncol(m)) qr(m)$rank else 0L
  de_terms <- function(formula) attr(stats::terms(formula), "term.labels")
  de_formula_text <- function(formula) paste(deparse(formula, width.cutoff = 500L), collapse = " ")

  de_model <- function(samples, design, batch, reduced = NULL) {
    if (length(samples) < 3L || anyDuplicated(samples)) fail("Choose at least three different samples.")
    names_ <- vapply(design$factors, `[[`, character(1), "name")
    if (any(!nzchar(names_) | names_ == ".") || anyDuplicated(names_)) fail("Give each sample factor a different name.")
    factors <- setNames(design$factors, names_)
    combined <- design$combined
    if (!is.null(combined) && (combined$name %in% names_ || identical(combined$first, combined$second))) {
      fail("Choose two different sample factors for the combined groups.")
    }
    formula <- de_formula(design$formula, c(names_, combined$name))
    reduced <- if (!is.null(reduced)) de_formula(reduced, c(names_, combined$name))
    used <- union(all.vars(formula), all.vars(reduced))
    batch_name <- batch$factor
    if (!is.null(batch_name) && batch_name %in% c(used, combined$first, combined$second)) {
      fail("Batch is already in the design. Choose a different batch factor, or use None.")
    }
    needed <- setdiff(c(used, batch_name, combined$first, combined$second), combined$name)
    data <- data.frame(row.names = samples)
    for (name in needed) data[[name]] <- de_factor(factors, name, samples)
    if (!is.null(combined)) {
      a <- data[[combined$first]]
      b <- data[[combined$second]]
      level_names <- as.vector(outer(levels(b), levels(a), function(b, a) paste(a, b, sep = "_")))
      if (anyDuplicated(level_names)) fail("Some combined groups have the same name. Rename their factor levels.")
      data[[combined$name]] <- droplevels(factor(paste(a, b, sep = "_"), levels = level_names))
      if (nlevels(data[[combined$name]]) < 2L) fail("The combined factor needs at least two groups.")
    }
    if (!is.null(design$numeric)) {
      name <- design$numeric
      if (!name %in% used) fail("Choose a numeric factor in the design.")
      numeric_levels <- suppressWarnings(as.numeric(levels(data[[name]])))
      if (any(!is.finite(numeric_levels)) || anyDuplicated(numeric_levels)) fail("A dose trend needs distinct numeric levels.")
      data[[name]] <- numeric_levels[as.integer(data[[name]])]
    }
    biology <- de_matrix(formula, data)
    if (!ncol(biology) || de_rank(biology) != ncol(biology)) {
      fail("Some groups are missing or some sample factors always go together. Choose a simpler design or factors whose groups overlap.")
    }
    batch_values <- if (!is.null(batch_name)) data[[batch_name]]
    combat <- batch$mode %in% c("combat_seq", "combat_ref")
    if (!is.null(batch_values)) {
      if (combat && any(table(batch_values) < 2L)) fail("ComBat needs at least two samples in each batch.")
      together <- cbind(biology, stats::model.matrix(~ batch_values)[, -1L, drop = FALSE])
      if (de_rank(together) < ncol(together)) {
        fail(paste0("The factor '", batch_name, "' and the groups in this design cannot be told apart. ",
                    "Check that the compared groups are not separated by batch."))
      }
      if (combat && nrow(together) <= ncol(together)) fail("There are not enough samples to estimate the batch and the design together.")
    }
    add <- function(f) {
      if (is.null(f) || !batch$mode %in% c("model", "pairs")) return(f)
      stats::as.formula(call("~", call("+", as.name(batch_name), f[[2L]])), env = baseenv())
    }
    full <- add(formula)
    null <- add(reduced)
    m <- de_matrix(full, data)
    if (de_rank(m) < ncol(m)) {
      fail("The batch and sample factors can't be separated in this design. Choose another batch factor or a simpler design.")
    }
    if (nrow(m) <= ncol(m)) fail("There are not enough samples left to estimate variation between samples.")
    r <- if (!is.null(null)) de_matrix(null, data)
    if (!is.null(r) && (!ncol(r) || de_rank(r) != ncol(r) || ncol(r) >= ncol(m) || de_rank(cbind(m, r)) != ncol(m))) {
      fail("The reduced formula must be a smaller part of the full design. Remove the terms you want to test.")
    }
    list(data = data, full = full, reduced = null, m = m, r = r,
         biology = biology, batch = batch_values, combined = combined)
  }

  de_replicates <- function(n, label) {
    if (n < 2L) fail(paste0("The group '", label, "' needs at least two samples."))
  }

  de_term_replicates <- function(data, term) {
    factors <- all.vars(str2lang(term))
    factors <- factors[vapply(data[factors], is.factor, logical(1))]
    if (!length(factors)) return(invisible(NULL))
    groups <- do.call(interaction, c(unname(as.list(data[factors])), list(drop = FALSE, sep = " / ")))
    sizes <- table(groups)
    for (group in names(sizes)[sizes < 2L]) de_replicates(sizes[[group]], group)
  }

  de_contrast <- function(model, contrast) {
    data <- model$data
    m <- model$m
    references <- data[rep(1L, 4L), , drop = FALSE]
    for (name in names(data)) {
      references[[name]][] <- if (is.factor(data[[name]])) levels(data[[name]])[1L] else min(data[[name]])
    }
    terms <- de_terms(model$full)
    row_at <- function(row, factor, level) {
      if (!level %in% levels(data[[factor]])) {
        fail(paste0("There are no samples in the group '", level,
                    "' for this comparison. Choose groups with samples or a different design."))
      }
      references[[factor]][row] <<- level
    }
    check_cells <- function(row, factors) {
      values <- vapply(factors, function(f) as.character(references[[f]][row]), character(1))
      selected <- rep(TRUE, nrow(data))
      for (i in seq_along(factors)) selected <- selected & data[[factors[i]]] == values[i]
      de_replicates(sum(selected), paste(values, collapse = " / "))
    }
    if (contrast$kind == "coefficient") {
      at <- match(contrast$name, colnames(m))
      if (is.na(at)) fail(paste0("There is no coefficient named '", contrast$name, "'. List coefficients from this formula first."))
      term <- attr(m, "assign")[at]
      if (!term) fail("Choose a coefficient other than the intercept.")
      de_term_replicates(data, terms[term])
      effect <- rep(0, ncol(m))
      effect[at] <- 1
    } else if (contrast$kind == "levels") {
      factor <- contrast$factor
      if (!factor %in% all.vars(model$full)) fail(paste0("The design does not use the factor '", factor, "'."))
      row_at(1L, factor, contrast$higher)
      row_at(2L, factor, contrast$lower)
      for (pair in contrast$at) row_at(1:2, pair[[1L]], pair[[2L]])
      scopes <- lapply(terms, function(term) all.vars(str2lang(term)))
      scopes <- unique(unlist(scopes[lengths(scopes) > 1L & vapply(scopes, function(x) factor %in% x, logical(1))]))
      cats <- scopes[vapply(data[scopes], is.factor, logical(1))]
      groups <- unique(c(factor, cats, pair_side(contrast$at, 1L)))
      check_cells(1L, groups)
      check_cells(2L, groups)
      rows <- de_matrix(model$full, references[1:2, , drop = FALSE])
      effect <- rows[1L, ] - rows[2L, ]
    } else if (contrast$kind == "interaction") {
      a <- contrast$first
      b <- contrast$second
      row_at(c(1L, 2L), a, contrast$first_higher)
      row_at(c(1L, 3L), b, contrast$second_higher)
      for (row in 1:4) check_cells(row, c(a, b))
      rows <- de_matrix(model$full, references)
      effect <- rows[1L, ] - rows[2L, ] - rows[3L, ] + rows[4L, ]
    } else fail("Choose the groups or coefficient to compare.")
    if (!any(effect != 0)) fail("Choose two different groups that the design can compare.")
    unname(effect)
  }

  de_counts <- function(tab, samples) {
    for (sample in samples) column(tab, sample, "sample counts", numeric = TRUE)
    x <- as.matrix(tab[samples])
    if (!nrow(x)) fail("The table has no genes to test.")
    if (any(!is.finite(x) | x < 0 | x != trunc(x))) {
      fail("These do not look like raw counts. DESeq2, edgeR and limma-voom need nonnegative whole numbers with no missing values.")
    }
    if (any(colSums(x) == 0)) fail("Every sample needs at least one count above zero.")
    rownames(x) <- as.character(seq_len(nrow(x)))
    x
  }

  # Give methods that need a null mean an intercept, even with ~ 0 + factor.
  de_with_intercept <- function(m) {
    both <- cbind(Intercept = 1, m)
    q <- qr(both)
    both[, sort(q$pivot[seq_len(q$rank)]), drop = FALSE]
  }

  de_low_expression <- function(x, rule) {
    whole <- function(n) is.numeric(n) && length(n) == 1L && is.finite(n) && n > 0 && n == trunc(n)
    if (!whole(rule$min_samples) || rule$min_samples > ncol(x) || !whole(rule$min_count)) {
      fail("Enter a positive whole count and a number of samples between 1 and the number included.")
    }
    keep <- rowSums(x >= rule$min_count) >= rule$min_samples
    if (!any(keep)) fail("No genes pass the low-expression filter. Lower the count or sample threshold.")
    if (any(colSums(x[keep, , drop = FALSE]) == 0)) {
      fail("The low-expression filter leaves a sample with zero counts. Lower the count or sample threshold.")
    }
    keep
  }

  de_dge <- function(x, m, libraries = NULL, prefiltered = FALSE) {
    # Given library sizes are the whole libraries, as for DiffBind.
    y <- edgeR::DGEList(x, lib.size = if (is.null(libraries)) NULL else unname(libraries))
    if (!prefiltered) {
      keep <- edgeR::filterByExpr(y, design = m)
      if (!any(keep)) fail(if (is.null(libraries)) "No genes have enough counts to test." else
                           "No regions have enough counts to test.")
      y <- y[keep, , keep.lib.sizes = !is.null(libraries)]
    }
    if (is.null(libraries)) edgeR::normLibSizes(y) else y
  }

  de_latent <- function(x, m, mode, prefiltered = FALSE) {
    mod <- de_with_intercept(m)
    if (nrow(mod) - ncol(mod) < 2L) fail("There are not enough samples to estimate hidden batch factors.")
    positive <- rowSums(x) > 0
    if (sum(positive) < 3L) fail("Estimating hidden batch factors needs at least three expressed genes.")
    if (mode == "sva") {
      n <- min(sva::num.sv(log(x[positive, , drop = FALSE] + 1), mod, method = "leek"), nrow(mod) - ncol(mod) - 1L)
      if (n <= 0L) return(matrix(numeric(), nrow(m), 0L))
      w <- sva::svaseq(x[positive, , drop = FALSE], mod, mod0 = matrix(1, nrow(mod), 1L), n.sv = n)$sv
    } else {
      if (ncol(mod) <= 1L) fail("RUVg needs a biological term to find empirical control genes.")
      y <- de_dge(x, mod, prefiltered = prefiltered)
      v <- limma::voom(y, mod, plot = FALSE)
      fit <- limma::eBayes(limma::lmFit(v, mod))
      first <- limma::topTable(fit, coef = seq.int(2L, ncol(mod)), number = Inf, sort.by = "none")
      p <- first$P.Value
      eligible <- which(is.finite(p))
      if (length(eligible) < 3L) fail("Too few expressed genes to choose controls for RUVg.")
      # Least evidence of change in the biological model from a first pass.
      controls <- utils::head(eligible[order(p[eligible], decreasing = TRUE)],
                             min(1000L, max(3L, floor(length(eligible) / 4L))))
      w <- RUVSeq::RUVg(y$counts, cIdx = controls, k = 1L)$W
    }
    colnames(w) <- paste0(if (mode == "sva") "SV" else "W", seq_len(ncol(w)))
    w
  }

  de_shrink <- function(fit, m, contrast, omnibus) {
    idx <- which.max(abs(contrast))
    if (omnibus || sum(contrast != 0) != 1L || contrast[idx] != 1) {
      # Express the chosen contrast as one coefficient for apeglm.
      basis <- diag(ncol(m))
      basis[idx, ] <- contrast
      reparam <- m %*% solve(basis)
      colnames(reparam) <- colnames(m)
      fit <- DESeq2::nbinomWaldTest(fit, betaPrior = FALSE, modelMatrix = reparam, quiet = TRUE)
    }
    DESeq2::lfcShrink(fit, coef = idx, type = "apeglm", quiet = TRUE)
  }

  de_fit <- function(x, model, contrasts, s) {
    m <- model$m
    reduced <- model$r
    omnibus <- !is.null(reduced)
    # Given library sizes normalise by default; Reads in regions uses the
    # table's own counts as for genes.
    libraries <- if (identical(s$normalise, "regions")) NULL else
      if (identical(s$normalise, "spike")) spike_libraries(s, colnames(x)) else given_libraries(s, colnames(x))
    if (s$method == "deseq2") {
      if (any(x > .Machine$integer.max)) fail("A count is too large for DESeq2. Choose edgeR or limma-voom instead.")
      colnames(m) <- paste0("coefficient_", seq_len(ncol(m)))
      if (omnibus) colnames(reduced) <- paste0("reduced_", seq_len(ncol(reduced)))
      dds <- DESeq2::DESeqDataSetFromMatrix(x, model$data, design = m)
      # Median-ratio size factors need a gene with positive counts in every sample.
      sf <- if (any(rowSums(x == 0) == 0L)) "ratio" else "poscounts"
      if (!is.null(libraries)) {
        # Size factors from the whole libraries (ATAC-seq's usable fragments),
        # scaled to a geometric mean of 1; DESeq() keeps them.
        DESeq2::sizeFactors(dds) <- unname(libraries / exp(mean(log(libraries))))
      }
      # DESeq() keeps size factors already set and ignores sfType then.
      fit <- if (omnibus) DESeq2::DESeq(dds, test = "LRT", reduced = reduced, sfType = sf, quiet = TRUE) else
        DESeq2::DESeq(dds, test = "Wald", sfType = sf, quiet = TRUE)
      if (!is.null(libraries)) sf <- "library"

      shrunk <- rep(FALSE, length(contrasts))
      results <- vector("list", length(contrasts))
      for (i in seq_along(contrasts)) {
        contrast <- contrasts[[i]]
        res <- as.data.frame(DESeq2::results(fit, contrast = contrast, alpha = s$cutoffs$padj))
        if (isTRUE(s$shrink)) {
          lead <- tryCatch(de_shrink(fit, m, contrast, omnibus), error = function(e) {
            message("apeglm: ", conditionMessage(e))
            NULL
          })
          tested <- is.finite(res$padj) & is.finite(res$log2FoldChange)
          if (!is.null(lead) && identical(rownames(res), rownames(lead)) &&
              all(is.finite(lead$log2FoldChange[tested]) & is.finite(lead$lfcSE[tested]))) {
            res$log2FoldChange <- lead$log2FoldChange
            res$lfcSE <- lead$lfcSE
            shrunk[i] <- TRUE
          }
        }
        results[[i]] <- res
      }
      vst <- DESeq2::varianceStabilizingTransformation(fit, blind = FALSE)
      return(list(results = results, norm = SummarizedExperiment::assay(vst), size_factors = sf,
                  libraries = !is.null(libraries), shrunk = shrunk, genes_kept = nrow(x)))
    }

    y <- de_dge(x, m, libraries, prefiltered = !is.null(s[["low_expression"]]))
    if (omnibus) {
      # Same full model in a basis whose last terms are the part absent from
      # the reduced model. Transform the displayed contrast to that basis.
      added <- seq.int(ncol(reduced) + 1L, ncol(m))
      extra <- qr(cbind(reduced, m))$pivot[added] - ncol(reduced)
      fit_design <- cbind(reduced, m[, extra, drop = FALSE])
      mapping <- qr.coef(qr(m), fit_design)
      contrasts <- lapply(contrasts, function(ct) drop(crossprod(mapping, ct)))
    } else fit_design <- m
    colnames(fit_design) <- paste0("coefficient_", seq_len(ncol(fit_design)))
    effective <- y$samples$lib.size * y$samples$norm.factors
    expand <- function(result) result[match(rownames(x), rownames(result)), , drop = FALSE]
    if (s$method == "edger") {
      y <- edgeR::estimateDisp(y, fit_design, robust = TRUE)
      fit <- edgeR::glmQLFit(y, fit_design, robust = TRUE)
      test <- function(ct) edgeR::glmQLFTest(fit, contrast = ct)$table
      joint <- if (omnibus) edgeR::glmQLFTest(fit, coef = added)$table
      results <- lapply(contrasts, function(ct) {
        fc <- test(ct)
        p <- if (omnibus) joint$PValue else fc$PValue
        expand(data.frame(AveExpr = fc$logCPM, log2FoldChange = fc$logFC, pvalue = p,
                          padj = stats::p.adjust(p, "BH"), F = if (omnibus) joint$F else fc$F,
                          row.names = rownames(fc)))
      })
      norm <- edgeR::cpm(x, lib.size = effective, log = TRUE)
    } else {
      v <- if (isTRUE(s$quality_weights)) limma::voomWithQualityWeights(y, fit_design, plot = FALSE) else
        limma::voom(y, fit_design, plot = FALSE)
      fit <- limma::lmFit(v, fit_design)
      joint <- if (omnibus) limma::topTable(limma::eBayes(fit), coef = added, number = Inf, sort.by = "none")
      results <- lapply(contrasts, function(ct) {
        cf <- limma::contrasts.fit(fit, matrix(ct, ncol = 1L))
        fc <- limma::topTable(limma::eBayes(cf), coef = 1L, number = Inf, sort.by = "none")
        if (omnibus) joint <- joint[rownames(fc), , drop = FALSE]
        tab <- data.frame(AveExpr = fc$AveExpr, log2FoldChange = fc$logFC,
                          pvalue = if (omnibus) joint$P.Value else fc$P.Value,
                          padj = if (omnibus) joint$adj.P.Val else fc$adj.P.Val,
                          row.names = rownames(fc))
        if (omnibus) tab$F <- if (length(added) > 1L) joint$F else joint$t^2
        else { tab$t <- fc$t; tab$B <- fc$B }
        expand(tab)
      })
      norm <- log2(sweep(x + 0.5, 2L, effective + 1, "/") * 1e6)
    }
    list(results = results, norm = norm, libraries = !is.null(libraries), genes_kept = nrow(y))
  }

  de_packages <- function(s) {
    unique(c(switch(s$method, deseq2 = c("DESeq2", if (isTRUE(s$shrink)) "apeglm"),
                    edger = "edgeR", limma = c("edgeR", "limma")),
             switch(s$batch$mode, sva = "sva", ruv = c("RUVSeq", "edgeR", "limma"),
                    combat_seq = "sva", combat_ref = c("edgeR", "matrixStats"))))
  }

  differential <- function(request) {
    s <- request$settings
    tab <- get_table(request$table)
    samples <- strings(s$samples)
    # Regions also carry Nearby genes' columns: the nearest gene, its ID,
    # the distance from its start and the place.
    annotation <- character()
    if (!is.null(s$annotation_file) && file.exists(s$annotation_file)) {
      near <- utils::read.csv(s$annotation_file, stringsAsFactors = FALSE, check.names = FALSE)
      ids <- as.character(column(tab, s$gene, "region IDs"))
      annotation <- setdiff(names(near), c(names(near)[1L], names(tab)))
      at <- match(ids, as.character(near[[1L]]))
      for (col in annotation) tab[[col]] <- near[[col]][at]
    }
    tab <- normalise_gene_names(tab)
    label <- s[["label"]]
    if (is.null(label) && identical(s$gene, "gene_id") && "gene_name" %in% names(tab)) label <- "gene_name"
    if (!is.null(label) && !identical(label, s$gene) && is.null(s$annotation_file)) {
      tab[[label]] <- gene_display(column(tab, s$gene, "gene identifiers"),
                                   column(tab, label, "gene names"))$labels
    }
    gene_cols <- unique(c(s$gene, label, annotation))
    if (any(gene_cols %in% samples)) fail("The gene columns cannot be sample columns.")
    for (name in gene_cols) column(tab, name, "gene identifiers")
    x <- de_counts(tab, samples)
    genes_input <- nrow(x)
    low_expression <- s[["low_expression"]]
    if (!is.null(low_expression)) {
      # Decide which genes to keep from the included samples' raw counts.
      keep <- de_low_expression(x, low_expression)
      x <- x[keep, , drop = FALSE]
      tab <- tab[keep, , drop = FALSE]
    }
    model <- de_model(samples, s$design, s$batch, s$reduced)
    mode <- s$batch$mode
    omnibus <- !is.null(model$r)
    if (omnibus) {
      for (term in setdiff(de_terms(model$full), de_terms(model$reduced))) de_term_replicates(model$data, term)
    }
    contrasts <- lapply(s$outputs, function(out) de_contrast(model, out$contrast))
    packages <- de_packages(s)
    need_packages(packages)
    hidden <- ""
    reference <- ""
    if (mode %in% c("sva", "ruv")) {
      w <- de_latent(x, model$m, mode, prefiltered = !is.null(low_expression))
      model$m <- cbind(model$m, w)
      if (de_rank(model$m) != ncol(model$m)) fail("The estimated hidden factors cannot be told apart from the design.")
      if (omnibus) model$r <- cbind(model$r, w)
      contrasts <- lapply(contrasts, function(ct) c(ct, rep(0, ncol(w))))
      if (ncol(w)) hidden <- paste0(" + ", paste(colnames(w), collapse = " + "))
    } else if (mode %in% c("combat_seq", "combat_ref")) {
      adjust <- de_with_intercept(model$biology)
      in_every_batch <- Reduce(`&`, lapply(levels(model$batch), function(b) rowSums(x[, model$batch == b, drop = FALSE]) > 0))
      if (sum(in_every_batch) < 2L) fail("ComBat needs at least two genes expressed in every batch.")
      if (mode == "combat_seq") {
        x <- sva::ComBat_seq(x, model$batch, covar_mod = adjust)
      } else {
        x <- combat_ref(x, model$batch, adjust)
        reference <- paste0("; reference batch '", attr(x, "reference_batch"), "' was kept unchanged")
      }
      if (any(!is.finite(x)) || any(colSums(x) == 0)) fail("ComBat did not leave valid counts for every sample.")
    }

    fitted <- de_fit(x, model, contrasts, s)
    shrink_note <- NULL
    shrink_method <- NULL
    if (s$method == "deseq2" && isTRUE(s$shrink)) {
      if (any(fitted$shrunk)) {
        shrink_method <- if (all(fitted$shrunk)) "Displayed log2 fold changes were shrunk with apeglm." else
          "Displayed log2 fold changes were shrunk with apeglm where it could fit the comparison."
      }
      if (any(!fitted$shrunk)) {
        failed <- vapply(s$outputs[!fitted$shrunk], function(out) {
          paste(out$comparison$higher, "vs", out$comparison$lower)
        }, character(1))
        shrink_note <- paste0("apeglm could not shrink fold changes for ", paste(failed, collapse = ", "),
                              ". They are shown unshrunk.")
      }
    }
    batch_text <- switch(mode, none = "none", model = paste("in the model:", s$batch$factor),
                         pairs = paste("pairs or donors in the model:", s$batch$factor),
                         sva = "SVA (svaseq)", ruv = "RUVSeq (RUVg with empirical control genes)",
                         combat_seq = paste("ComBat-seq corrected counts by", s$batch$factor),
                         combat_ref = paste0("ComBat-ref corrected counts by ", s$batch$factor, reference))
    if (mode %in% c("sva", "ruv")) batch_text <- paste0(batch_text, ", ", ncol(w), " estimated factors")
    test <- if (omnibus) switch(s$method, deseq2 = "a likelihood ratio test", edger = "a quasi-likelihood F-test", limma = "a moderated F-test") else
      switch(s$method, deseq2 = "a Wald test", edger = "a quasi-likelihood F-test", limma = "a moderated t-test")
    formula <- paste0(de_formula_text(model$full), hidden)
    reduced <- if (omnibus) paste0(" against ", de_formula_text(model$reduced), hidden) else ""
    method <- switch(s$method, deseq2 = "DESeq2", edger = "edgeR", limma = "limma-voom")
    filter_method <- if (!is.null(low_expression)) {
      paste0("Before fitting, genes were kept if their raw count was at least ",
             low_expression$min_count, " in at least ", low_expression$min_samples, " included samples.")
    } else if (s$method == "deseq2") {
      "DESeq2 used no low-expression filter before fitting."
    } else {
      "Low-expression features were filtered before fitting with edgeR’s filterByExpr using the design."
    }
    genes_removed <- genes_input - fitted$genes_kept
    features <- if (!is.null(s$library_sizes) || identical(s$normalise, "regions")) region_words(s$chip)$regions else "genes"
    filter_counts <- paste0("The fit included ", fitted$genes_kept, " ", features,
                            " after removing ", genes_removed, " before fitting.")
    filter_independent <- if (s$method == "deseq2") {
      "DESeq2 used its default independent filtering on mean normalized counts when adjusting p-values."
    }
    details <- c(if (!is.null(s$design$numeric)) paste(s$design$numeric, "was treated as a number."),
                 if (!is.null(model$combined)) paste0(model$combined$name, " combined ", model$combined$first, " and ", model$combined$second, "."),
                 filter_method, filter_counts, filter_independent, shrink_method, shrink_note,
                 if (identical(fitted$size_factors, "poscounts")) "DESeq2 estimated size factors from positive counts.",
                 if (isTRUE(fitted$libraries) && identical(s$normalise, "spike"))
                   "Counts were normalised by each sample's E. coli spike-in read pairs, as DiffBind does with a spike-in.",
                 if (isTRUE(fitted$libraries) && !identical(s$normalise, "spike")) paste0("Counts were normalised by each sample's ", region_words(s$chip, s$fragments)$unit,
                                                      ", the whole library (DiffBind's default)."),
                 if (identical(s$normalise, "regions")) paste0("Counts were normalised by the counts in the ",
                                                               region_words(s$chip)$consensus, " (Reads in regions)."),
                 if (isTRUE(s$quality_weights) && s$method == "limma") "Voom estimated sample quality weights.",
                 if (omnibus) "P-values test the full design against the reduced design; fold changes show the selected comparison.",
                 counted_as_changed(s))
    versions <- paste(vapply(packages, function(pkg) paste(pkg, utils::packageVersion(pkg)), character(1)), collapse = ", ")
    methods <- paste(c(paste0(method, " used ", formula, reduced, " with ", test, ". Batch handling: ", batch_text, "."),
                       details, paste0("R ", getRversion(), "; ", versions, ".")), collapse = " ")

    if (!dir.exists(s$directory)) dir.create(s$directory, recursive = TRUE)
    save <- function(name, values, changed = NULL) {
      values <- as.data.frame(values, check.names = FALSE)
      output <- cbind(tab[gene_cols], values)
      unique_cols <- make.unique(c(names(values), gene_cols))
      names(output) <- c(tail(unique_cols, length(gene_cols)), names(values))
      file <- paste0(name, ".csv")
      tryCatch(utils::write.csv(output, file.path(s$directory, file), row.names = FALSE, na = ""),
               error = function(e) fail("Could not write the differential expression table to the session's results folder."))
      assign(name, output, envir = .GlobalEnv)
      list(table = list(name = name, rows = nrow(output), columns = unname(Map(describe, names(output), output))),
           gene = names(output)[1L], label = if (length(gene_cols) > 1L) names(output)[2L], changed = changed)
    }
    results <- Map(function(out, stats) {
      # Changed: adjusted p below the cutoff and |log2 fold change| greater
      # than the threshold (Juanjose, 2026-11-21), as PubOmixR counts them.
      changed <- stats$padj < s$cutoffs$padj
      if (!omnibus) changed <- changed & abs(stats$log2FoldChange) > s$cutoffs$lfc
      save(out$name, stats, sum(changed, na.rm = TRUE))
    }, s$outputs, fitted$results)
    results <- c(results, list(save(s$normalized, fitted$norm)))
    tested <- vapply(fitted$results, function(result) sum(is.finite(result$pvalue)), integer(1))
    list(tables = I(results), facts = list(formula = paste0(formula, reduced), test = test,
                                         methods = methods, shrink_note = shrink_note,
                                         expression_filter = list(kept = fitted$genes_kept, removed = genes_removed,
                                                                  tested = I(tested))))
  }


  pubomixr_style_loaded <- function() {
    isNamespaceLoaded("PubOmixR") && numeric_version(getNamespaceVersion("PubOmixR")) >= "0.2.0"
  }

  plot_style_problem <- function() {
    if (!requireNamespace("PubOmixR", quietly = TRUE)) {
      return("Install PubOmixR 0.2.0 or later for this R in Getting Ready")
    }
    # Check the running namespace: replacing the files on disk cannot refresh it.
    if (pubomixr_style_loaded()) return(NULL)
    installed <- tryCatch(utils::packageVersion("PubOmixR", lib.loc = .libPaths()),
                          error = function(e) NULL)
    if (!is.null(installed) && installed >= "0.2.0") {
      return("PubOmixR was updated. Restart this R session")
    }
    "Update PubOmixR to 0.2.0 or later in Getting Ready, then restart this R session"
  }

  plot_theme <- function(angled_x = FALSE, legend = "bottom", s = NULL) {
    # A Guide figure's text size (docs/design/figure-options-plan.md).
    size <- figure_number(s, "text_size")
    theme <- if (pubomixr_style_loaded()) {
      if (is.null(size)) PubOmixR::theme_pubomixr() else PubOmixR::theme_pubomixr(base_size = size)
    } else ggplot2::theme_classic(base_size = if (is.null(size)) 13 else size)
    theme <- theme + ggplot2::theme(legend.position = legend)
    if (angled_x) theme <- theme + ggplot2::theme(axis.text.x = ggplot2::element_text(angle = 45, hjust = 1))
    theme
  }

  # A Guide figure's options and colours (docs/design/figure-options-plan.md),
  # read from a request's lists or a script's vectors; none: Sandhill's.
  figure_value <- function(s, name) {
    value <- s[["figure"]][[name]]
    if (is.null(value) || !length(value)) NULL else value
  }
  figure_number <- function(s, name) {
    value <- figure_value(s, name)
    if (is.null(value)) return(NULL)
    value <- suppressWarnings(as.numeric(unlist(value, use.names = FALSE))[1L])
    if (is.finite(value)) value else NULL
  }
  figure_text <- function(s, name) {
    value <- figure_value(s, name)
    if (is.null(value)) return(character())
    value <- as.character(unlist(value, use.names = FALSE))
    value[!is.na(value)]
  }
  # The change colours a figure was asked to use, named as PubOmixR's are.
  figure_change_colours <- function(s) {
    colours <- s$colours
    keys <- c("higher", "higher_light", "lower", "lower_light", "unchanged")
    if (is.null(colours) || !all(keys %in% names(colours))) return(NULL)
    colour <- function(key) as.character(unlist(colours[[key]], use.names = FALSE))[1L]
    c(up = colour("higher"), down = colour("lower"), unchanged = colour("unchanged"),
      up_low = colour("higher_light"), down_low = colour("lower_light"))
  }

  okabe_ito <- c("#0072B2", "#D55E00", "#009E73", "#E69F00", "#CC79A7", "#56B4E9", "#F0E442", "#000000")

  # A named factor palette is indexed by the full level order, including
  # levels absent from this comparison or left out of this figure.
  factor_palette <- function(palette, levels, labels) {
    if (identical(palette, "viridis")) {
      need_packages("viridisLite")
      colours <- substr(viridisLite::viridis(length(levels)), 1L, 7L)
    } else {
      choices <- switch(palette,
        npg = substr(default_group_colours(10L), 1L, 7L),
        okabe_ito = okabe_ito,
        set2 = c("#66C2A5", "#FC8D62", "#8DA0CB", "#E78AC3", "#A6D854", "#FFD92F", "#E5C494", "#B3B3B3"),
        dark2 = c("#1B9E77", "#D95F02", "#7570B3", "#E7298A", "#66A61E", "#E6AB02", "#A6761D", "#666666"))
      if (is.null(choices)) return(NULL)
      colours <- rep_len(choices, length(levels))
    }
    out <- colours[match(labels, levels)]
    out[is.na(out)] <- "grey60"
    out
  }

  # The groups' colours a figure was asked to use, for `labels` in order:
  # the named factor's palette, the project's own swatches, then the
  # project's scheme. NULL lets the ordinary group scale choose defaults.
  figure_group_colours <- function(s, labels, factor_name = s[["group_name"]],
                                   factor_levels = strings(s[["group_levels"]])) {
    colours <- s$colours
    if (is.null(colours) || !length(labels)) return(NULL)
    palette <- if (length(factor_name) == 1L) colours$factor_palettes[[factor_name]]
    if (!is.null(palette)) {
      complete <- unique(factor_levels)
      if (!length(complete)) complete <- labels
      chosen <- factor_palette(palette, complete, labels)
      if (!is.null(chosen)) return(chosen)
    }
    scheme <- as.character(unlist(colours$scheme))
    out <- if (identical(scheme, "colour_blind")) okabe_ito[(seq_along(labels) - 1L) %% 8L + 1L]
    own <- colours$groups
    if (length(own)) {
      pairs <- if (!is.null(names(own)) && all(nzchar(names(own)))) {
        stats::setNames(as.character(unlist(own, use.names = FALSE)), names(own))
      } else {
        stats::setNames(vapply(own, function(p) as.character(p[[2L]]), character(1)),
                        vapply(own, function(p) as.character(p[[1L]]), character(1)))
      }
      if (is.null(out)) out <- unname(default_group_colours(length(labels)))
      hit <- labels %in% names(pairs)
      out[hit] <- pairs[labels[hit]]
    }
    out
  }

  change_palette <- function(s = NULL) {
    own <- figure_change_colours(s)
    if (!is.null(own)) return(own)
    if (pubomixr_style_loaded()) return(PubOmixR::pubomixr_palette("change"))
    c(up = "#E41A1C", down = "#1F78B4", unchanged = "grey70",
      up_low = "#FB9A99", down_low = "#A6CEE3")
  }

  plot_scale <- function(aesthetic, groups = NULL, ..., s = NULL) {
    own <- if (is.null(groups)) {
      figure_change_colours(s)
    } else {
      labels <- levels(groups)
      selected <- figure_group_colours(s, labels)
      if (!is.null(selected)) stats::setNames(selected, labels)
    }
    if (!is.null(own)) {
      scale <- switch(aesthetic, fill = ggplot2::scale_fill_manual, colour = ggplot2::scale_colour_manual)
      return(scale(values = own, ...))
    }
    if (!is.null(groups)) {
      # ggplot2 before 3.5.0 asks for a name of the scale too.
      if (utils::packageVersion("ggplot2") < "3.5.0") {
        return(ggplot2::discrete_scale(aesthetic, "sandhill", default_group_colours, na.value = "grey50", ...))
      }
      return(ggplot2::discrete_scale(aesthetic, palette = default_group_colours, na.value = "grey50", ...))
    }
    if (pubomixr_style_loaded()) {
      scale <- switch(aesthetic, fill = PubOmixR::scale_fill_pubomixr, colour = PubOmixR::scale_colour_pubomixr)
      return(scale("change", ...))
    }
    scale <- switch(aesthetic, fill = ggplot2::scale_fill_manual, colour = ggplot2::scale_colour_manual)
    scale(values = change_palette(), ...)
  }

  # Use a temporary file on the same filesystem so an existing destination
  # symlink is replaced, not followed.
  # A region table's volcano labels: each gene once, at its most significant
  # changed region (past both cutoffs), then the `n` most significant genes
  # each way; every other row gets "". Unchanged regions are never labelled.
  volcano_region_labels <- function(names, fc, padj, p_cutoff, lfc, n) {
    names <- as.character(names)
    changed <- !is.na(names) & nzchar(names) & is.finite(fc) & is.finite(padj) &
      padj < p_cutoff & abs(fc) > lfc
    rows <- which(changed)
    id_only <- grepl("^ENS[A-Z]*G[0-9]+(\\.[0-9]+)?(_PAR_Y)?$|^[^:]+:[0-9]+-[0-9]+$", names[rows])
    rows <- rows[order(id_only, padj[rows], -abs(fc[rows]))]
    rows <- rows[!duplicated(names[rows])]
    keep <- c(utils::head(rows[fc[rows] > 0], n), utils::head(rows[fc[rows] < 0], n))
    out <- rep("", length(names))
    out[keep] <- names[keep]
    out
  }

  # PubOmixR adds these titles with an annotation at the top of each
  # high-change zone, or of its half of the plot when that zone is off the
  # x axis (0.3.1, Q897). Its other text layers label counts or genes.
  volcano_title_colours <- function(plot, colours) {
    for (layer in plot$layers) {
      if (inherits(layer$geom, "GeomText") && is.data.frame(layer$data) &&
          length(layer$data$y) && all(layer$data$y == Inf) && length(layer$aes_params$label)) {
        layer$aes_params$colour <- unname(colours[ifelse(layer$data$x < 0, "down", "up")])
      }
    }
    plot
  }

  # The ticks of a p-value colour bar on a log scale, between `limits`,
  # as PubOmixR 0.3.4 picks them: powers of ten when two or more fall
  # inside (at most six), else steps of 1, 2, 3, 5 and 7 times a power of
  # ten (1, 2 and 5 when more than six fit), else ordinary steps; never
  # two the same. With `gap` (a share of the bar), only as many as keep
  # each pair of neighbours that far apart (thin_breaks).
  p_value_breaks <- function(limits, gap = 0) {
    limits <- limits[is.finite(limits) & limits > 0]
    if (!length(limits)) return(numeric())
    lo <- min(limits)
    hi <- max(limits)
    if (lo == hi) return(lo)
    inside <- function(x) unique(x[x >= lo * (1 - 1e-9) & x <= hi * (1 + 1e-9)])
    first <- ceiling(log10(lo) - 1e-9)
    last <- floor(log10(hi) + 1e-9)
    if (last - first >= 1) {
      # Every power inside, or every second, third...: at most six, and
      # with `gap` the smallest step that keeps them that far apart.
      step <- ceiling((last - first + 1) / 6)
      if (gap > 0) step <- max(step, ceiling(gap * (log10(hi) - log10(lo)) - 1e-9))
      exponents <- seq(last, first, by = -step)
      return(thin_breaks(sort(10^exponents), lo, hi, gap))
    }
    powers <- 10^seq(floor(log10(lo)) - 1, ceiling(log10(hi)) + 1)
    breaks <- inside(sort(as.vector(outer(c(1, 2, 3, 5, 7), powers))))
    if (length(breaks) > 6L) breaks <- inside(sort(as.vector(outer(c(1, 2, 5), powers))))
    if (length(breaks) < 2L) breaks <- inside(pretty(c(lo, hi), n = 3))
    if (length(breaks) < 2L) breaks <- c(lo, hi)
    thin_breaks(sort(breaks), lo, hi, gap)
  }

  # Of `breaks` on a log scale from `lo` to `hi`, as many as keep every two
  # neighbours at least `gap` of the bar apart, so their labels never touch
  # (Juanjose, 2026-12-07; PubOmixR 0.3.4's rule): the powers of ten first
  # (every one that fits, else every second or third, the largest kept),
  # then the others, roundest first (5, 2, 3 and 7 times a power of ten).
  # None is added, except when only one fits: then the roundest step of 1,
  # 2, 3, 5 or 7 that fits beside it, or else the end of the bar farther
  # from it, so a bar has two labels.
  thin_breaks <- function(breaks, lo, hi, gap) {
    span <- log10(hi) - log10(lo)
    if (gap <= 0 || !length(breaks) || !is.finite(span) || span <= 0) return(breaks)
    position <- function(x) (log10(x) - log10(lo)) / span
    mantissa <- function(x) round(x / 10^floor(log10(x) + 1e-9), 6)
    at <- position(breaks)
    apart <- function(x, kept) !length(kept) || all(abs(position(x) - position(kept)) >= gap - 1e-9)
    m <- mantissa(breaks)
    powers <- rev(which(m == 1))
    kept <- integer()
    if (length(powers)) {
      for (step in seq_along(powers)) {
        kept <- powers[seq(1L, length(powers), by = step)]
        if (length(kept) < 2L || all(abs(diff(at[kept])) >= gap - 1e-9)) break
      }
    }
    others <- setdiff(seq_along(breaks), kept)
    roundness <- match(m[others], c(5, 2, 3, 7))
    for (i in others[order(is.na(roundness), roundness, -abs(at[others] - 0.5))]) {
      if (apart(breaks[i], breaks[kept])) kept <- c(kept, i)
    }
    out <- sort(breaks[kept])
    if (length(out) == 1L) {
      decades <- 10^seq(floor(log10(lo)) - 1, ceiling(log10(hi)) + 1)
      steps <- as.vector(outer(c(5, 2, 3, 7, 1), decades))
      steps <- steps[steps >= lo * (1 - 1e-9) & steps <= hi * (1 + 1e-9)]
      steps <- steps[order(match(mantissa(steps), c(5, 2, 3, 7, 1)))]
      for (x in c(steps, if (position(out) >= 0.5) lo else hi)) {
        if (apart(x, out)) {
          out <- sort(c(out, x))
          break
        }
      }
    }
    out
  }

  # How many characters a GSEA ridge plot's names may take on a line at a
  # figure `width` in inches (the Guide's 8 when none) and text `size`:
  # the names, at 3.5 mm by 13 points, a character about 0.55 of that
  # wide, beside the legend (about 125 points at 13) with two thirds of
  # the width for both, the rest left to the panel; 10 to 40.
  ridge_names_wrap <- function(width = NULL, size = 13) {
    if (is.null(width) || !is.finite(width)) width <- 8
    text <- 3.5 * ggplot2::.pt * size / 13
    room <- width * 72 * 2 / 3 - 125 * size / 13
    as.integer(max(10, min(40, floor(room / (0.55 * text)))))
  }

  # The share of a colour bar two tick labels need between them at a
  # figure's text size: legends write at 0.8 of `base_size`, and a label
  # 1.6 times that tall clears its neighbours, superscript and all, on
  # ggplot2's bar of five legend keys (5 x 1.2 lines of 14.45 points).
  bar_gap <- function(base_size = 13) 1.6 * 0.8 * base_size / (5 * 1.2 * 14.454)

  # A p-value colour bar's breaks function at a figure's text size.
  bar_breaks <- function(base_size = 13) {
    gap <- bar_gap(base_size)
    function(limits) p_value_breaks(limits, gap)
  }

  # Their labels: 10^e, or m × 10^e with as many digits as keep every
  # label apart, for Explore's terms dot plot. PubOmixR labels its own
  # plots' bars this way from 0.3.1 on (Juanjose, 2026-12-07, Q897, Q916).
  p_value_labels <- function(x) {
    ok <- is.finite(x) & x > 0
    text <- rep("NA", length(x))
    if (any(ok)) {
      for (digits in seq_len(15L)) {
        value <- signif(x[ok], digits)
        e <- floor(log10(value) + 1e-9)
        m <- signif(value / 10^e, digits)
        over <- m >= 10
        m[over] <- m[over] / 10
        e[over] <- e[over] + 1
        label <- ifelse(m == 1, paste0("10^{", e, "}"), paste0(m, " %*% 10^{", e, "}"))
        if (!anyDuplicated(label)) break
      }
      text[ok] <- label
    }
    parse(text = text)
  }

  # The cutoffs a gene or region passed to count as changed, for the methods.
  # The words for a peaks Guide's regions and their changes, as Rust's
  # RegionWords: ATAC-seq's open regions that opened or closed, ChIP-seq's
  # peaks gained or lost (docs/design/chip-cut-plan.md, section 10).
  region_words <- function(chip, fragments = FALSE) {
    if (isTRUE(chip)) {
      # Paired-end reads are counted as fragments, as Read quality says.
      pairs <- isTRUE(fragments)
      list(up = "gained", down = "lost", Up = "Gained", Down = "Lost", region = "peak", regions = "peaks",
           Regions = "Peaks", open = "peaks", Open = "Peaks", more = "More signal in",
           consensus = "merged peaks", each_consensus = "merged peak",
           unit = if (pairs) "usable fragments" else "usable reads",
           Unit = if (pairs) "Usable fragments" else "Usable reads", pieces = if (pairs) "fragments" else "reads")
    } else {
      list(up = "opened", down = "closed", Up = "Opened", Down = "Closed", region = "region", regions = "regions",
           Regions = "Regions", open = "open regions", Open = "Open regions", more = "More open in",
           consensus = "consensus regions", each_consensus = "consensus region", unit = "usable fragments",
           Unit = "Usable fragments", pieces = "fragments")
    }
  }

  counted_as_changed <- function(s) {
    cut <- s$cutoffs
    if (is.null(cut$padj)) return(NULL)
    things <- if (isTRUE(s$regions) || !is.null(s$library_sizes) || identical(s$normalise, "regions")) region_words(s$chip)$Regions else "Genes"
    fold <- if (!isTRUE(s$omnibus) && is.null(s$reduced) && !is.null(cut$lfc) && is.finite(cut$lfc) && cut$lfc > 0) {
      paste0(" and |log2 fold change| above ", format(cut$lfc))
    } else ""
    paste0(things, " with an adjusted p below ", format(cut$padj), fold, " were counted as changed.")
  }

  # A figure as a PNG of `width` by `height` pixels at `res` dots per inch;
  # as an SVG or PDF the same size in inches (the plot window's devices).
  # Gives the letters that no font of this computer shows.
  write_figure <- function(directory, file, plot, draw, width, height, format = "png", res = 200) {
    sc_result_paths(directory)
    part <- tempfile(".sandhill-figure-", tmpdir = directory, fileext = paste0(".", format))
    seed <- get0(".Random.seed", envir = .GlobalEnv, inherits = FALSE)
    on.exit({
      unlink(part, expand = FALSE)
      # Drawing again can consume randomness (e.g. placing labels). The
      # export must not change the state left by the live analysis.
      if (!is.null(seed)) {
        assign(".Random.seed", seed, envir = .GlobalEnv)
      } else if (exists(".Random.seed", envir = .GlobalEnv, inherits = FALSE)) {
        rm(list = ".Random.seed", envir = .GlobalEnv)
      }
    })
    was <- grDevices::dev.cur()
    # A letter that the device's own font lacks would be an empty box.
    found <- sandhill_font$font_of(plot)
    font <- found$family
    if (nzchar(font) && inherits(plot, "ggplot")) {
      own <- ggplot2::theme(text = ggplot2::element_text(family = font))
      plot <- if (inherits(plot, "patchwork")) plot & own else plot + own
    }
    if (!nzchar(font)) font <- sandhill_font$USUAL
    # The graphics device interprets percent signs as page-number formats.
    target <- gsub("%", "%%", part, fixed = TRUE)
    switch(format,
      svg = grDevices::svg(target, width = width / res, height = height / res, family = font),
      pdf = if (capabilities("cairo")) grDevices::cairo_pdf(target, width = width / res, height = height / res, family = font)
            else grDevices::pdf(target, width = width / res, height = height / res),
      grDevices::png(target, width = width, height = height, res = res, family = font,
                     type = if (capabilities("cairo")) "cairo" else getOption("bitmapType")))
    device <- grDevices::dev.cur()
    # The live draw already emitted any plot messages and warnings.
    tryCatch(suppressWarnings(suppressMessages(draw(plot))), finally = {
      grDevices::dev.off(device)
      if (was > 1L) grDevices::dev.set(was)
    })
    if (!file.exists(part) || !file.rename(part, file.path(directory, file))) {
      fail(paste0("Could not save the figure ", file, "."))
    }
    found$lacks
  }

  decimal_labels <- function(x) format(x, trim = TRUE, scientific = FALSE, drop0trailing = TRUE)

  finish_plot <- function(plot, facts, render, angled_x = FALSE, legend = "bottom", s = NULL) {
    render(plot + plot_theme(angled_x, legend, s))
    list(facts = facts)
  }

  de_changes <- function(fc, padj, s) {
    tested <- is.finite(fc) & is.finite(padj)
    if (any(padj[tested] < 0 | padj[tested] > 1)) fail("Adjusted p-values must be between 0 and 1.")
    omnibus <- isTRUE(s$omnibus)
    lfc <- if (omnibus) 0 else if (is.null(s$cutoffs$lfc)) 1 else s$cutoffs$lfc
    p_cutoff <- if (is.null(s$cutoffs$padj)) 0.05 else s$cutoffs$padj
    if (lfc < 0 || p_cutoff <= 0 || p_cutoff > 1) fail("Choose a nonnegative fold change and an adjusted p-value above 0 and at most 1.")
    significant <- tested & padj < p_cutoff
    # Changed: |log2 fold change| greater than the threshold (Juanjose,
    # 2026-11-21), as PubOmixR counts them; with no threshold, any change.
    up <- which(significant & fc > lfc)
    down <- which(significant & fc < -lfc)
    list(tested = tested, up = up, down = down, lfc = lfc, p_cutoff = p_cutoff, omnibus = omnibus)
  }

  auto_gene_rows <- function(symbols, fc, padj, usable, cutoff, minimum, n) {
    ranked <- which(usable & padj < cutoff)
    ranked <- ranked[order(padj[ranked])]
    side <- function(direction) {
      hits <- ranked[direction * fc[ranked] > minimum]
      utils::head(hits[!duplicated(symbols[hits])], n)
    }
    c(side(1), side(-1))
  }

  typed_gene_rows <- function(typed, info, ids, only_named) {
    rows <- vapply(typed, find_gene, integer(1), labels = info$labels, genes = ids)
    found <- !is.na(rows)
    hidden <- found & only_named & !info$named[rows]
    list(rows = rows[found & !hidden], not_found = typed[!found], unnamed = typed[hidden])
  }

  de_plots <- function(plot, tab, s, output, render) {
    fc <- column(tab, s$fc, "fold change", numeric = TRUE)
    padj <- column(tab, s$padj, "adjusted p-values", numeric = TRUE)
    changes <- de_changes(fc, padj, s)
    tested <- changes$tested
    up <- changes$up
    down <- changes$down
    lfc <- changes$lfc
    p_cutoff <- changes$p_cutoff
    omnibus <- changes$omnibus
    best <- function(rows, n) {
      rows[utils::head(order(padj[rows], rows), n)]
    }
    if (plot == "top_genes") {
      hits <- if (omnibus) which(is.finite(padj) & padj < p_cutoff) else c(up, down)
      changed <- best(hits, length(hits))
      if (is.null(output)) fail("Choose a name for the top genes table.")
      column(tab, s$gene, "gene names", optional = TRUE)
      column(tab, s[["label"]], "gene symbols", optional = TRUE)
      average <- s[["mean"]]
      column(tab, average, "average expression", optional = TRUE)
      tab <- normalise_gene_names(tab)
      label <- s[["label"]]
      if (!isTRUE(s$regions) && !is.null(label) && !identical(label, s$gene))
        tab[[label]] <- gene_display(tab[[s$gene]], tab[[label]])$labels
      assign(output, tab[changed, unique(c(s$gene, label, s$fc, s$padj, average, names(tab))), drop = FALSE], envir = .GlobalEnv)
      return(list(facts = list(rows = length(changed)), output = output))
    }
    if (plot == "results_heatmap") {
      # The figure's options: genes on each side, their names, a title.
      shown <- figure_number(s, "genes_shown")
      shown <- if (is.null(shown)) 50L else max(1L, as.integer(shown))
      top_up <- best(named_heatmap_rows(tab, s, up), shown)
      top_down <- best(named_heatmap_rows(tab, s, down), shown)
      changed <- c(top_up, top_down)
      title <- if (isTRUE(s$regions)) paste("Most significant changed", region_words(s$chip)$regions) else
        "Most significant changed genes"
      if (!is.null(s$comparison)) {
        title <- paste(title, paste(s$comparison$higher, "vs", s$comparison$lower), sep = "\n")
      }
      own_title <- figure_text(s, "title")
      if (length(own_title)) title <- own_title[1L]
      facts <- list(genes = length(changed), up = length(top_up), down = length(top_down),
                    samples = length(s$samples))
      if (!length(changed)) {
        if (length(up) + length(down)) return(unnamed_heatmap(title, facts, render, s))
        nothing_changed("Heatmap skipped because no genes pass the cutoffs with a direction.")
      }
      expression <- if (!is.null(s$expression_table)) get_table(s$expression_table) else tab
      if (nrow(expression) != nrow(tab)) {
        skip_figure("Heatmap skipped because the expression values no longer match the results table.")
      }
      if (identical(s$values, "logged") || identical(s$values, "normalized")) {
        # Only the rows in the heatmap need normalized values.
        selected <- expression[changed, , drop = FALSE]
        columns <- selected[intersect(strings(s$samples), names(selected))]
        if (any(vapply(columns, function(x) !is.numeric(x) || any(!is.finite(x)), logical(1)))) {
          skip_figure("Heatmap skipped because normalized expression values are missing for the changed genes.")
        }
        expr <- sample_values(selected, s)
      } else {
        # Raw counts still need the whole table to calculate library sizes.
        expr <- sample_values(expression, s)
        expr$x <- expr$x[changed, , drop = FALSE]
      }
      corrected <- plot_batch_values(expr$x, s)
      draw_heatmap(z_scores(corrected$x), expr$group, render,
                   labels_row = gene_labels(tab, s, changed), title = plot_title(title, corrected$note),
                   group_name = s$group_name, cluster_rows = FALSE, grouped_cols = TRUE,
                   gaps_row = if (length(top_up) && length(top_down)) length(top_up),
                   height = max(1200L, 500L + 20L * length(changed)), s = s,
                   show_rownames = !isFALSE(as.logical(unlist(figure_value(s, "gene_names")))[1L]))
      facts$batch <- corrected$note
      return(list(facts = facts))
    }

    comparison <- s$comparison
    regions <- isTRUE(s$regions)
    if (is.null(comparison)) {
      change_labels <- if (regions) c(region_words(s$chip)$Up, region_words(s$chip)$Down, "Not changed") else
        c("Positive fold change", "Negative fold change", "Not changed")
    } else {
      more <- if (regions) region_words(s$chip)$more else "Higher in"
      change_labels <- c(paste(more, comparison$higher), paste(more, comparison$lower), "Not changed")
    }
    keys <- c("up", "down", "unchanged")
    top_up <- best(up, 10L)
    top_down <- best(down, 10L)
    facts <- list(tested = sum(tested), up = length(up), down = length(down), missing = sum(!tested),
                  top_up = I(gene_labels(tab, s, utils::head(top_up, 5L))),
                  top_down = I(gene_labels(tab, s, utils::head(top_down, 5L))))
    if (omnibus) facts$omnibus_changed <- sum(is.finite(padj) & padj < p_cutoff)
    if (plot == "up_down") {
      d <- data.frame(change = factor(keys[1:2], levels = rev(keys[1:2])), n = c(length(up), length(down)))
      p <- ggplot2::ggplot(d, ggplot2::aes(x = n, y = change, fill = change)) + ggplot2::geom_col(width = 0.65) +
        ggplot2::scale_x_continuous(labels = decimal_labels) +
        ggplot2::scale_y_discrete(labels = stats::setNames(change_labels, keys)) +
        plot_scale("fill", guide = "none", s = s) + ggplot2::labs(x = "Genes", y = NULL)
      return(finish_plot(p, facts, render))
    }

    rows <- which(tested)
    if (plot == "volcano") {
      if (!length(rows)) skip_figure("Volcano plot skipped because no genes have both a fold change and an adjusted p-value.")
      # PubOmixR counts changed genes by the same rule and titles each
      # high-change shaded region with the name of the group higher there,
      # wrapped when it is long.
      v <- data.frame(log2FoldChange = fc[rows], padj = padj[rows])
      only_named <- only_named_genes(s)
      if (!is.null(s$gene)) {
        info <- gene_label_info(tab, s, rows)
        v$symbol <- info$labels
      }
      if (!is.null(s[["mean"]]) && !isTRUE(s$mean_log)) {
        v$baseMean <- column(tab, s[["mean"]], "average expression", numeric = TRUE)[rows]
      }
      # The figure's options (docs/design/figure-options-plan.md).
      labelled <- figure_number(s, "labelled")
      top <- if (is.null(s$gene)) 0L else if (is.null(labelled)) 10L else max(0L, as.integer(labelled))
      typed <- figure_text(s, "label_genes")
      typed <- unique(typed[nzchar(trimws(typed))])
      ids <- if (!is.null(s$gene)) as.character(column(tab, s$gene, "gene names"))[rows]
      not_found <- character()
      no_changed <- character()
      unnamed <- character()
      label_genes <- NULL
      if (isTRUE(s$regions) && !is.null(v$symbol)) {
        # Many regions share a nearest gene, and vizVolcano labels every
        # row named like its top genes: Sandhill picks the rows itself.
        nearest <- v$symbol
        candidates <- if (only_named) ifelse(info$named, nearest, "") else nearest
        v$symbol <- volcano_region_labels(candidates, v$log2FoldChange, v$padj, p_cutoff, lfc, top)
        # A typed gene labels its most significant changed region; one
        # with none is said, never labelled at an unchanged region.
        changed_region <- is.finite(v$padj) & v$padj < p_cutoff & abs(v$log2FoldChange) > lfc
        for (name in typed) {
          hits <- which(nearest == name | ids == name)
          if (!length(hits)) hits <- which(tolower(nearest) == tolower(name) | tolower(ids) == tolower(name))
          if (!length(hits)) {
            not_found <- c(not_found, name)
            next
          }
          if (only_named && !any(info$named[hits])) {
            unnamed <- c(unnamed, name)
            next
          }
          hits <- hits[changed_region[hits] & (!only_named | info$named[hits])]
          if (!length(hits)) {
            no_changed <- c(no_changed, name)
            next
          }
          row <- hits[order(v$padj[hits], -abs(v$log2FoldChange[hits]))][1L]
          v$symbol[row] <- nearest[row]
        }
        label_genes <- unique(v$symbol[nzchar(v$symbol)])
        if (!length(label_genes)) label_genes <- NULL
        facts$labels <- I(as.character(label_genes))
        top <- 0L
      } else if (!is.null(v$symbol)) {
        picked <- typed_gene_rows(typed, info, ids, only_named)
        not_found <- picked$not_found
        unnamed <- picked$unnamed
        if (only_named) {
          minimum <- if (identical(s$label_beyond_threshold, FALSE)) 0 else lfc
          automatic <- auto_gene_rows(v$symbol, fc[rows], padj[rows], info$named, p_cutoff, minimum, top)
          chosen <- unique(c(automatic, picked$rows))
          label_genes <- unique(v$symbol[chosen])
          # Give PubOmixR only the selected rows' names; duplicate symbols on
          # unselected rows must not be drawn as extra labels.
          v$symbol[!seq_along(rows) %in% chosen] <- ""
          facts$labels <- I(label_genes)
          top <- 0L
        } else if (length(picked$rows)) {
          label_genes <- unique(v$symbol[picked$rows])
        }
      } else {
        not_found <- typed
      }
      if (length(not_found)) facts$not_found <- I(not_found)
      if (length(unnamed)) facts$unnamed <- I(unnamed)
      if (length(no_changed)) facts$no_changed_region <- I(no_changed)
      dots <- figure_text(s, "dots")
      dots <- if (length(dots)) gsub(" ", "_", tolower(dots[1L]), fixed = TRUE) else "by_average"
      if (dots != "by_average") v$baseMean <- NULL
      titles <- figure_text(s, "group_titles")
      title_up <- if (length(titles) >= 1L) titles[1L] else comparison$higher
      title_down <- if (length(titles) >= 2L) titles[2L] else comparison$lower
      blank <- function(x) if (is.null(x) || !nzchar(trimws(x))) NULL else x
      title <- figure_text(s, "title")
      args <- list(
        v, lfc_threshold = lfc, padj_cutoff = p_cutoff,
        top_n_labels = top, label_genes = label_genes,
        xlab = expression(log[2] ~ "fold change"), title = if (length(title)) blank(title[1L]),
        title_up = blank(title_up), title_down = blank(title_down)
      )
      volcano_args <- names(formals(PubOmixR::vizVolcano))
      beyond <- !identical(s$label_beyond_threshold, FALSE)
      if ("label_beyond_threshold" %in% volcano_args) {
        args$label_beyond_threshold <- beyond
      } else if (top > 0L && beyond) {
        skip_figure("Update PubOmixR to 0.3.6 or later in Getting Ready, then restart R to draw automatic volcano labels.")
      }
      if (dots != "by_average") args$point_size <- switch(dots, small = 0.8, large = 2, 1.2)
      colours <- figure_change_colours(s)
      if (!is.null(colours)) {
        args <- c(args, list(col_up_high = colours[["up"]], col_up_low = colours[["up_low"]],
                             col_down_high = colours[["down"]], col_down_low = colours[["down_low"]],
                             col_ns = colours[["unchanged"]]))
      }
      text_size <- figure_number(s, "text_size")
      if (!is.null(text_size)) {
        args$label_size <- 4 * text_size / 13
        # PubOmixR 0.3.0 sizes every text of the figure together.
        if ("base_size" %in% volcano_args) args$base_size <- text_size
      }
      x_limit <- figure_number(s, "fold_change_limit")
      if (!is.null(x_limit) && x_limit > 0) args$xlim <- c(-x_limit, x_limit)
      y_limit <- figure_number(s, "significance_limit")
      if (!is.null(y_limit) && y_limit > 0) args$ylim <- c(0, y_limit)
      # The dot-size legend says what the mean is (Juanjose, 2026-12-07,
      # Q911): reads for an ATAC-seq study's regions, DESeq2's mean of
      # normalized counts for genes, and PubOmixR's "Mean expression" for
      # another mean (Explore's column named mean). PubOmixR 0.3.1 takes
      # the title and keys the legend in counts.
      if ("size_title" %in% volcano_args) {
        deseq2 <- identical(tolower(gsub("[^A-Za-z0-9]", "", as.character(s[["mean"]]))), "basemean")
        args$size_title <- if (regions) "Mean normalized reads" else if (deseq2) "Mean normalized count" else
          "Mean expression"
      }
      # vizVolcano draws as it builds the plot. Show only the finished
      # drawing, including the colours of its titles below.
      grDevices::pdf(NULL)
      p <- tryCatch(suppressMessages(do.call(PubOmixR::vizVolcano, args)),
                    finally = grDevices::dev.off())
      p <- volcano_title_colours(p, change_palette(s))
      facts$cutoff_method <- counted_as_changed(s)
      render(p)
      return(list(facts = facts))
    }
    if (!pubomixr_style_loaded() || !"vizMA" %in% getNamespaceExports("PubOmixR")) {
      skip_figure("Update PubOmixR to 0.3.7 or later in Getting Ready, then restart R to draw the MA plot.")
    }
    average <- column(tab, s[["mean"]], "average expression", numeric = TRUE)
    rows <- rows[is.finite(average[rows]) & (isTRUE(s$mean_log) | average[rows] > 0)]
    if (!length(rows)) skip_figure("MA plot skipped because no tested genes have usable average expression values.")
    d <- data.frame(average = average[rows], lfc = fc[rows], padj = padj[rows])
    labels <- integer()
    if (!regions && !is.null(s$gene) && !is.null(s$label_beyond_threshold)) {
      only_named <- only_named_genes(s)
      info <- gene_label_info(tab, s, rows)
      ids <- as.character(column(tab, s$gene, "gene names"))[rows]
      n <- figure_number(s, "labelled")
      n <- if (is.null(n)) 10L else max(0L, as.integer(n))
      minimum <- if (isTRUE(s$label_beyond_threshold)) lfc else 0
      usable <- if (only_named) info$named else rep(TRUE, length(rows))
      automatic <- auto_gene_rows(info$labels, fc[rows], padj[rows], usable, p_cutoff, minimum, n)
      typed <- trimws(figure_text(s, "label_genes"))
      typed <- unique(typed[nzchar(typed)])
      picked <- typed_gene_rows(typed, info, ids, only_named)
      labels <- unique(c(automatic, picked$rows))
      if (length(picked$not_found)) facts$not_found <- I(picked$not_found)
      if (length(picked$unnamed)) facts$unnamed <- I(picked$unnamed)
      d$gene <- info$labels
      if (length(labels)) facts$labels <- I(info$labels[sort(labels)])
    }
    dots <- figure_text(s, "dots")
    dot_size <- if (!length(dots)) 1.2 else switch(dots[1L], small = 0.8, large = 2, 1.2)
    text_size <- figure_number(s, "text_size")
    limit <- figure_number(s, "fold_change_limit")
    p <- PubOmixR::vizMA(
      d, lfc_threshold = lfc, padj_cutoff = p_cutoff,
      group_up = comparison$higher, group_down = comparison$lower,
      mean_log = isTRUE(s$mean_log), label_rows = labels,
      colours = change_palette(s), base_size = if (is.null(text_size)) 13 else text_size,
      point_size = dot_size, y_limit = if (!is.null(limit) && limit > 0) limit,
      xlab = if (regions) "Average normalised count" else "Average expression"
    )
    render(p)
    list(facts = facts)
  }

  default_group_colours <- function(n) {
    if (isNamespaceLoaded("PubOmixR") && numeric_version(getNamespaceVersion("PubOmixR")) >= "0.3.5") {
      PubOmixR::pubomixr_palette(n = n)
    } else if (n <= 10L) {
      ggsci::pal_npg("nrc")(max(n, 1L))[seq_len(n)]
    } else {
      c(ggsci::pal_d3("category20")(20L), if (n > 20L) grDevices::hcl.colors(n - 20L, "Dark 3"))[seq_len(n)]
    }
  }

  # Each group's colour; a Guide figure's `s` can bring the project's.
  group_palette <- function(groups, s = NULL, factor_name = s[["group_name"]],
                            factor_levels = strings(s[["group_levels"]])) {
    labels <- levels(groups)
    colours <- figure_group_colours(s, labels, factor_name, factor_levels)
    if (is.null(colours)) colours <- default_group_colours(length(labels))
    stats::setNames(colours, labels)
  }

  sample_groups <- function(samples, s) {
    if (!length(s$groups)) return(NULL)
    group <- pair_side(s$groups, 2L)
    index <- match(samples, pair_side(s$groups, 1L))
    if (all(is.na(index))) return(NULL)
    unassigned <- "No group"
    while (unassigned %in% group) unassigned <- paste0(unassigned, " (unassigned)")
    assigned <- group[index]
    assigned[is.na(index)] <- unassigned
    factor(assigned, levels = intersect(unique(c(strings(s$group_levels), assigned)), assigned))
  }

  # The PCA's shapes (Q1363): each sample's level of the factor Shape by…
  # chose, in its levels' order; NULL: one shape. A sample without one is
  # "No level".
  sample_shapes <- function(samples, s) {
    if (!length(s$shapes)) return(NULL)
    level <- pair_side(s$shapes, 2L)
    index <- match(samples, pair_side(s$shapes, 1L))
    if (all(is.na(index))) return(NULL)
    unassigned <- "No level"
    while (unassigned %in% level) unassigned <- paste0(unassigned, " (unassigned)")
    assigned <- level[index]
    assigned[is.na(index)] <- unassigned
    factor(assigned, levels = intersect(unique(c(strings(s$shape_levels), assigned)), assigned))
  }

  # Filled and outlined shapes that stay apart in grey and for colour-blind
  # readers; more levels than shapes take them again.
  shape_scale <- function(shapes, s) {
    values <- rep_len(c(16, 17, 15, 18, 3, 4, 8, 1, 2, 0, 5, 6), nlevels(shapes))
    ggplot2::scale_shape_manual(values = stats::setNames(values, levels(shapes)),
                                name = plot_group_name(s$shape_name))
  }

  sample_values <- function(tab, s, raw_plot = NULL) {
    samples <- vapply(s$samples, identity, character(1))
    if (length(unique(samples)) < 2L) fail("Choose at least two samples.")
    for (sample in samples) column(tab, sample, "samples", numeric = TRUE)
    x <- as.matrix(tab[samples])
    if (!nrow(x)) skip_figure("Figure skipped because the table has no values to plot.")
    if (any(!is.finite(x))) skip_figure("Figure skipped because the sample columns have missing or invalid values.")
    if (!is.null(raw_plot) && !identical(s$values, "counts")) fail(raw_plot)
    if (is.null(s$values)) fail("Choose whether the sample values are counts, normalized, or already logged.")
    if (s$values == "counts") {
      if (any(x != trunc(x))) fail("These values aren't whole numbers, so they can't be raw counts.")
      if (any(x < 0)) fail("Raw counts cannot be negative.")
      if (is.null(raw_plot)) {
        totals <- colSums(x)
        if (any(totals == 0)) skip_figure("Figure skipped because at least one sample has no counts above zero.")
        x <- log_cpm(x, totals)
      }
    } else if (s$values == "normalized") {
      if (any(x < 0)) fail("Normalized values cannot be negative unless they are already logged.")
      x <- log2(x + 1)
    }
    list(x = x, group = sample_groups(samples, s))
  }

  plot_batch_values <- function(x, s) {
    correction <- s$plot_batch
    if (is.null(correction)) return(list(x = x, note = s$batch_note))
    need_packages("limma")
    model <- de_model(colnames(x), correction$design, list(mode = "model", factor = correction$factor))
    list(x = limma::removeBatchEffect(x, batch = model$batch, design = model$biology),
         note = paste0("Plot values corrected for ", correction$factor))
  }

  plot_title <- function(title, note) if (is.null(note)) title else paste(title, note, sep = "\n")
  plot_group_name <- function(name) if (is.null(name)) "Group" else name

  row_variances <- function(x) {
    # Shift each gene by its first sample so identical values give exactly zero.
    x <- x - x[, 1L]
    rowSums((x - rowMeans(x))^2) / (ncol(x) - 1L)
  }

  z_scores <- function(x) {
    x <- x - rowMeans(x)
    spread <- sqrt(rowSums(x^2) / (ncol(x) - 1L))
    spread[spread == 0] <- 1
    x / spread
  }

  # No text in a figure is bold (Juanjose, 2026-12-07: "全部不要粗体，任何图
  # 都是，粗体不好放文章里", bold is bad for putting figures in a paper).
  # Every figure Sandhill shows or saves is drawn by plain_draw, whatever
  # made it: PubOmixR, scop, pheatmap, ComplexHeatmap or Sandhill itself.
  # Their own code is left as it is.
  plain_face <- function(face) {
    if (is.null(face)) return(face)
    if (is.numeric(face)) {
      face <- unname(face)
      face[face == 2] <- 1
      face[face == 4] <- 3
      return(face)
    }
    face <- as.character(face)
    face[face == "bold"] <- "plain"
    face[face %in% c("bold.italic", "bolditalic")] <- "italic"
    face
  }

  # Plotmath without bold: bold() becomes plain(), bolditalic() italic().
  plain_math <- function(x) {
    if (is.expression(x)) return(as.expression(lapply(x, plain_math)))
    if (!is.call(x)) return(x)
    if (identical(x[[1L]], as.name("bold"))) x[[1L]] <- as.name("plain")
    if (identical(x[[1L]], as.name("bolditalic"))) x[[1L]] <- as.name("italic")
    for (i in seq_along(x)[-1L]) if (is.call(x[[i]])) x[[i]] <- plain_math(x[[i]])
    x
  }

  # A drawing's grobs, every level: their fonts, plotmath labels, and the
  # faces of labels a grob makes as it draws (ggrepel's).
  plain_grob <- function(g) {
    if (inherits(g, "gList")) {
      for (i in seq_along(g)) g[[i]] <- plain_grob(g[[i]])
      return(g)
    }
    if (!inherits(g, "grob")) return(g)
    if (!is.null(g$gp)) {
      if (!is.null(g$gp$font)) g$gp$font <- plain_face(g$gp$font)
      if (!is.null(g$gp$fontface)) g$gp$fontface <- plain_face(g$gp$fontface)
    }
    for (field in c("label", "lab")) {
      if (is.expression(g[[field]]) || is.call(g[[field]])) g[[field]] <- plain_math(g[[field]])
    }
    if (is.data.frame(g$data) && "fontface" %in% names(g$data)) g$data$fontface <- plain_face(g$data$fontface)
    if (inherits(g$grob, "grob")) g$grob <- plain_grob(g$grob)
    if (is.list(g$grobs)) for (i in seq_along(g$grobs)) g$grobs[[i]] <- plain_grob(g$grobs[[i]])
    if (length(g$children)) for (i in seq_along(g$children)) g$children[[i]] <- plain_grob(g$children[[i]])
    g
  }

  # A ggplot's (or each panel of patchwork's) text layers, which ggrepel
  # turns into labels only as it draws.
  plain_layers <- function(plot) {
    if (inherits(plot, "patchwork")) for (i in seq_along(plot)) plain_layers(plot[[i]])
    if (!inherits(plot, "ggplot")) return(invisible(plot))
    for (layer in plot$layers) {
      face <- layer$aes_params$fontface
      if (is.null(face)) face <- layer$geom$default_aes$fontface
      if (is.null(face) || is.call(face)) next
      plain <- plain_face(face)
      if (!identical(plain, face) || !is.null(layer$aes_params$fontface)) layer$aes_params$fontface <- plain
    }
    invisible(plot)
  }

  plain_draw <- function(plot) {
    grob <- if (inherits(plot, "patchwork")) {
      plain_layers(plot)
      patchwork::patchworkGrob(plot)
    } else if (inherits(plot, "ggplot")) {
      plain_layers(plot)
      ggplot2::ggplotGrob(plot)
    } else if (inherits(plot, "grob") || inherits(plot, "gList")) {
      plot
    }
    if (is.null(grob)) return(invisible(print(plot)))
    grid::grid.newpage()
    grid::grid.draw(plain_grob(grob))
    invisible(plot)
  }

  # Z-scores are centred at zero; positive correlations can use their own span.
  unnamed_heatmap <- function(title, facts, render, s) {
    p <- ggplot2::ggplot() +
      ggplot2::annotate("text", x = 0, y = 0, label = "No genes with names are available for this heatmap.") +
      ggplot2::labs(title = title) + ggplot2::theme_void()
    size <- figure_number(s, "text_size")
    if (!is.null(size)) p <- p + ggplot2::theme(plot.title = ggplot2::element_text(size = size))
    render(p)
    list(facts = facts)
  }

  draw_heatmap <- function(x, group, render, labels_row = rownames(x), title, bound = max(1, abs(x)),
                           group_name = NULL, range = NULL, cluster_rows = nrow(x) > 1L,
                           grouped_cols = FALSE, gaps_row = NULL, height = 1200L, s = NULL,
                           show_rownames = TRUE, square_samples = FALSE) {
    colours <- figure_change_colours(s)
    # The figure's text size, from pheatmap's 10 points at Sandhill's 13.
    scale <- if (is.null(figure_number(s, "text_size"))) 1 else figure_number(s, "text_size") / 13
    need_packages("pheatmap")
    factors <- as.list(s[["heatmap_annotations"]])
    groups <- lapply(factors, function(f) {
      sample_groups(colnames(x), list(groups = f$assignments, group_levels = f$levels))
    })
    names(factors) <- names(groups) <- vapply(factors, function(f) f$name, character(1))
    groups <- Filter(Negate(is.null), groups)
    chosen <- length(groups) > 0L
    if (!chosen && !is.null(group)) groups <- setNames(list(group), plot_group_name(group_name))
    if (length(groups)) need_packages("ggsci")
    if (chosen) grouped_cols <- TRUE

    gaps_col <- NULL
    if (grouped_cols && length(groups)) {
      columns <- do.call(base::order, c(unname(groups), list(method = "radix")))
      if (square_samples && chosen) {
        x <- x[columns, columns, drop = FALSE]
        labels_row <- rownames(x)
        cluster_rows <- FALSE
      } else {
        x <- x[, columns, drop = FALSE]
      }
      groups <- lapply(groups, function(group) group[columns])
      gaps_col <- utils::head(cumsum(rle(as.integer(groups[[1L]]))$lengths), -1L)
      if (square_samples && chosen) gaps_row <- gaps_col
    }
    # pheatmap draws annotation columns bottom to top. Put the primary
    # grouping at the top so the bars read in the chosen order.
    bars <- rev(groups)
    annotation <- if (length(bars)) data.frame(bars, check.names = FALSE, row.names = colnames(x))
    bands <- if (chosen) {
      Map(function(group, name) group_palette(group, s, name, strings(factors[[name]]$levels)),
          bars, names(bars))
    } else if (length(bars)) {
      setNames(list(group_palette(bars[[1L]], s, group_name)), names(bars))
    }
    stops <- if (!is.null(colours)) {
      unname(c(colours[["down"]], colours[["down_low"]], "white", colours[["up_low"]], colours[["up"]]))
    } else if (pubomixr_style_loaded()) PubOmixR::pubomixr_palette("continuous") else
      c(change_palette()[["down"]], "#A6CEE3", "white", "#FB9A99", change_palette()[["up"]])
    gradient <- grDevices::colorRampPalette(stops)(100L)
    if (is.null(range)) range <- c(-bound, bound)
    breaks <- seq(range[1L], range[2L], length.out = length(gradient) + 1L)
    p <- pheatmap::pheatmap(x, color = gradient, breaks = breaks,
                            cluster_rows = cluster_rows, cluster_cols = !grouped_cols,
                            gaps_row = gaps_row, gaps_col = gaps_col, annotation_col = annotation,
                            annotation_colors = bands, labels_row = labels_row, main = title,
                            border_color = NA, angle_col = 45, fontsize = 10 * scale,
                            fontsize_row = (if (nrow(x) > 30L) 6 else 9) * scale,
                            show_rownames = show_rownames, silent = TRUE)
    # Without a row tree, the first angled sample label can extend left
    # of the drawing. Give it room when the columns have been reordered.
    figure <- p$gtable
    if (chosen && !cluster_rows) {
      first_label <- grid::textGrob(colnames(x)[1L], rot = 45, gp = grid::gpar(fontsize = 10 * scale))
      matrix_col <- figure$layout$l[match("matrix", figure$layout$name)]
      padding <- grid::unit.pmin(grid::grobWidth(first_label), figure$widths[matrix_col] / 4)
      figure$widths[matrix_col] <- figure$widths[matrix_col] - padding
      figure <- gtable::gtable_add_cols(figure, padding, pos = 0)
    }
    # pheatmap's title is bold; plain_draw, render's, makes it plain.
    render(figure, height = height)
  }

  expression_plots <- function(plot, tab, s, render) {
    raw_plot <- switch(plot, library_sizes = "Library sizes need raw counts.",
                      count_distribution = "The count distribution needs raw counts.", NULL)
    expr <- sample_values(tab, s, raw_plot)
    group <- expr$group
    if (plot == "library_sizes" && !is.null(given_libraries(s, colnames(expr$x)))) {
      full <- given_libraries(s, colnames(expr$x)) / 1e6
      counted <- colSums(expr$x) / 1e6
      d <- data.frame(sample = factor(names(full), levels = names(full)), millions = unname(full),
                      counted = unname(counted[names(full)]))
      if (is.null(group)) d$group <- "all" else d$group <- group
      p <- ggplot2::ggplot(d, ggplot2::aes(x = sample)) +
        ggplot2::scale_y_continuous(labels = decimal_labels) +
        ggplot2::geom_col(ggplot2::aes(y = millions, fill = group), alpha = 0.35) +
        ggplot2::geom_col(ggplot2::aes(y = counted, fill = group)) +
        ggplot2::labs(x = NULL, y = paste0(region_words(s$chip, s$fragments)$Unit, " (millions)"),
                      caption = paste("Darker: the", region_words(s$chip, s$fragments)$pieces, "counted in the",
                                      region_words(s$chip, s$fragments)$consensus))
      p <- if (is.null(group)) p + ggplot2::scale_fill_manual(values = c(all = change_palette(s)[["down"]]), guide = "none") else
        p + plot_scale("fill", groups = group, name = plot_group_name(s$group_name), s = s)
      size <- function(i) list(sample = names(full)[i], millions = unname(full[i]),
                               in_regions = unname(counted[names(full)][i] / full[i]))
      return(finish_plot(p, list(smallest = size(which.min(full)), largest = size(which.max(full))),
                         render, angled_x = TRUE, s = s))
    }
    if (plot == "library_sizes") {
      millions <- colSums(expr$x) / 1e6
      d <- data.frame(sample = factor(names(millions), levels = names(millions)), millions = unname(millions))
      p <- ggplot2::ggplot(d, ggplot2::aes(x = sample, y = millions)) +
        ggplot2::scale_y_continuous(labels = decimal_labels) + ggplot2::labs(x = NULL, y = "Total counts (millions)")
      if (is.null(group)) p <- p + ggplot2::geom_col(fill = change_palette(s)[["down"]]) else {
        d$group <- group
        p <- p + ggplot2::geom_col(data = d, ggplot2::aes(fill = group)) +
          plot_scale("fill", groups = group, name = plot_group_name(s$group_name), s = s)
      }
      size <- function(i) list(sample = names(millions)[i], millions = unname(millions[i]))
      return(finish_plot(p, list(smallest = size(which.min(millions)), largest = size(which.max(millions))),
                         render, angled_x = TRUE, s = s))
    }

    x <- expr$x
    if (plot == "count_distribution") {
      samples <- colnames(x)
      d <- data.frame(sample = factor(rep(samples, each = nrow(x)), levels = samples),
                      count = as.vector(log2(x + 1)))
      p <- ggplot2::ggplot(d, ggplot2::aes(x = sample, y = count)) +
        ggplot2::scale_y_continuous(labels = decimal_labels) +
        ggplot2::labs(title = "Count distribution", x = NULL, y = expression(log[2] * "(raw count + 1)"))
      if (is.null(group)) {
        p <- p + ggplot2::geom_boxplot(fill = change_palette(s)[["down"]], outlier.size = 0.5)
      } else {
        d$group <- rep(group, each = nrow(x))
        p <- p + ggplot2::geom_boxplot(data = d, ggplot2::aes(fill = group), outlier.size = 0.5) +
          plot_scale("fill", groups = group, name = plot_group_name(s$group_name), s = s)
      }
      return(finish_plot(p, list(genes = nrow(x), samples = ncol(x)), render, angled_x = TRUE, s = s))
    }
    if (plot == "gene_by_group") {
      genes <- as.character(column(tab, s$gene, "gene names"))
      if (is.null(s$show_gene) || !nzchar(s$show_gene)) fail("Choose a gene to show.")
      labels <- gene_labels(tab, s, seq_along(genes))
      row <- find_gene(s$show_gene, labels, genes)
      if (is.na(row)) fail(paste0("Could not find the gene '", s$show_gene, "'."))
      label <- if (is.null(group)) "Sample" else plot_group_name(s$group_name)
      if (is.null(group)) group <- factor(colnames(x), levels = colnames(x))
      d <- data.frame(group = group, value = unname(x[row, ]))
      by_group <- split(d$value, d$group)
      means <- data.frame(group = factor(names(by_group), levels(group)), mean = vapply(by_group, mean, numeric(1)),
                          n = lengths(by_group))
      axis_label <- switch(s$values, counts = expression(log[2] * "(counts per million + 1)"),
                           normalized = expression(log[2] * "(expression + 1)"),
                           logged = "Logged expression")
      p <- ggplot2::ggplot(d, ggplot2::aes(x = group, y = value)) +
        ggplot2::scale_y_continuous(labels = decimal_labels) +
        ggplot2::geom_col(data = means, ggplot2::aes(y = mean, fill = group), width = 0.65, alpha = 0.55) +
        ggplot2::geom_point(position = ggplot2::position_jitter(width = 0.12, height = 0, seed = 42L), size = 2) +
        plot_scale("fill", groups = group, guide = "none", s = s) +
        ggplot2::labs(x = label, y = axis_label, title = labels[row])
      facts <- list(gene = labels[row], means = lapply(seq_len(nrow(means)), function(i) {
        list(group = as.character(means$group[i]), mean = means$mean[i], n = means$n[i])
      }))
      return(finish_plot(p, facts, render, angled_x = TRUE))
    }

    corrected <- plot_batch_values(x, s)
    x <- corrected$x
    variance <- row_variances(x)
    if (plot == "correlation") {
      varying <- x[variance > 0, , drop = FALSE]
      if (nrow(varying) < 2L) skip_figure("Sample correlation skipped because fewer than two genes vary across samples.")
      if (any(apply(varying, 2L, function(col) all(col == col[1L])))) {
        skip_figure("Sample correlation skipped because at least one sample has no variation across genes.")
      }
      r <- stats::cor(varying)
      pairs <- which(lower.tri(r), arr.ind = TRUE)
      i <- which.min(r[pairs])
      # All above 0, as samples of one experiment usually are: the scale
      # runs from the lowest correlation (down to the next 0.05) to 1.
      low <- floor(min(r) * 20) / 20
      draw_heatmap(r, group, render, title = plot_title("Sample correlation", corrected$note), group_name = s$group_name,
                   bound = 1, range = if (low >= 0 && low < 1) c(low, 1), s = s, square_samples = TRUE)
      return(list(facts = list(lowest = list(a = colnames(r)[pairs[i, 2L]], b = colnames(r)[pairs[i, 1L]],
                                             r = round(r[pairs[i, , drop = FALSE]], 3L)), batch = corrected$note)))
    }

    ranked <- order(variance, decreasing = TRUE)
    if (plot == "variable_heatmap") {
      selected <- utils::head(named_heatmap_rows(tab, s, ranked), 50L)
      title <- plot_title(if (isTRUE(s$regions)) paste("Most variable", region_words(s$chip)$regions)
                          else "Most variable genes", corrected$note)
      if (!length(selected)) return(unnamed_heatmap(title, list(genes = 0L, samples = ncol(x)), render, s))
      draw_heatmap(z_scores(x[selected, , drop = FALSE]), group, render,
                   labels_row = gene_labels(tab, s, selected), title = title,
                   group_name = s$group_name, s = s)
      return(list(facts = list(genes = length(selected), samples = ncol(x), batch = corrected$note)))
    }

    selected <- utils::head(ranked, 500L)
    if (length(selected) < 2L || !any(variance > 0)) {
      skip_figure("PCA skipped because it needs at least two genes and some variation across samples.")
    }
    pc <- stats::prcomp(t(x[selected, , drop = FALSE]), rank. = 2L)
    percent <- round(100 * pc$sdev[1:2]^2 / sum(pc$sdev^2), 1L)
    d <- data.frame(sample = colnames(x), pc1 = pc$x[, 1L], pc2 = pc$x[, 2L])
    limits <- range(c(d$pc1, d$pc2))
    p <- ggplot2::ggplot(d, ggplot2::aes(x = pc1, y = pc2)) +
      ggplot2::scale_x_continuous(labels = decimal_labels) + ggplot2::scale_y_continuous(labels = decimal_labels) +
      ggplot2::coord_fixed(xlim = limits, ylim = limits) +
      ggplot2::labs(x = sprintf("PC1 (%.1f%%)", percent[1L]), y = sprintf("PC2 (%.1f%%)", percent[2L]), subtitle = corrected$note)
    # The figure's options: dots, sample names, a title, the text size.
    dots <- figure_text(s, "dots")
    dot_size <- if (length(dots) && dots[1L] == "large") 4 else 2.6
    # Coloured by one factor, its dots shaped by another when Shape by…
    # chose one (Q1363).
    shape <- sample_shapes(d$sample, s)
    if (!is.null(shape)) d$shape <- shape
    if (is.null(group)) {
      p <- p + if (is.null(shape)) ggplot2::geom_point(colour = change_palette(s)[["down"]], size = dot_size) else
        ggplot2::geom_point(data = d, ggplot2::aes(shape = shape), colour = change_palette(s)[["down"]], size = dot_size)
    } else {
      d$group <- group
      p <- p + ggplot2::geom_point(data = d, if (is.null(shape)) ggplot2::aes(colour = group) else
        ggplot2::aes(colour = group, shape = shape), size = dot_size) +
        plot_scale("colour", groups = group, name = plot_group_name(s$group_name), s = s)
    }
    if (!is.null(shape)) p <- p + shape_scale(shape, s)
    if (!isFALSE(as.logical(unlist(figure_value(s, "sample_names")))[1L])) {
      text_size <- figure_number(s, "text_size")
      p <- p + ggrepel::geom_text_repel(ggplot2::aes(label = sample), max.overlaps = Inf, seed = 42L,
                                        size = if (is.null(text_size)) 3 else 3 * text_size / 13)
    }
    own_title <- figure_text(s, "title")
    if (length(own_title) && nzchar(own_title[1L])) p <- p + ggplot2::labs(title = own_title[1L])
    finish_plot(p, list(pc1 = percent[1L], pc2 = percent[2L], genes = length(selected), batch = corrected$note), render,
                s = s)
  }

  enrich_plots <- function(plot, tab, s, render) {
    terms <- as.character(column(tab, s$term, "term names"))
    padj <- column(tab, s$padj, "adjusted p-values", numeric = TRUE)
    if (any(padj[is.finite(padj)] < 0 | padj[is.finite(padj)] > 1)) fail("Adjusted p-values must be between 0 and 1.")
    valid <- which(is.finite(padj) & !is.na(terms) & nzchar(terms))
    rows <- utils::head(valid[order(padj[valid])], 20L)
    if (!length(rows)) skip_figure("Enrichment figure skipped because no terms have both a name and an adjusted p-value.")
    shown <- length(rows)
    d <- data.frame(term = rev(seq_len(shown)), padj = padj[rows])
    labels <- vapply(terms[rows], function(term) paste(strwrap(term, width = 32L), collapse = "\n"), character(1))
    p <- ggplot2::ggplot(d, ggplot2::aes(y = term)) +
      ggplot2::scale_y_continuous(breaks = d$term, labels = labels) + ggplot2::labs(y = NULL) +
      # PubOmixR's light bands behind every other term.
      lapply(seq(1L, shown, by = 2L), function(i) {
        ggplot2::annotate("rect", xmin = -Inf, xmax = Inf, ymin = i - 0.5, ymax = i + 0.5,
                          fill = "grey93", colour = NA, alpha = 0.5)
      })
    if (plot == "enrich_bar") {
      d$significance <- -log10(pmax(d$padj, 1e-300))
      p <- p + ggplot2::geom_col(data = d, ggplot2::aes(x = significance), fill = change_palette()[["up"]], width = 0.7, orientation = "y") +
        ggplot2::scale_x_continuous(labels = decimal_labels) +
        ggplot2::labs(x = expression(-log[10] ~ "adjusted p-value"))
    } else {
      count <- column(tab, s$count, "gene counts", optional = TRUE, numeric = TRUE)[rows]
      ratio <- column(tab, s$ratio, "gene ratios", optional = TRUE)[rows]
      if (!is.null(ratio) && !is.numeric(ratio)) {
        parts <- regmatches(ratio, regexec("^\\s*([0-9]+)\\s*/\\s*([0-9]+)\\s*$", ratio, perl = TRUE))
        ratio <- vapply(parts, function(part) if (length(part)) as.numeric(part[2L]) / as.numeric(part[3L]) else NA_real_, numeric(1))
      }
      if (!is.null(count) && any(!is.finite(count) | count < 0)) fail("The top terms need valid gene counts.")
      if (!is.null(ratio) && all(is.finite(ratio) & ratio >= 0)) {
        d$value <- ratio
        axis_label <- "Gene ratio"
      } else if (!is.null(count)) {
        d$value <- count
        axis_label <- "Gene count"
      } else if (!is.null(ratio)) fail("The top terms need valid gene ratios.") else fail("Choose a column for gene counts or gene ratios.")
      # PubOmixR's dot plot: circles outlined in black, filled from red
      # (most significant) to white.
      if (is.null(count)) {
        p <- p + ggplot2::geom_point(data = d, ggplot2::aes(x = value, fill = pmax(padj, 1e-300)), size = 4,
                                     shape = 21, colour = "black", stroke = 0.5)
      } else {
        d$count <- count
        p <- p + ggplot2::geom_point(data = d, ggplot2::aes(x = value, fill = pmax(padj, 1e-300), size = count),
                                     shape = 21, colour = "black", stroke = 0.5) +
          ggplot2::scale_size_continuous(name = "Gene count", range = c(3, 8))
      }
      # Its bar's ticks never touch at the 13 points finish_plot draws it.
      p <- p + ggplot2::scale_fill_gradientn(name = "Adjusted p-value", colours = c(change_palette()[["up"]], "#FFFFFF"),
                                             trans = "log10", guide = ggplot2::guide_colourbar(reverse = TRUE),
                                             breaks = bar_breaks(), labels = p_value_labels) +
        ggplot2::scale_x_continuous(labels = decimal_labels, expand = ggplot2::expansion(mult = c(0.12, 0.15))) +
        ggplot2::labs(x = axis_label)
    }
    finish_plot(p, list(terms = length(terms), shown = shown, top = I(utils::head(terms[rows], 3L))),
                render, legend = "right")
  }

  # The quality step's checks (docs/design/guided-analysis-plan.md, 3.3),
  # each a warning, never a stop.
  log_cpm <- function(x, totals = colSums(x)) log2(sweep(x, 2L, totals / 1e6, "/") + 1)

  # NULL means there were too few groups, replicates or variable genes for
  # this diagnostic. An empty character vector means no sample was flagged.
  group_similarity <- function(logged, groups, top) {
    sizes <- table(groups)
    compared <- which(!is.na(groups) & groups %in% names(sizes)[sizes >= 2L])
    if (length(unique(groups[compared])) < 2L || length(top) < 2L) return(NULL)
    r <- suppressWarnings(stats::cor(logged[top, , drop = FALSE]))
    warnings <- character()
    for (i in compared) {
      own <- setdiff(compared[groups[compared] == groups[i]], i)
      others <- setdiff(unique(groups[compared]), groups[i])
      near <- vapply(others, function(g) mean(r[i, compared[groups[compared] == g]], na.rm = TRUE), numeric(1))
      near[!is.finite(near)] <- -Inf
      alike <- mean(r[i, own], na.rm = TRUE)
      if (is.finite(alike) && max(near) > alike) {
        warnings <- c(warnings, paste0(colnames(logged)[i], " is more like the ", others[which.max(near)],
                                       " samples than the other ", groups[i], " samples."))
      }
    }
    warnings
  }

  # Each sample's library size given with the request (ATAC-seq's usable
  # fragments, from the hand-over), else NULL.
  # Each sample's E. coli spike-in read pairs from the hand-over's second
  # column (CUT&RUN and CUT&Tag with E. coli DNA named; Q1218), as
  # DiffBind's spike-in normalisation uses them.
  spike_libraries <- function(s, samples) {
    if (is.null(s$library_sizes) || !file.exists(s$library_sizes))
      fail("The library sizes are missing. Find the peaks again.")
    given <- utils::read.table(s$library_sizes, sep = "\t", header = TRUE, quote = "", comment.char = "",
                               stringsAsFactors = FALSE)
    if (is.null(given$spike_in_reads))
      fail("This run counted no E. coli spike-in reads. Choose Usable fragments under Change….")
    sizes <- stats::setNames(as.numeric(given$spike_in_reads), as.character(given$sample))
    missing <- setdiff(samples, names(sizes))
    if (length(missing)) fail(paste0("The spike-in reads of ", missing[1L], " are missing. Find the peaks again."))
    sizes <- sizes[samples]
    none <- names(sizes)[!is.finite(sizes) | sizes <= 0]
    if (length(none)) fail(paste0(none[1L], " has no E. coli spike-in reads to normalise by. Choose Usable fragments under Change…, or Find the Peaks Again by Sample Size."))
    sizes
  }

  given_libraries <- function(s, samples) {
    if (is.null(s$library_sizes)) return(NULL)
    if (!file.exists(s$library_sizes)) fail("The library sizes are missing. Find the peaks again.")
    given <- utils::read.table(s$library_sizes, sep = "\t", header = TRUE, quote = "", comment.char = "",
                               stringsAsFactors = FALSE)
    sizes <- stats::setNames(as.numeric(given$usable_fragments), as.character(given$sample))
    missing <- setdiff(samples, names(sizes))
    if (length(missing)) fail(paste0("The library size of ", missing[1L], " is missing. Find the peaks again."))
    sizes <- sizes[samples]
    if (any(!is.finite(sizes) | sizes <= 0)) fail("Every library size must be above zero.")
    sizes
  }

  quality_checks <- function(request) {
    s <- request$settings
    samples <- strings(s$samples)
    if (length(samples) < 2L || anyDuplicated(samples)) fail("Choose at least two different samples.")
    tab <- get_table(request$table)
    for (sample in samples) column(tab, sample, "samples", numeric = TRUE)
    x <- as.matrix(tab[samples])
    if (!nrow(x)) fail("The table has no genes.")
    if (any(!is.finite(x) | x < 0 | x != trunc(x))) {
      fail("The quality check needs raw counts: nonnegative whole numbers with no missing values.")
    }
    totals <- colSums(x)
    if (any(totals == 0)) fail("Each sample needs at least one count above zero.")
    libraries_given <- given_libraries(s, samples)
    unit <- if (is.null(libraries_given)) "reads" else region_words(s$chip, s$fragments)$unit
    millions <- unname(if (is.null(libraries_given)) totals else libraries_given) / 1e6
    reads <- function(m) if (m >= 0.1) sprintf("%.1f", m) else format(signif(m, 2L), scientific = FALSE)
    middle <- stats::median(millions)
    checks <- list()
    add <- function(outcome, text) checks[[length(checks) + 1L]] <<- list(outcome = outcome, text = text)
    small <- which(millions < middle / 3)
    for (i in small) {
      add("warning", paste0(samples[i], "'s library is small: ", reads(millions[i]),
                            " million ", unit, ", against a median of ", reads(middle), " million."))
    }
    if (!length(small)) {
      add("pass", paste0("Library sizes are similar: ", reads(min(millions)), " to ",
                         reads(max(millions)), " million ", unit, "."))
    }

    # The same 500 genes as the PCA plot: the most variable log2 counts per
    # million over every sample.
    groups <- if (length(s$groups)) pair_side(s$groups, 2L)[match(samples, pair_side(s$groups, 1L))] else
      rep(NA_character_, length(samples))
    logged <- log_cpm(x, totals)
    variance <- row_variances(logged)
    top <- utils::head(order(variance, decreasing = TRUE), 500L)
    top <- top[variance[top] > 0]
    warnings <- group_similarity(logged, groups, top)
    for (text in warnings) add("warning", text)
    if (!is.null(warnings) && !length(warnings)) add("pass", "Each sample is most like its own group.")
    libraries <- Map(function(sample, m) list(sample = sample, millions = m), samples, millions, USE.NAMES = FALSE)
    feature <- if (is.null(libraries_given)) "genes" else region_words(s$chip)$regions
    methods <- paste0(if (is.null(libraries_given)) "Library sizes are the sums of each sample's raw counts. " else
                        paste0("Library sizes are each sample's ", region_words(s$chip, s$fragments)$unit,
                               " after nf-core's filters; the part counted in the ", region_words(s$chip)$consensus,
                               " is drawn inside each bar. "),
                      "The count distribution shows log2(raw count + 1) across ", feature, " for each sample. Samples were compared by the ",
                      "Pearson correlation of log2 counts per million (+1) over the ", length(top),
                      " most variable ", feature, ".")
    list(facts = list(checks = I(checks), libraries = I(libraries), methods = methods))
  }

  # Find Enriched Pathways (Juanjose, 2026-11-21; docs/design/pubomixr-plan.md):
  # PubOmixR's runEnrichment with the user's method, gene sets and cutoffs.

  # The gene sets to test (QuickGeneSets): what PubOmixR calls them, the
  # label of the results' source column, the stem of their saved file, their
  # name in messages and what the methods call them. `words` names them as
  # the Pathways page does, for the figures (Juanjose, 2026-12-16, P4).
  gene_sets <- function(sets) {
    switch(sets,
      go_bp = list(geneset = "GO", sub = "BP", label = "GO:BP", stem = "go-bp", name = "GO biological process",
                   words = "GO biological process", what = "Gene Ontology biological process terms"),
      go_cc = list(geneset = "GO", sub = "CC", label = "GO:CC", stem = "go-cc", name = "GO cellular component",
                   words = "GO cellular component", what = "Gene Ontology cellular component terms"),
      go_mf = list(geneset = "GO", sub = "MF", label = "GO:MF", stem = "go-mf", name = "GO molecular function",
                   words = "GO molecular function", what = "Gene Ontology molecular function terms"),
      kegg = list(geneset = "KEGG", sub = "pathway", label = "KEGG", stem = "kegg", name = "KEGG",
                  words = "KEGG pathways", what = "KEGG pathways"),
      reactome = list(geneset = "Reactome", label = "Reactome", stem = "reactome", name = "Reactome",
                      words = "Reactome", what = "Reactome pathways"),
      wiki_pathways = list(geneset = "WikiPathways", label = "WikiPathways", stem = "wikipathways",
                           words = "WikiPathways", name = "WikiPathways", what = "WikiPathways pathways"),
      # PubOmixR's TRANSFAC for clusterProfiler and fgsea: MSigDB's
      # transcription factor targets from GTRD.
      transfac = list(geneset = "TRANSFAC", label = "TRANSFAC", stem = "transfac", name = "TRANSFAC",
                      words = "Transcription factor targets",
                      what = "transcription factor targets from MSigDB (collection C3, TFT:GTRD)"),
      gmt = list(gmt = TRUE),
      fail("Choose the gene sets to test."))
  }

  # A database's gene sets for `organism`, as PubOmixR fetches them, in gene
  # symbols: one row per term ID, its name and a gene. Entrez IDs are mapped
  # to symbols with the organism package. geneset downloads into a folder
  # of its own, removed afterwards: the saved GMT file is the copy kept.
  download_gene_sets <- function(info, organism, org) {
    if (info$geneset == "TRANSFAC") {
      found <- msigdbr::msigdbr(species = switch(organism, human = "Homo sapiens", mouse = "Mus musculus"),
                                collection = "C3", subcollection = "TFT:GTRD")
      return(data.frame(id = found$gs_id, name = found$gs_name, gene = found$gene_symbol))
    }
    dir <- tempfile("sandhill-genesets-")
    on.exit(unlink(dir, recursive = TRUE))
    got <- switch(info$geneset,
      GO = geneset::getGO(org = organism, ont = tolower(info$sub), data_dir = dir),
      KEGG = geneset::getKEGG(org = switch(organism, human = "hsa", mouse = "mmu"), category = "pathway",
                              data_dir = dir),
      Reactome = geneset::getReactome(org = organism, data_dir = dir),
      WikiPathways = geneset::getWiki(org = organism, data_dir = dir))
    id <- as.character(got$geneset$id)
    gene <- as.character(got$geneset$gene)
    if (info$geneset != "GO") {
      symbols <- AnnotationDbi::mapIds(getExportedValue(org, org), keys = unique(gene), keytype = "ENTREZID",
                                       column = "SYMBOL", multiVals = "first")
      gene <- unname(symbols[gene])
    }
    data.frame(id = id, name = got$geneset_name$name[match(id, got$geneset_name$id)], gene = gene)
  }

  # Every run reads the same gene sets: they stay in the results folder
  # also when a run writes its own files beside it first.
  genesets_folder <- function(request, results) {
    if (is.null(request$kept_genesets)) file.path(results, "genesets") else request$kept_genesets
  }

  # A database's gene sets, downloaded once into the results folder as
  # genesets/<source>-<organism>-<date>.gmt in gene symbols, each line the
  # term's readable name (unique), then its ID, so later runs and the
  # report test the same sets, offline. The newest saved file is used.
  saved_gene_sets <- function(info, organism, org, folder, offline) {
    pattern <- paste0("^", info$stem, "-", organism, "-([0-9]{4}-[0-9]{2}-[0-9]{2})\\.gmt$")
    saved <- sort(list.files(folder, pattern = pattern), decreasing = TRUE)
    if (length(saved)) {
      return(list(file = file.path(folder, saved[1L]), date = sub(pattern, "\\1", saved[1L]), downloaded = FALSE))
    }
    need_packages(if (info$geneset == "TRANSFAC") "msigdbr" else c("geneset", if (info$geneset != "GO") c("AnnotationDbi", org)))
    found <- tryCatch(suppressMessages(download_gene_sets(info, organism, org)),
                      error = function(e) fail(paste0("Downloading the ", info$name, " gene sets needs internet. ", offline)))
    found <- found[!is.na(found$id) & nzchar(found$id) & !is.na(found$gene) & nzchar(found$gene), , drop = FALSE]
    if (!nrow(found)) fail(paste0("No ", info$name, " gene sets were found for ", organism, "."))
    genes <- lapply(split(found$gene, found$id), function(g) sort(unique(g)))
    id <- names(genes)
    name <- trimws(gsub("[\t\r\n]+", " ", found$name[match(id, found$id)]))
    unnamed <- is.na(name) | !nzchar(name)
    name[unnamed] <- id[unnamed]
    twice <- name %in% name[duplicated(name)]
    name[twice] <- paste0(name[twice], " (", id[twice], ")")
    date <- format(Sys.Date())
    if (!dir.exists(folder)) dir.create(folder, recursive = TRUE)
    file <- file.path(folder, paste0(info$stem, "-", organism, "-", date, ".gmt"))
    part <- paste0(file, ".part")
    on.exit(unlink(part))
    written <- tryCatch({
      writeLines(paste(name, id, vapply(genes, paste, character(1), collapse = "\t"), sep = "\t"), part)
      file.rename(part, file)
    }, error = function(e) FALSE)
    if (!isTRUE(written)) fail("Could not save the gene sets in the results folder.")
    list(file = file, date = date, downloaded = TRUE)
  }

  # The second column of a GMT file by term name: the term IDs, in the
  # gene sets Sandhill saves.
  gmt_ids <- function(file) {
    parts <- strsplit(readLines(file, warn = FALSE), "\t", fixed = TRUE)
    parts <- parts[lengths(parts) > 1L]
    stats::setNames(vapply(parts, `[`, character(1), 2L), vapply(parts, `[`, character(1), 1L))
  }

  # A results table as written: a plain data frame, list columns (gost's
  # parents, fgsea's leading edge) as "/"-joined text.
  flat_table <- function(df) {
    df <- as.data.frame(df, stringsAsFactors = FALSE)
    for (name in names(df)) {
      if (is.list(df[[name]])) {
        df[[name]] <- vapply(df[[name]], function(x) paste(as.character(unlist(x)), collapse = "/"), character(1))
      }
    }
    rownames(df) <- NULL
    df
  }

  # The columns each method gives, for a table without results.
  no_terms <- function(method) {
    text <- character()
    number <- numeric()
    whole <- integer()
    switch(method,
      clusterProfiler = data.frame(term_id = text, term_name = text, GeneRatio = text, BgRatio = text,
                                   RichFactor = number, FoldEnrichment = number, zScore = number, pvalue = number,
                                   p.adjust = number, qvalue = number, geneID = text, Count = whole, source = text,
                                   check.names = FALSE),
      gost = data.frame(query = text, significant = logical(), p_value = number, term_size = whole,
                        query_size = whole, intersection_size = whole, precision = number, recall = number,
                        term_id = text, source = text, term_name = text, effective_domain_size = whole,
                        source_order = whole, parents = text),
      fgsea = data.frame(pathway = text, term_id = text, source = text, term_name = text, pval = number,
                         padj = number, log2err = number, ES = number, NES = number, size = whole,
                         leadingEdge = text))
  }

  # Enrichment of a differential expression results table: over-
  # representation of the genes higher and lower, tested apart against
  # every gene tested, or GSEA of every gene ranked by its fold change's
  # sign and p-value.
  enrich <- function(request) {
    s <- request$settings
    choices <- s$choices
    method <- switch(choices$method, cluster_profiler = "clusterProfiler", g_profiler = "gost", fgsea = "fgsea",
                     fail("Choose clusterProfiler, g:Profiler or fgsea."))
    gsea <- method == "fgsea"
    regions <- !is.null(s$regions)
    if (regions && gsea) fail("GSEA needs a ranking of genes, which regions don't give. Choose over-representation.")
    org <- switch(s$organism, human = "org.Hs.eg.db", mouse = "org.Mm.eg.db",
                  fail("Pathways are available for human and mouse genes only."))
    info <- gene_sets(choices$sets)
    own_gmt <- isTRUE(info$gmt)
    # GO for clusterProfiler's over-representation comes from the organism
    # package, and g:Profiler has its own; the rest are downloaded once.
    download <- !own_gmt && method != "gost" && (gsea || info$geneset != "GO")
    org_go <- !own_gmt && method == "clusterProfiler" && info$geneset == "GO"
    tables <- strings(s$tables)
    if (length(tables) != if (gsea) 1L else 2L) fail("Over-representation makes two tables and GSEA one.")
    p_cutoff <- if (is.null(s$cutoffs$padj)) 0.05 else s$cutoffs$padj
    lfc <- if (is.null(s$cutoffs$lfc)) 1 else s$cutoffs$lfc
    if (lfc < 0 || p_cutoff < 0 || p_cutoff > 1) fail("Choose a nonnegative fold change and an adjusted p-value between 0 and 1.")
    term_padj <- if (is.null(choices$term_padj)) 0.05 else choices$term_padj
    min_size <- if (is.null(choices$min_size)) 10L else as.integer(choices$min_size)
    max_size <- if (is.null(choices$max_size)) 500L else as.integer(choices$max_size)
    if (term_padj <= 0 || term_padj > 1) fail("Choose an adjusted p-value cutoff for terms between 0 and 1.")
    if (min_size < 1L || min_size > max_size) fail("Choose gene set sizes of at least 1, the smallest no larger than the largest.")
    simplify <- isTRUE(choices$simplify) && org_go
    gmt <- if (own_gmt) choices$gmt
    if (own_gmt && (is.null(gmt) || !file.exists(gmt))) fail("Choose a GMT file of gene symbols.")
    tab <- get_table(request$table)
    pvalue <- column(tab, s$pvalue, "p-values", optional = TRUE, numeric = TRUE)
    if (gsea && is.null(pvalue)) fail("The results table has no raw p-value column. GSEA needs raw p-values to rank genes.")
    # The organism package for GO with clusterProfiler and for gene symbols;
    # saved_gene_sets asks for its own when it downloads.
    need_packages(unique(c("PubOmixR", "tibble", if (org_go || s$ids != "symbol") org,
                           if (s$ids != "symbol") "AnnotationDbi",
                           switch(method, clusterProfiler = "clusterProfiler", gost = "gprofiler2", fgsea = "fgsea"),
                           # PubOmixR reads GMT files with fgsea.
                           if (method != "gost" && (own_gmt || download)) "fgsea")))

    ids <- trimws(as.character(column(tab, s$gene, "gene IDs")))
    fc <- column(tab, s$fc, "fold change", numeric = TRUE)
    padj <- column(tab, s$padj, "adjusted p-values", numeric = TRUE)
    symbol <- if (s$ids == "symbol") ids else {
      keytype <- switch(s$ids, ensembl = "ENSEMBL", entrez = "ENTREZID",
                        fail("Choose whether the gene IDs are Ensembl, Entrez or gene symbols."))
      if (keytype == "ENSEMBL") ids <- sub("\\.[0-9]+$", "", ids)
      first_symbols(id_symbols(org, keytype, ids), ids)
    }
    # Tested: a fold change and an adjusted p-value, and for GSEA a p-value.
    tested <- is.finite(fc) & is.finite(padj)
    if (gsea) tested <- tested & is.finite(pvalue)
    if (any(padj[tested] < 0 | padj[tested] > 1)) fail("Adjusted p-values must be between 0 and 1.")
    if (gsea && any(pvalue[tested] < 0 | pvalue[tested] > 1)) fail("P-values must be between 0 and 1.")
    named <- !is.na(symbol) & nzchar(symbol)
    no_symbol <- sum(tested & !named)
    region_lists <- NULL
    if (regions) {
      # The genes nearest to opened regions and to closed regions, each run
      # apart, against every gene nearest to a tested region; a gene near
      # both is in both lists. Only regions at promoters, when asked.
      place <- as.character(column(tab, s$regions$place, "the regions' places"))
      used <- tested & named & (!isTRUE(s$regions$promoters_only) | (!is.na(place) & place == "Promoter"))
      universe_regions <- unique(symbol[used])
      if (!length(universe_regions)) fail("No tested region has a nearest gene with a symbol. Run Nearby genes again.")
      changed_list <- function(sign) unique(symbol[used & padj < p_cutoff & sign * fc > lfc])
      as_input <- function(genes, sign) data.frame(symbol = universe_regions,
                                                  log2FoldChange = ifelse(universe_regions %in% genes, sign * (lfc + 1), 0),
                                                  padj = ifelse(universe_regions %in% genes, 0, 1), stringsAsFactors = FALSE)
      region_lists <- list(up = changed_list(1), down = changed_list(-1))
      region_inputs <- list(up = as_input(region_lists$up, 1), down = as_input(region_lists$down, -1))
      no_symbol <- sum(tested & !named)
    }
    input <- data.frame(symbol = symbol, log2FoldChange = fc, padj = padj, stringsAsFactors = FALSE)
    if (!is.null(pvalue)) input$pvalue <- pvalue
    if (is.numeric(tab[["baseMean"]])) input$baseMean <- tab[["baseMean"]]
    input <- input[tested & named, , drop = FALSE]
    # One row per symbol, the smallest adjusted p kept, as PubOmixR does.
    input <- input[order(input$padj), , drop = FALSE]
    input <- input[!duplicated(input$symbol), , drop = FALSE]
    rownames(input) <- NULL
    if (!nrow(input)) fail("No genes have a gene symbol and the values enrichment needs.")
    universe <- input$symbol
    up_genes <- sum(input$padj < p_cutoff & input$log2FoldChange > lfc)
    down_genes <- sum(input$padj < p_cutoff & input$log2FoldChange < -lfc)
    if (regions) {
      universe <- universe_regions
      up_genes <- length(region_lists$up)
      down_genes <- length(region_lists$down)
    }

    label <- if (own_gmt) basename(gmt) else info$label
    saved <- NULL
    if (download) {
      offline <- if (gsea) "Over-representation with clusterProfiler on GO biological process works offline." else
        "GO biological process works offline."
      saved <- saved_gene_sets(info, s$organism, org, genesets_folder(request, s$directory), offline)
      gmt <- saved$file
    }
    args <- list(input, method = method, species = s$organism, split_by_direction = TRUE, simplify = simplify,
                 lfc_col = "log2FoldChange", padj_col = "padj", pvalue_col = "pvalue", gene_col = "symbol",
                 DEG_lfc_threshold = lfc, DEG_padj_threshold = p_cutoff, enrichment_p = "padj",
                 enrichment_p_cutoff = term_padj, minGSSize = min_size, maxGSSize = max_size)
    if (is.null(gmt)) {
      args$geneset <- info$geneset
      args$subcategory <- info$sub
    } else {
      args$gmt_file <- gmt
    }
    # The background, every gene tested: PubOmixR's universe argument (since
    # 83d4c44) for clusterProfiler; gost's own custom_bg for g:Profiler, which
    # a copy installed before that commit also passes on.
    if (method == "clusterProfiler") args$universe <- universe
    if (method == "gost") args$custom_bg <- universe
    if (gsea) set.seed(1)
    enrichment <- function(args) {
      if (method == "gost") {
        tryCatch(suppressMessages(do.call(PubOmixR::runEnrichment, args)),
                 error = function(e) fail(paste0("g:Profiler couldn't be reached (it needs internet): ", conditionMessage(e))))
      } else suppressMessages(do.call(PubOmixR::runEnrichment, args))
    }
    res <- if (regions) {
      # Each list on its own, so a gene near both an opened and a closed
      # region counts in both.
      one <- function(side) {
        side_args <- args
        side_args[[1L]] <- region_inputs[[side]]
        if (!length(region_lists[[side]])) return(NULL)
        enrichment(side_args)[[side]]
      }
      list(up = one("up"), down = one("down"))
    } else enrichment(args)
    if (gsea && is.null(res)) fail(paste0("No gene sets were found in ", label, "."))
    if (is.null(res)) res <- list(up = NULL, down = NULL)

    # Readable sources, and the term IDs of the gene sets Sandhill saved.
    term_ids <- if (!is.null(saved)) gmt_ids(saved$file)
    relabel <- function(df, key) {
      if (is.null(df) || !nrow(df)) return(df)
      df$source <- rep(label, nrow(df))
      if (!is.null(term_ids)) df$term_id <- unname(term_ids[df[[key]]])
      df
    }
    if (gsea) {
      res$result <- relabel(res$result, "pathway")
    } else {
      for (side in c("up", "down")) {
        if (method == "gost") {
          if (!is.null(res[[side]]$result)) res[[side]]$result <- relabel(res[[side]]$result, "term_id")
        } else if (!is.null(res[[side]])) {
          res[[side]] <- relabel(res[[side]], "term_id")
        }
      }
    }
    found <- function(x) if (method == "gost") x$result else x
    written <- function(df, other) {
      if (!is.null(df) && nrow(df)) return(flat_table(df))
      if (!is.null(other) && nrow(other)) return(flat_table(other[0L, , drop = FALSE]))
      no_terms(method)
    }
    out <- if (gsea) list(written(res$result, NULL)) else
      list(written(found(res$up), found(res$down)), written(found(res$down), found(res$up)))

    if (!dir.exists(s$directory)) dir.create(s$directory, recursive = TRUE)
    save <- function(name, df) {
      tryCatch(utils::write.csv(df, file.path(s$directory, paste0(name, ".csv")), row.names = FALSE, na = ""),
               error = function(e) fail("Could not write the pathway table to the results folder."))
      describe_table(name, df)
    }
    # Its plots say “More open in” for an ATAC-seq study's regions, and
    # name the gene sets in words.
    attr(res, "sets_words") <- if (own_gmt) basename(gmt) else info$words
    if (regions) attr(res, "regions") <- TRUE
    if (regions) attr(res, "chip") <- isTRUE(s$regions$chip)
    assign(s$object, res, envir = .GlobalEnv)
    # Read back, as R says nothing when the disk is full at the very end.
    tryCatch({
      object_file <- file.path(s$directory, paste0(s$object, ".rds"))
      saveRDS(res, object_file)
      invisible(readRDS(object_file))
    }, error = function(e) fail(paste0("Could not save the enrichment result to the results folder: ", conditionMessage(e))))
    saved_tables <- Map(save, tables, out, USE.NAMES = FALSE)

    count <- function(n) format(n, big.mark = ",", scientific = FALSE, trim = TRUE)
    genes <- function(n) paste(count(n), if (n == 1) "gene" else "genes")
    version <- function(pkg) paste(pkg, utils::packageVersion(pkg))
    pubomixr <- version("PubOmixR")
    sha <- utils::packageDescription("PubOmixR")$RemoteSha
    if (!is.null(sha) && nzchar(sha)) pubomixr <- paste0(pubomixr, " (commit ", substr(sha, 1L, 7L), ")")
    what <- if (own_gmt) paste("the gene sets of the GMT file", label) else
      if (method == "gost" && info$geneset == "TRANSFAC") "TRANSFAC transcription factor binding sites" else info$what
    where <- if (!is.null(saved)) {
      paste0(", downloaded through ", if (info$geneset == "TRANSFAC") "msigdbr" else "the geneset package", " on ",
             saved$date, " and saved as ", file.path(basename(s$directory), "genesets", basename(saved$file)))
    } else if (own_gmt) {
      if (method == "gost") ", uploaded to g:Profiler" else ""
    } else if (method == "gost") {
      meta <- if (!is.null(res$up$meta)) res$up$meta else res$down$meta
      release <- meta$version
      if (is.null(release)) {
        release <- tryCatch(gprofiler2::get_version_info(organism = switch(s$organism, human = "hsapiens",
                                                                            mouse = "mmusculus"))$gprofiler_version,
                            error = function(e) NULL)
      }
      paste0(" from g:Profiler (its database version ", if (is.null(release)) "not given" else release,
             "; g:Profiler's results can change when it updates its data)")
    } else if (org_go) paste(" from", version(org)) else ""
    packages <- c(pubomixr, version(switch(method, clusterProfiler = "clusterProfiler", gost = "gprofiler2",
                                           fgsea = "fgsea")),
                  if (org_go || s$ids != "symbol" || isTRUE(saved$downloaded) && info$geneset != "GO" &&
                      info$geneset != "TRANSFAC") version(org),
                  if (isTRUE(saved$downloaded)) version(if (info$geneset == "TRANSFAC") "msigdbr" else "geneset"))
    left_out <- if (no_symbol) {
      if (regions) {
        w <- region_words(s$regions$chip)
        if (no_symbol == 1L) paste("One", w$region, "without a gene symbol was left out.") else
          paste(count(no_symbol), w$regions, "without a gene symbol were left out.")
      } else if (no_symbol == 1L) "One gene without a gene symbol was left out." else
        paste(genes(no_symbol), "without a gene symbol were left out.")
    }
    software <- paste0("R ", getRversion(), "; ", paste(unique(packages), collapse = ", "), ".")

    if (gsea) {
      result <- res$result
      methods <- paste(c(
        paste0("Gene set enrichment analysis with fgsea, run through PubOmixR's runEnrichment: the ",
               genes(nrow(input)), " with a p-value were ranked by sign(log2 fold change) \u00d7 -log10(p-value) ",
               "and tested for ", what, where, ", in gene sets of ", min_size, " to ", max_size, " genes. ",
               "Gene sets with a Benjamini-Hochberg adjusted p below ", term_padj, " were kept."),
        "fgsea ran after set.seed(1), so the same data give the same results.", left_out, software), collapse = " ")
      return(list(tables = I(saved_tables),
                  facts = list(up = sum(result$NES > 0), down = sum(result$NES < 0), ranked = nrow(input),
                               no_symbol = no_symbol, methods = methods)))
    }
    tool <- if (method == "gost") "g:Profiler (gprofiler2's gost)" else "clusterProfiler"
    adjusted <- if (method == "gost") "a g:SCS adjusted p" else "a Benjamini-Hochberg adjusted p"
    methods <- paste(c(
      if (regions) paste0("Over-representation analysis with ", tool, ", run through PubOmixR's runEnrichment: the ",
             genes(up_genes), " nearest to ", region_words(s$regions$chip)$up, " ", region_words(s$regions$chip)$regions,
             " and the ", genes(down_genes), " nearest to ", region_words(s$regions$chip)$down, " ",
             region_words(s$regions$chip)$regions, " ",
             "(adjusted p below ", p_cutoff, " and |log2 fold change| above ", lfc,
             if (isTRUE(s$regions$promoters_only)) paste0(", ", region_words(s$regions$chip)$regions, " at promoters only") else "",
             ") were tested apart against the ", genes(length(universe)), " nearest to a tested ",
             region_words(s$regions$chip)$region, " (the background), for ",
             what, where, ".") else
      paste0("Over-representation analysis with ", tool, ", run through PubOmixR's runEnrichment: the ",
             genes(up_genes), " higher and the ", genes(down_genes), " lower (adjusted p below ", p_cutoff,
             " and |log2 fold change| above ", lfc, ") were tested apart against the ", genes(length(universe)),
             " tested (the background), for ", what, where, "."),
      paste0("Terms with ", adjusted, " below ", term_padj, " were kept",
             if (method != "gost") paste0(", from gene sets of ", min_size, " to ", max_size, " genes"), "."),
      if (simplify) "Similar GO terms were merged with clusterProfiler's simplify.",
      left_out, software), collapse = " ")
    list(tables = I(saved_tables),
         facts = list(up = nrow(out[[1L]]), down = nrow(out[[2L]]), tested = length(universe),
                      up_genes = up_genes, down_genes = down_genes, no_symbol = no_symbol, methods = methods))
  }

  # The plots of a Find Enriched Pathways result, `name` being its object:
  # PubOmixR's vizEnrichment, from the session's variable, else the saved
  # results/<name>.rds, so they draw again after a restart.
  enrichment_plots <- function(plot, name, s, render) {
    res <- get0(name, envir = .GlobalEnv, inherits = FALSE)
    if (is.null(res)) {
      file <- file.path("results", paste0(name, ".rds"))
      if (!file.exists(file)) fail(paste0("Could not find the pathways result '", name, "'. Find enriched pathways again."))
      res <- readRDS(file)
    }
    listed <- is.list(res) && !is.data.frame(res)
    kind <- if (listed && all(c("result", "ranks") %in% names(res))) "gsea" else
      if (listed && all(c("up", "down") %in% names(res))) "ora" else ""
    gsea <- plot %in% c("gsea_volcano", "gsea_ridge", "gsea_bar")
    if (!nzchar(kind)) fail(paste0("'", name, "' isn't a result of Find Enriched Pathways."))
    if (gsea && kind == "ora") fail("This is an over-representation result; use the over-representation plots.")
    if (!gsea && kind == "gsea") fail("This is a GSEA result; use the GSEA plots.")
    comparison <- s$comparison
    title <- if (!is.null(comparison)) paste(comparison$higher, "vs", comparison$lower)
    # The figure's options (docs/design/figure-options-plan.md): terms on
    # each side, where names wrap, the panels' titles, the sets labelled;
    # the text size and the project's colours need PubOmixR 0.3.0.
    looks <- list()
    terms <- figure_number(s, "terms")
    if (!is.null(terms)) looks$showCategory <- max(1L, as.integer(terms))
    wrap <- figure_number(s, "wrap")
    if (!is.null(wrap) && plot == "enrichment_dot") looks$label_wrap <- max(10L, as.integer(wrap))
    takes <- names(formals(PubOmixR::vizEnrichment))
    size <- figure_number(s, "text_size")
    # The GSEA ridge plot names its sets beside its panel (PubOmixR 0.3.4),
    # so they wrap to fit the width it is drawn at: 40 characters on the
    # Guide's 8 inches, fewer on a narrow paper, every name whole.
    if (plot == "gsea_ridge") {
      looks$label_wrap <- if (!is.null(wrap)) max(10L, as.integer(wrap)) else
        ridge_names_wrap(attr(render, "inches")[1L], if (is.null(size)) 13 else size)
    }
    if (!is.null(size) && "base_size" %in% takes) looks$base_size <- size
    colours <- figure_change_colours(s)
    if (!is.null(colours) && "col_up" %in% takes) {
      looks <- c(looks, list(col_up = colours[["up"]], col_down = colours[["down"]], col_ns = colours[["unchanged"]]))
    }
    # The bar plots name the gene sets as the page does ("GO biological
    # process", not PubOmixR's "GO:BP"), and keep their names on one line up
    # to 60 characters (Juanjose, 2026-12-16, P4).
    words <- attr(res, "sets_words")
    if (is.null(words)) words <- sets_words_of(res)
    if (!is.null(words)) looks$geneset_label <- words
    if (plot %in% c("enrichment_bar", "gsea_bar") && is.null(looks$label_wrap)) looks$label_wrap <- 60L
    if (gsea) {
      result <- res$result
      if (is.null(result) || !nrow(result)) skip_figure("Pathway figure skipped because no gene sets passed the cutoff.")
      facts <- list(up = sum(result$NES > 0), down = sum(result$NES < 0))
      if (plot == "gsea_volcano") {
        labelled <- figure_number(s, "labelled")
        if (!is.null(labelled)) looks$top_n_labels <- max(0L, as.integer(labelled))
        # Sets typed by name as shown, or as their file names them (the
        # pathway column), as written, then ignoring case.
        typed <- figure_text(s, "label_genes")
        typed <- unique(typed[nzchar(trimws(typed))])
        names <- as.character(result$term_name)
        ids <- if (!is.null(result$pathway)) as.character(result$pathway) else names
        found <- character()
        missing <- character()
        for (name in typed) {
          at <- find_gene(name, names, ids)
          if (is.na(at)) missing <- c(missing, name) else found <- c(found, names[at])
        }
        if (length(found)) looks$label_terms <- unique(found)
        if (length(missing)) facts$not_found <- I(missing)
      }
      p <- do.call(PubOmixR::vizEnrichment, c(list(res, type = switch(plot, gsea_volcano = "volcano",
                                                                        gsea_ridge = "ridge", gsea_bar = "bar"),
                                                   title = title), looks))
    } else {
      terms <- function(x) {
        df <- if (is.data.frame(x)) x else x$result
        if (is.null(df)) 0L else nrow(df)
      }
      facts <- list(up = terms(res$up), down = terms(res$down))
      if (!facts$up && !facts$down) skip_figure("Pathway figure skipped because no terms passed the cutoff.")
      # Each side's name: the dot plot's panel titles, and the bar plot's key
      # (PubOmixR 0.3.9).
      titles <- if (is.null(comparison)) c("Positive fold change", "Negative fold change") else
        paste(if (isTRUE(attr(res, "regions"))) region_words(attr(res, "chip"))$more else "Higher in",
              c(comparison$higher, comparison$lower))
      p <- if (plot == "enrichment_dot") {
        own <- figure_text(s, "panel_titles")
        if (length(own) >= 2L) titles <- own[1:2]
        panels <- do.call(PubOmixR::vizEnrichment,
                          c(list(res, type = "dot", title_up = titles[1L], title_down = titles[2L]), looks))
        colours <- if ("col_up" %in% takes) change_palette(s) else change_palette()
        title_in <- function(panel, side) {
          panel + ggplot2::theme(plot.title = ggplot2::element_text(colour = colours[[side]]))
        }
        # A side with no terms: PubOmixR 0.3.9 draws the other side's panel
        # alone; an older one, both panels.
        if (inherits(panels, "patchwork")) {
          panels[[1L]] <- title_in(panels[[1L]], "up")
          panels[[2L]] <- title_in(panels[[2L]], "down")
          panels
        } else {
          title_in(panels, if (facts$up) "up" else "down")
        }
      } else {
        do.call(PubOmixR::vizEnrichment,
                c(list(res, type = "bar", title = title, title_up = titles[1L], title_down = titles[2L]), looks))
      }
    }
    if (plot == "enrichment_dot" && facts$up && facts$down) {
      # Two panels side by side with long term names: at the kernel's 7 by
      # 7 inches the dots get no room, so this one is drawn 14 by 7.
      render(p, draw_live = FALSE, width = 2800L, height = 1400L)
      if (!isTRUE(attr(render, "quiet"))) draw_wide(p, 14, 7)
    } else if (plot %in% c("enrichment_bar", "gsea_bar")) {
      # Taller with more rows and names on two lines, so no name runs into
      # the next (P4): 6 inches up to 15 rows of one line each.
      render(p, height = bar_height(p))
    } else {
      render(p)
    }
    list(facts = facts)
  }

  # The gene sets of an enrichment result saved before it kept their name in
  # words: from its source column, which PubOmixR fills with what it was
  # given ("GO:BP", "KEGG:pathway"); "custom" (a GMT file) names nothing.
  sets_words_of <- function(res) {
    pick <- function(x) {
      df <- if (is.data.frame(x)) x else if (is.list(x)) x$result
      if (!is.null(df) && nrow(df) && "source" %in% names(df)) as.character(df$source[1L])
    }
    code <- pick(res$result)
    if (is.null(code)) code <- pick(res$up)
    if (is.null(code)) code <- pick(res$down)
    known <- c("GO:BP" = "GO biological process", "GO:CC" = "GO cellular component",
               "GO:MF" = "GO molecular function", "KEGG" = "KEGG pathways", "KEGG:pathway" = "KEGG pathways",
               "Reactome" = "Reactome", "WikiPathways" = "WikiPathways", "TRANSFAC" = "Transcription factor targets")
    if (!is.null(code) && code %in% names(known)) unname(known[[code]])
  }

  # A bar plot's height in pixels at 200 per inch: 6 inches, more when its
  # rows and their names' extra lines need it (0.3 and 0.2 inches each).
  bar_height <- function(p) {
    names <- as.character(p$data$term_name)
    if (!length(names)) return(1200L)
    extra <- sum(lengths(regmatches(names, gregexpr("\n", names))))
    as.integer(round(200 * max(6, 1.5 + 0.3 * length(names) + 0.2 * extra)))
  }

  # Shows a plot in the Plots pane at its own size, not the kernel's.
  # Elsewhere (a report rendered by knitr) it draws as any plot does.
  draw_wide <- function(p, width, height) {
    if (!isTRUE(getOption("jupyter.in_kernel")) || !requireNamespace("IRdisplay", quietly = TRUE)) {
      return(plain_draw(p))
    }
    file <- tempfile(fileext = ".png")
    on.exit(unlink(file))
    grDevices::png(file, width = width * 120, height = height * 120, res = 120,
                   type = if (capabilities("cairo")) "cairo" else getOption("bitmapType"))
    tryCatch(plain_draw(p), finally = grDevices::dev.off())
    IRdisplay::display_png(file = file)
  }

  # Guided single-cell steps take their inputs from disk, including on replay.
  sc_versions <- function(packages) {
    versions <- vapply(unique(packages), function(p) {
      paste0(p, " ", utils::packageVersion(p),
             if (p == "scop") " (source pin b889fd7c43324cfe0037bb31b23a9957ebf1abbc)")
    }, character(1))
    paste0("Software: ", paste(c(R.version.string, versions), collapse = "; "), ". ", sc_matrix_library())
  }

  # Which matrix library this R session finds first, and whether its
  # threads are limited (Juanjose, 2026-12-12, Q1277,
  # docs/design/performance-plan.md): after several samples are
  # integrated, another library or another number of threads can put about
  # one cell in a hundred in another cluster, so the methods say which made
  # these numbers. It only reads; nothing is set.
  sc_matrix_library <- function(path = tryCatch(extSoftVersion()[["BLAS"]], error = function(e) ""),
                                limits = Sys.getenv(c("OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS",
                                                      "VECLIB_MAXIMUM_THREADS", "MKL_NUM_THREADS"), unset = ""),
                                cores = parallel::detectCores()) {
    file <- basename(path)
    found <- function(pattern, x = file) grepl(pattern, x, ignore.case = TRUE)
    name <- if (!nzchar(path)) {
      NULL
    } else if (found("Accelerate|vecLib", path)) {
      "Apple's Accelerate"
    } else if (found("openblas")) {
      paste(c("OpenBLAS", regmatches(file, regexpr("[0-9]+\\.[0-9]+\\.[0-9]+", file))), collapse = " ")
    } else if (found("mkl")) {
      "Intel MKL"
    } else if (found("flexiblas")) {
      "FlexiBLAS"
    } else if (found("blis")) {
      "BLIS"
    } else if (found("^libRblas")) {
      "R's own BLAS"
    } else {
      file
    }
    set <- limits[nzchar(limits)]
    threads <- if (length(set)) paste0("threads limited by ", paste0(names(set), "=", set, collapse = ", ")) else
      "threads not limited"
    cores <- if (length(cores) == 1L && is.finite(cores)) {
      paste0(" (", cores, if (cores == 1L) " processor core)" else " processor cores)")
    }
    paste0(if (is.null(name)) "This R session could not tell which matrix library it uses" else
             paste0("This R session found ", name, " first as its matrix library"),
           ", with ", threads, cores, ".")
  }

  sc_number <- function(x) format(x, big.mark = ",", scientific = FALSE, trim = TRUE)
  sc_cutoff_text <- function(x) if (is.null(x)) "not measured" else sprintf("%.6g", x)
  sc_mito <- function(genes) grepl("^(MT-|mt-)", genes)
  sc_check <- function(outcome, text) list(outcome = outcome, text = text)
  sc_ids <- function(x) length(x) > 0L && !anyNA(x) && all(nzchar(x)) && !anyDuplicated(x)
  sc_raw <- function(x) all(is.finite(x@x) & x@x >= 0 & x@x == trunc(x@x))

  sc_packages <- function(extra = character()) {
    packages <- c("Seurat", "SeuratObject", extra)
    need_packages(packages)
    if (utils::packageVersion("Seurat") < "5.0.0" || utils::packageVersion("SeuratObject") < "5.0.0") {
      fail("Single-cell analysis needs Seurat 5 and SeuratObject 5 or newer.")
    }
    packages
  }

  sc_sample_packages <- function(samples) {
    if (!length(samples)) fail("Choose at least one Cell Ranger sample.")
    if (!sc_ids(vapply(samples, `[[`, character(1), "name"))) fail("Sample names must be nonempty and unique.")
    if (any(vapply(samples, function(s) grepl("\\.h5$", s$path, ignore.case = TRUE), logical(1)))) "hdf5r"
  }

  sc_features <- function(id, symbol, type = NULL) {
    if (!length(id) || length(id) != length(symbol) ||
        (!is.null(type) && (length(type) != length(id) || anyNA(type) || any(!nzchar(type))))) {
      fail("The feature IDs, names and types do not match.")
    }
    keep <- if (is.null(type)) rep(TRUE, length(id)) else type == "Gene Expression"
    if (!any(keep)) fail("The matrix has no Gene Expression features.")
    if (!sc_ids(id[keep])) fail("Gene Expression feature IDs must be present and unique.")
    ids <- id[keep]
    symbols <- symbol[keep]
    missing <- is.na(symbols) | !nzchar(symbols)
    symbols[missing] <- ids[missing]
    antibodies <- sum(type %in% "Antibody Capture")
    list(keep = keep, id = ids, symbol = symbols,
         antibody_rows_set_aside = antibodies,
         other_feature_rows_set_aside = sum(!keep) - antibodies)
  }

  sc_mex <- function(path) {
    pick <- function(names) {
      files <- file.path(path, names)
      found <- files[file.exists(files)]
      if (!length(found)) fail(paste0("Missing ", names[1L], " in the Cell Ranger matrix folder."))
      found[1L]
    }
    features <- pick(c("features.tsv", "features.tsv.gz", "genes.tsv"))
    barcodes <- pick(c("barcodes.tsv", "barcodes.tsv.gz"))
    matrix <- pick(c("matrix.mtx", "matrix.mtx.gz"))
    tsv <- function(file) table_input(file, function(input) {
      utils::read.delim(input, header = FALSE, colClasses = "character", quote = "",
                        comment.char = "", na.strings = "", check.names = FALSE)
    })
    tab <- tsv(features)
    if (ncol(tab) < 2L) fail("The feature file needs a gene ID and name for each row.")
    genes <- sc_features(tab[[1L]], tab[[2L]], if (ncol(tab) >= 3L) tab[[3L]])
    cells <- tsv(barcodes)[[1L]]
    counts <- table_input(matrix, Matrix::readMM)
    if (!identical(dim(counts), c(length(genes$keep), length(cells)))) {
      fail("Matrix dimensions do not match the features and barcodes.")
    }
    colnames(counts) <- cells
    if (any(!genes$keep)) counts <- counts[genes$keep, , drop = FALSE]
    rownames(counts) <- genes$id
    list(counts = counts, genes = genes)
  }

  sc_h5_features <- function(path) {
    h5 <- hdf5r::H5File$new(path, mode = "r")
    on.exit(h5$close_all())
    if (h5$exists("matrix")) {
      type <- if (h5$exists("matrix/features/feature_type")) h5[["matrix/features/feature_type"]][]
      return(sc_features(h5[["matrix/features/id"]][], h5[["matrix/features/name"]][], type))
    }
    genomes <- names(h5)
    if (length(genomes) != 1L) fail("Choose an HDF5 matrix containing a single genome.")
    sc_features(h5[[paste0(genomes, "/genes")]][], h5[[paste0(genomes, "/gene_names")]][])
  }

  sc_input <- function(sample) {
    tryCatch({
      path <- sample$path
      if (any(strsplit(path, "/", fixed = TRUE)[[1L]] %in%
              c("raw_feature_bc_matrix", "raw_feature_bc_matrix.h5", "raw_gene_bc_matrices"))) {
        fail("This is the raw matrix, with empty droplets. Choose filtered_feature_bc_matrix.")
      }
      if (grepl("\\.h5$", path, ignore.case = TRUE)) {
        genes <- sc_h5_features(path)
        counts <- Seurat::Read10X_h5(path, use.names = FALSE, unique.features = FALSE)
      } else {
        mex <- sc_mex(path)
        counts <- mex$counts
        genes <- mex$genes
      }
      if (is.list(counts)) counts <- counts[["Gene Expression"]]
      if (!inherits(counts, "sparseMatrix") || !sc_ids(colnames(counts)) ||
          !identical(rownames(counts), genes$id)) {
        fail("The Gene Expression matrix needs nonempty, unique barcodes and rows matching the feature file.")
      }
      counts <- methods::as(counts, "CsparseMatrix")
      if (!inherits(counts, "dgCMatrix")) fail("The Gene Expression matrix must contain numeric counts.")
      # Use Assay5-safe display names while keeping the original feature IDs and symbols.
      labels <- make.unique(gsub("[_|]", "-", genes$symbol))
      rownames(counts) <- labels
      list(counts = counts, genes = data.frame(gene_id = genes$id, gene_symbol = genes$symbol,
                                              row.names = labels, stringsAsFactors = FALSE),
           antibody_rows_set_aside = genes$antibody_rows_set_aside,
           other_feature_rows_set_aside = genes$other_feature_rows_set_aside)
    }, error = function(e) fail(paste0("Sample '", sample$name, "': ", conditionMessage(e))))
  }

  sc_read <- function(request) {
    samples <- request$samples
    sc_packages(c(sc_sample_packages(samples), "Matrix"))
    human <- mouse <- FALSE
    facts <- lapply(samples, function(sample) {
      input <- sc_input(sample)
      symbols <- input$genes$gene_symbol
      human <<- human || any(startsWith(symbols, "MT-"))
      mouse <<- mouse || any(startsWith(symbols, "mt-"))
      list(sample = sample$name, cells = ncol(input$counts), genes = nrow(input$counts),
           raw = sc_raw(input$counts), mito_genes = sum(sc_mito(symbols)),
           antibody_rows_set_aside = input$antibody_rows_set_aside,
           other_feature_rows_set_aside = input$other_feature_rows_set_aside)
    })
    organism <- if (human && !mouse) "human" else if (mouse && !human) "mouse"
    parts <- vapply(facts, function(x) {
      paste0(x$sample, ": ", sc_number(x$cells), " cells, ", sc_number(x$genes), " genes",
             if (!x$raw) " (not whole, nonnegative counts)",
             if (x$antibody_rows_set_aside > 0)
               paste0(" (Antibody rows set aside: ", sc_number(x$antibody_rows_set_aside), ")"),
             if (x$other_feature_rows_set_aside > 0)
               paste0(" (Other non-gene expression rows set aside: ",
                      sc_number(x$other_feature_rows_set_aside), ")"))
    }, character(1))
    list(sentence = paste0(paste(parts, collapse = "; "), ".",
                           if (is.null(organism)) " Organism could not be determined from the gene names."
                           else paste0(" Gene names suggest ", organism, ".")),
         facts = c(list(samples = I(facts)), if (!is.null(organism)) list(organism = organism)))
  }

  sc_layer <- function(sc, layer) SeuratObject::LayerData(sc[["RNA"]], layer = layer)
  sc_layers <- function(sc, base) {
    layers <- SeuratObject::Layers(sc[["RNA"]])
    layers[layers == base | startsWith(layers, paste0(base, "."))]
  }

  sc_hb <- function(symbols) {
    # Globin chains, not hemoglobin-like prefixes, loci or pseudogenes.
    symbols %in% c("HBA1", "HBA2", "HBB", "HBD", "HBE1", "HBG1", "HBG2", "HBM", "HBQ1", "HBZ",
                   "Hba-a1", "Hba-a2", "Hba-x", "Hbb-b1", "Hbb-b2", "Hbb-bh1", "Hbb-bh2",
                   "Hbb-bs", "Hbb-bt", "Hbb-y", "Hbq1a", "Hbq1b", "Hbz")
  }

  sc_ribo <- function(symbols) grepl("^(RP[SL]|Rp[sl])[0-9]", symbols)

  sc_qc_values <- function(counts, symbols) {
    total <- Matrix::colSums(counts)
    positive <- total > 0
    percent <- function(features) {
      out <- rep(NA_real_, length(total))
      if (any(features)) {
        out[positive] <- Matrix::colSums(counts[features, positive, drop = FALSE]) / total[positive] * 100
      }
      out
    }
    list(nCount_RNA = unname(total), nFeature_RNA = unname(Matrix::colSums(counts > 0)),
         percent.mt = percent(sc_mito(symbols)), percent.hb = percent(sc_hb(symbols)),
         percent.ribo = percent(sc_ribo(symbols)))
  }

  sc_same_values <- function(x, y) isTRUE(all.equal(unname(x), unname(y), tolerance = 1e-12))
  sc_same_counts <- function(x, y) {
    identical(x, y) || (identical(dimnames(x), dimnames(y)) &&
                        identical(Matrix::drop0(x), Matrix::drop0(y)))
  }

  sc_verify_qc <- function(sc, counts, rules) {
    metadata <- sc[[]]
    features <- sc[["RNA"]][[]]
    if (!identical(colnames(counts), rownames(metadata)) || !identical(rownames(counts), rownames(features)) ||
        !identical(unique(metadata$sample), vapply(rules, `[[`, character(1), "sample")) ||
        !sc_ids(features$gene_id) || !sc_raw(counts)) {
      fail("The saved cells, samples, features or raw RNA counts do not match the quality check.")
    }
    recalculated <- sc_qc_values(counts, features$gene_symbol)
    # Older RDS files only carried mitochondrial percent.
    if (is.null(rules[[1L]]$max_hb)) recalculated[c("percent.hb", "percent.ribo")] <- NULL
    for (rule in rules) {
      cells <- metadata$sample == rule$sample
      recalculated$percent.mt[cells] <- if (is.null(rule$max_mito)) NA_real_ else recalculated$percent.mt[cells]
      if (!is.null(rule$max_hb)) {
        if (is.null(rule$median_hb)) recalculated$percent.hb[cells] <- NA_real_
        if (is.null(rule$median_ribo)) recalculated$percent.ribo[cells] <- NA_real_
      }
      over <- function(values, limit) !is.null(limit) && any(values[cells] > limit, na.rm = TRUE)
      if (sum(cells) != rule$kept || any(recalculated$nCount_RNA[cells] <= 0) ||
          any(recalculated$nCount_RNA[cells] < rule$min_counts) ||
          any(recalculated$nFeature_RNA[cells] < rule$min_genes) ||
          any(recalculated$nCount_RNA[cells] > rule$max_counts) ||
          any(recalculated$nFeature_RNA[cells] > rule$max_genes) ||
          (!is.null(metadata$CellQC) && any(metadata$CellQC[cells] != "Pass" | is.na(metadata$CellQC[cells]))) ||
          (!is.null(rule$max_mito) && (anyNA(recalculated$percent.mt[cells]) ||
                                      any(recalculated$percent.mt[cells] > rule$max_mito))) ||
          (isTRUE(rule$remove_hb) && over(recalculated$percent.hb, rule$max_hb)) ||
          over(recalculated$percent.ribo, rule$max_ribo)) {
        fail(paste0("Sample '", rule$sample, "' no longer matches its retained cell count or quality cutoffs."))
      }
    }
    for (key in names(recalculated)) {
      if (!sc_same_values(metadata[[key]], recalculated[[key]])) {
        fail(paste0("The saved ", key, " values do not match the raw RNA counts."))
      }
    }
  }

  sc_open <- function(input) {
    sc <- tryCatch(readRDS(input), error = function(e) {
      fail(paste0("Could not read ", basename(input), ": ", conditionMessage(e)))
    })
    if (!inherits(sc, "Seurat") || !inherits(sc[["RNA"]], "Assay5") ||
        !sc_ids(colnames(sc)) || !sc_ids(rownames(sc[["RNA"]])) ||
        !identical(colnames(sc), rownames(sc[[]])) || !length(sc_layers(sc, "counts")) ||
        !length(SeuratObject::Misc(sc, slot = "sandhill_qc")) ||
        !identical(methods::validObject(sc, test = TRUE), TRUE)) {
      fail(paste0(basename(input), " is not a valid guided single-cell result with raw RNA and aligned metadata."))
    }
    SeuratObject::DefaultAssay(sc) <- "RNA"
    sc
  }

  sc_save <- function(sc, output) {
    if (!dir.exists(dirname(output))) dir.create(dirname(output), recursive = TRUE)
    tryCatch(saveRDS(sc, output), error = function(e) {
      fail(paste0("Could not save ", basename(output), ": ", conditionMessage(e)))
    })
    saved <- sc_open(output)
    if (!identical(sc[[]], saved[[]]) || !identical(sc[["RNA"]][[]], saved[["RNA"]][[]]) ||
        !identical(SeuratObject::Misc(sc, slot = "sandhill_qc"), SeuratObject::Misc(saved, slot = "sandhill_qc"))) {
      fail(paste0("Metadata did not round-trip in ", basename(output), "."))
    }
    for (base in c("counts", "data")) {
      layers <- sc_layers(sc, base)
      if (!identical(layers, sc_layers(saved, base)) ||
          !all(vapply(layers, function(layer) identical(sc_layer(sc, layer), sc_layer(saved, layer)), logical(1)))) {
        fail(paste0("RNA ", base, " did not round-trip in ", basename(output), "."))
      }
    }
    reductions <- SeuratObject::Reductions(sc)
    if (!identical(reductions, SeuratObject::Reductions(saved)) ||
        !all(vapply(reductions, function(r) {
          identical(SeuratObject::Embeddings(sc[[r]]), SeuratObject::Embeddings(saved[[r]]))
        }, logical(1)))) {
      fail(paste0("Embeddings did not round-trip in ", basename(output), "."))
    }
  }

  sc_qc_limit <- function(x, mads, log10_scale = FALSE) {
    x <- x[is.finite(x)]
    if (!length(x)) return(NULL)
    cut <- stats::median(x) + mads * stats::mad(x, constant = 1.4826)
    if (log10_scale) {
      cut <- 10^cut
      # Inverting log10 can put a cutoff a few ulps to either side of a whole count.
      if (is.finite(cut) && abs(cut - round(cut)) <= 16 * .Machine$double.eps * cut) cut <- round(cut)
    }
    if (is.finite(cut)) cut
  }

  sc_violin <- function(sc, facts, metric, keys, title) {
    sample <- sc[[]]$sample
    values <- sc[[]][[metric]]
    cutoff <- function(key) vapply(facts, function(x) {
      if (is.null(x[[key]])) NA_real_ else x[[key]]
    }, numeric(1))
    cuts <- data.frame(sample = rep(levels(sample), length(keys)),
                       value = as.numeric(unlist(lapply(keys, cutoff), use.names = FALSE)))
    cuts <- cuts[is.finite(cuts$value) & cuts$sample %in% sample[is.finite(values)], , drop = FALSE]
    measured <- is.finite(values)
    sizes <- tabulate(sample[measured], nbins = nlevels(sample))
    violin <- measured & sizes[sample] >= 2L
    p <- if (any(violin)) {
      limits <- range(c(values[measured], cuts$value))
      scop::FeatureStatPlot(sc, stat.by = metric, group.by = "sample", cells = colnames(sc)[violin],
                            plot_type = "violin", palette = "d3-category10",
                            palcolor = group_palette(sample)[sizes >= 2L], add_stat = "median",
                            title = title, xlab = "Sample", ylab = title, legend.position = "none",
                            y.min = limits[1L], y.max = limits[2L], verbose = FALSE, force = TRUE)
    } else {
      ggplot2::ggplot() + scop::theme_scop() + ggplot2::labs(title = title, x = "Sample", y = title)
    }
    if (any(sizes == 1L)) {
      other <- data.frame(sample = sample[measured & !violin], value = values[measured & !violin])
      p <- p + ggplot2::geom_point(data = other, ggplot2::aes(x = sample, y = value), inherit.aes = FALSE,
                                  colour = unname(group_palette(sample)[as.character(other$sample)]), size = 2)
    }
    if (any(sizes == 0L)) {
      missing <- data.frame(sample = levels(sample)[sizes == 0L],
                            y = if (any(measured)) stats::median(values[measured]) else 0)
      p <- p + ggplot2::geom_text(data = missing, ggplot2::aes(x = sample, y = y),
                                  label = "Not measured", inherit.aes = FALSE, size = 3)
    }
    if (nrow(cuts)) {
      p <- p + ggplot2::geom_errorbar(data = cuts, inherit.aes = FALSE, width = 0.55, linetype = "dashed",
                                     ggplot2::aes(x = sample, ymin = value, ymax = value))
    }
    # Keep cutoff bars and labels in sample order, including unmeasured groups.
    x_scale <- p$scales$get_scales("x")
    if (is.null(x_scale)) p <- p + ggplot2::scale_x_discrete(limits = levels(sample))
    else x_scale$limits <- levels(sample)
    y_scale <- p$scales$get_scales("y")
    if (is.null(y_scale)) p <- p + ggplot2::scale_y_continuous(labels = decimal_labels)
    else if (inherits(y_scale$labels, "waiver")) y_scale$labels <- decimal_labels
    p
  }

  # scDblFinder normalises its counts with scuttle, which since 1.22 hands
  # back a matrix that works itself out again at each of the hundreds of
  # multiplications of scater's PCA: 45 of PBMC3k's 62 s, on a matrix of
  # 1,352 genes (docs/design/performance-plan.md; Juanjose, 2026-12-12,
  # Q1264: only the slow step, the method and the results unchanged).
  # While `code` runs, that PCA gets the matrix worked out once, as the
  # ordinary sparse matrix older versions made. The same functions run on
  # the same numbers, and every doublet score stays the same to the last
  # bit (PBMC3k and Kang 2018's 16 samples, cell by cell). The method is
  # Sandhill's only while `code` runs, and is left alone if there already
  # is one. `options(sandhill.quality.as_it_is = TRUE)` turns this off,
  # for the test that compares the two.
  sc_pca_once <- function(code) {
    lazy <- "LogNormalizedMatrix"
    if (isTRUE(getOption("sandhill.quality.as_it_is")) ||
        !requireNamespace("scater", quietly = TRUE) || !requireNamespace("scrapper", quietly = TRUE) ||
        !methods::isClass(lazy, where = asNamespace("scrapper"))) return(code)
    generic <- methods::getGeneric("calculatePCA", package = "scater")
    if (methods::existsMethod(generic, lazy)) return(code)
    where <- environment()
    methods::setMethod(generic, lazy, function(x, ...) scater::calculatePCA(methods::as(x, "dgCMatrix"), ...),
                       where = where)
    on.exit(methods::removeMethod(generic, lazy, where = where), add = TRUE)
    code
  }

  sc_quality <- function(request, render) {
    samples <- request$samples
    s <- request$cutoffs
    lower <- if (is.null(s$lower_mads)) 2.5 else s$lower_mads
    upper <- if (is.null(s$upper_mads)) 5 else s$upper_mads
    max_mito <- if (is.null(s$max_mito)) 20 else s$max_mito
    doublets <- is.null(s$doublets) || isTRUE(s$doublets)
    remove_hb <- isTRUE(s$remove_hb)
    max_hb <- if (is.null(s$max_hb)) 5 else s$max_hb
    max_ribo <- s$max_ribo
    packages <- sc_packages(c(sc_sample_packages(samples), "scop", "thisutils", "Matrix", "ggplot2",
                              "patchwork", "ggsci", "geomtextpath", if (doublets) "scDblFinder"))
    limits <- function(x, upper = Inf) is.null(x) || (is.finite(x) && x >= 0 && x <= upper)
    if (!limits(lower) || !limits(upper) || !limits(s$min_genes) || !limits(s$min_counts) ||
        !all(vapply(list(max_mito, max_hb, max_ribo), limits, logical(1), upper = 100))) {
      fail("Quality cutoffs and MADs must be finite and nonnegative. Percentage cutoffs must be between 0 and 100.")
    }
    checks <- if (doublets) list() else {
      list(sc_check("warning", "Doublets weren't checked: some clusters may be pairs of cells."))
    }
    add <- function(outcome, text) checks[[length(checks) + 1L]] <<- sc_check(outcome, text)
    checked <- lapply(samples, function(sample) {
      input <- sc_input(sample)
      counts <- input$counts
      label <- paste0("Sample '", sample$name, "'")
      if (!sc_raw(counts)) fail(paste0(label, " needs finite, whole, nonnegative raw counts."))
      mito <- sc_mito(input$genes$gene_symbol)
      qc <- sc_qc_values(counts, input$genes$gene_symbol)
      if (any(!is.finite(qc$nCount_RNA))) fail(paste0(label, " has nonfinite total RNA counts."))
      if (!any(mito)) {
        add("warning", paste0(label, ": % mitochondrial couldn't be measured: no gene names start with MT- or mt-."))
      } else if (!any(is.finite(qc$percent.mt))) {
        add("warning", paste0(label, ": % mitochondrial couldn't be measured: all cells have zero counts."))
      }
      assay <- SeuratObject::CreateAssay5Object(counts = counts, min.cells = 0, min.features = 0)
      object <- SeuratObject::CreateSeuratObject(counts = assay, project = sample$name)
      for (key in names(qc)) {
        reported <- object[[]][[key]]
        if (!is.null(reported) && !sc_same_values(reported, qc[[key]])) {
          fail(paste0(label, ": Seurat's ", key, " values do not match the raw RNA counts."))
        }
        object[[key]] <- qc[[key]]
      }
      object[["sample"]] <- sample$name
      object[["condition"]] <- if (is.null(sample$condition) || !nzchar(trimws(sample$condition))) {
        NA_character_
      } else sample$condition
      list(object = SeuratObject::RenameCells(object, add.cell.id = sample$name), genes = input$genes)
    })
    objects <- lapply(checked, `[[`, "object")
    all_cells <- unlist(lapply(objects, colnames), use.names = FALSE)
    if (!sc_ids(all_cells)) fail("Cell IDs must be unique after adding sample prefixes.")
    features <- unique(do.call(rbind, lapply(checked, function(x) cbind(feature = rownames(x$genes), x$genes))))
    if (!sc_ids(features$feature) || !sc_ids(features$gene_id)) {
      fail("The samples disagree on which gene IDs and names correspond. Use matching Cell Ranger references.")
    }
    differing <- any(vapply(checked, function(x) nrow(x$genes) != nrow(features), logical(1)))
    if (differing) add("warning", paste("Samples have different feature sets.",
                                        "When their counts are joined, an unmeasured gene is represented as zero."))
    sc <- if (length(objects) == 1L) objects[[1L]] else merge(objects[[1L]], y = objects[-1L], merge.data = FALSE)
    columns <- c("sample", "condition", "nCount_RNA", "nFeature_RNA", "percent.mt", "percent.hb", "percent.ribo")
    metadata <- do.call(rbind, lapply(objects, function(x) x[[]][columns]))
    if (!identical(colnames(sc), all_cells) || !identical(sc[[]][columns], metadata)) {
      fail("Merging samples changed cell order or sample metadata.")
    }
    rownames(features) <- features$feature
    features <- features[rownames(sc[["RNA"]]), c("gene_id", "gene_symbol"), drop = FALSE]
    sc[["RNA"]] <- SeuratObject::AddMetaData(sc[["RNA"]], features)
    hb <- sc_hb(features$gene_symbol)
    ribo <- sc_ribo(features$gene_symbol)
    hb_gene <- rownames(features)[hb]
    ribo_gene <- rownames(features)[ribo]
    positive <- metadata$nCount_RNA > 0
    lower_rule <- sprintf("%.17g", lower)
    upper_rule <- sprintf("%.17g", upper)
    rules <- c(paste0("log10_nCount:", c("lower:", "higher:"), c(lower_rule, upper_rule)),
               paste0("log10_nFeature:", c("lower:", "higher:"), c(lower_rule, upper_rule)),
               paste0("featurecount_dist:lower:", lower_rule))
    seed <- 11L
    qc <- data.frame(row.names = all_cells)
    if (any(positive)) {
      # Empty barcodes cannot be scored by scDblFinder or used in log10 QC.
      # With those excluded, call doublets before applying any other filter.
      measured <- SeuratObject::JoinLayers(sc, assay = "RNA")
      if (!all(positive)) measured <- subset(measured, cells = all_cells[positive])
      mito <- sc_mito(features$gene_symbol)
      mito_pattern <- if (identical(mito, sc_mito(rownames(features)))) c("^MT-", "^mt-")
        else if (any(mito)) paste0("^", gsub("([][{}()+*^$|\\\\?.])", "\\\\\\1", rownames(features)[mito]), "$")
        else "^$"
      assessed <- sc_pca_once(scop::RunCellQC(measured, assay = "RNA", split.by = "sample", return_filtered = FALSE,
                                 qc_metrics = c(if (doublets) "doublets", "outlier", "mito",
                                                if (remove_hb && length(hb_gene)) "hb",
                                                if (!is.null(max_ribo) && length(ribo_gene)) "ribo",
                                                if (!is.null(s$min_counts)) "umi",
                                                if (!is.null(s$min_genes)) "gene"),
                                 db_method = "scDblFinder", db_coefficient = 0.01, seed = seed,
                                 outlier_threshold = rules, UMI_threshold = s$min_counts, gene_threshold = s$min_genes,
                                 mito_threshold = max_mito, mito_pattern = mito_pattern,
                                 hb_gene = if (length(hb_gene)) hb_gene, hb_pattern = "^$",
                                 hb_range = c(0, max_hb), ribo_gene = ribo_gene,
                                 ribo_threshold = max_ribo, verbose = FALSE))
      assessed <- assessed[[]]
      if (!setequal(rownames(assessed), all_cells[positive])) fail("Quality check changed the cells being assessed.")
      at <- match(all_cells, rownames(assessed))
      matches_percent <- function(field, expected) {
        measured <- is.finite(expected)
        !any(measured) || sc_same_values(assessed[[field]][at[measured]], expected[measured])
      }
      if (!sc_same_values(assessed$nCount_RNA[at[positive]], metadata$nCount_RNA[positive]) ||
          !sc_same_values(assessed$nFeature_RNA[at[positive]], metadata$nFeature_RNA[positive]) ||
          !matches_percent("percent.mito", metadata$percent.mt) ||
          !matches_percent("percent.hb", metadata$percent.hb) ||
          !matches_percent("percent.ribo", metadata$percent.ribo)) {
        fail("Quality check changed per-cell metrics calculated from the raw RNA counts.")
      }
      qc <- assessed[at, setdiff(names(assessed), names(sc[[]])), drop = FALSE]
      rownames(qc) <- all_cells
    }
    status <- function(key, value = "Fail") {
      if (is.null(qc[[key]])) rep(FALSE, length(all_cells)) else qc[[key]] %in% value
    }
    flagged <- lapply(make.names(rules), status, value = TRUE)
    above <- function(values, cutoff) is.finite(values) & values > cutoff
    high_hb <- above(metadata$percent.hb, max_hb)
    hb_failed <- status("hb_qc")
    ribo_failed <- status("ribo_qc")
    if (remove_hb && !identical(high_hb, hb_failed)) fail("scop's hemoglobin flags do not match the cutoff.")
    if (!is.null(max_ribo) && !identical(above(metadata$percent.ribo, max_ribo), ribo_failed)) {
      fail("scop's ribosomal flags do not match the cutoff.")
    }
    failed <- list(low_counts = !positive | flagged[[1L]] | status("umi_qc"),
                   high_counts = flagged[[2L]], low_genes = !positive | flagged[[3L]] | status("gene_qc"),
                   high_genes = flagged[[4L]], low_genes_for_counts = flagged[[5L]],
                   high_mito = is.finite(metadata$percent.mt) & status("mito_qc"),
                   high_hb = hb_failed, high_ribo = ribo_failed,
                   doublets = status("db_qc"))
    keep <- positive & status("CellQC", "Pass")
    if (!identical(keep, !Reduce(`|`, failed))) fail("The quality check and its exclusion reasons do not agree.")
    qc$CellQC <- factor(ifelse(keep, "Pass", "Fail"), levels = c("Pass", "Fail"))
    if (is.null(qc$featurecount_dist)) qc$featurecount_dist <- NA_real_
    sc <- SeuratObject::AddMetaData(sc, qc)
    facts <- lapply(seq_along(samples), function(i) {
      sample <- samples[[i]]$name
      index <- which(metadata$sample == sample)
      cells <- length(index)
      kept <- sum(keep[index])
      label <- paste0("Sample '", sample, "'")
      if (!kept) {
        add("fail", paste0(label, " kept no cells. Review its quality cutoffs."))
      } else if (kept < cells / 2) {
        add("warning", paste0(label, " kept fewer than half of its cells (", sc_number(kept), " of ",
                              sc_number(cells), "). Review its quality cutoffs."))
      }
      # scop publishes the flags, not the numeric bounds. Reconstruct the same
      # per-sample median +/- MAD limits from its log metrics and loess residuals.
      combine_min <- function(x, fixed) if (length(c(x, fixed))) max(c(x, fixed))
      counts <- qc$log10_nCount_RNA[index]
      genes <- qc$log10_nFeature_RNA[index]
      n <- lapply(failed, function(x) sum(x[index]))
      n$high_hb <- sum(high_hb[index])
      if (is.null(max_ribo)) n["high_ribo"] <- list(NULL)
      if (!remove_hb && n$high_hb * 100 >= cells) {
        add("warning", paste0(label, ": ", sc_number(n$high_hb), " of ", sc_number(cells),
                              " cells had more than ", max_hb, "% hemoglobin. Consider Remove red blood cells."))
      }
      measured_median <- function(values) {
        values <- values[index]
        if (any(is.finite(values))) stats::median(values, na.rm = TRUE)
      }
      if (!doublets) n["doublets"] <- list(NULL)
      c(list(sample = sample, cells = cells, kept = kept), n,
        list(min_genes = combine_min(sc_qc_limit(genes, -lower, TRUE), s$min_genes),
             min_counts = combine_min(sc_qc_limit(counts, -lower, TRUE), s$min_counts),
             max_genes = sc_qc_limit(genes, upper, TRUE), max_counts = sc_qc_limit(counts, upper, TRUE),
             min_genes_for_counts = sc_qc_limit(qc$featurecount_dist[index], -lower),
             max_mito = if (any(is.finite(metadata$percent.mt[index]))) max_mito,
             max_hb = max_hb, max_ribo = max_ribo, remove_hb = remove_hb,
             median_hb = measured_median(metadata$percent.hb),
             median_ribo = measured_median(metadata$percent.ribo)))
    })
    sentences <- vapply(facts, function(x) {
      paste0(if (length(facts) > 1L) paste0(x$sample, ": "),
             "Kept ", sc_number(x$kept), " of ", sc_number(x$cells), " cells: ",
             sc_number(x$low_genes), " had few genes, ", sc_number(x$low_counts), " few counts, ",
             sc_number(x$high_genes), " many genes, ", sc_number(x$high_counts), " many counts, ",
             sc_number(x$low_genes_for_counts), " few genes for their counts",
             if (is.null(x$max_mito)) "; % mitochondrial was not measured"
             else paste0(", ", sc_number(x$high_mito), " high % mitochondrial"),
             if (!is.null(x$median_hb)) paste0("; ", sc_number(x$high_hb), " above ", max_hb,
                                               "% hemoglobin", if (remove_hb) " (removed)" else " (reported only)"),
             if (!is.null(x$max_ribo) && !is.null(x$median_ribo)) paste0("; ", sc_number(x$high_ribo),
                                               " above ", x$max_ribo, "% ribosomal"),
             if (doublets) paste0("; ", sc_number(x$doublets), " called as doublets"), ".")
    }, character(1))
    applied <- vapply(seq_along(facts), function(i) {
      x <- facts[[i]]
      n <- nrow(checked[[i]]$genes)
      paste0(x$sample, " (", basename(samples[[i]]$path), "): ", x$cells, " cells and ", n, " genes before, ",
             x$kept, " cells and ", if (x$kept) n else 0L, " genes kept; genes ",
             sc_cutoff_text(x$min_genes), " to ", sc_cutoff_text(x$max_genes), ", counts ",
             sc_cutoff_text(x$min_counts), " to ", sc_cutoff_text(x$max_counts),
             ", minimum genes-for-counts residual ", sc_cutoff_text(x$min_genes_for_counts),
             ", maximum mitochondrial percent ", sc_cutoff_text(x$max_mito), ".")
    }, character(1))
    methods <- paste(c(
      "Gene Expression raw counts were read from filtered Cell Ranger matrices as gene names, with original feature IDs retained.",
      "Genes detected, total counts and mitochondrial percent (MT- or mt- prefixes) were recalculated from counts.",
      paste0("Hemoglobin percent used these named globin genes: ",
             if (length(hb_gene)) paste(sort(unique(features$gene_symbol[hb])), collapse = ", ") else "none found", "."),
      paste0("Ribosomal percent used cytosolic RPS/RPL (Rps/Rpl in mouse) followed by a number, ",
             "not mitochondrial MRPS/MRPL. Genes used: ",
             if (length(ribo_gene)) paste(sort(unique(features$gene_symbol[ribo])), collapse = ", ") else "none found", "."),
      if (remove_hb) paste0("Cells above ", max_hb, "% hemoglobin were removed where hemoglobin could be measured.")
        else "Hemoglobin percent was reported only; it did not filter cells.",
      if (!is.null(max_ribo)) paste0("Cells above ", max_ribo, "% ribosomal were removed where ribosomal percent could be measured.")
        else "Ribosomal percent was reported only; it did not filter cells.",
      paste0("scop RunCellQC assessed each sample separately (seed ", seed, ")."),
      paste0("scop's rules: outliers ", lower, " deviations below or ", upper,
             " above each sample's median counts and genes; more than ", max_mito, "% mitochondrial; ",
             if (doublets) "doublets found with scDblFinder." else "doublets not checked."),
      paste0("Counts and genes were assessed on the log10 scale (MAD constant 1.4826), including outliers ",
             lower, " MADs below the median residual from loess of log10 genes on log10 counts."),
      if (!is.null(s$min_genes)) paste0("An additional minimum of ", s$min_genes, " genes was applied."),
      if (!is.null(s$min_counts)) paste0("An additional minimum of ", s$min_counts, " counts was applied."),
      if (doublets) "scDblFinder ran on nonempty cells before filtering, with an expected doublet rate of 1% per 1,000 cells in each sample.",
      "Empty barcodes were not assessed and were counted under few genes and few counts. Exclusion reasons can overlap.",
      applied, sc_versions(packages)), collapse = " ")
    sample_levels <- vapply(samples, `[[`, character(1), "name")
    plotted <- sc
    plotted[["sample"]] <- factor(metadata$sample, levels = sample_levels)
    metrics <- patchwork::wrap_plots(list(
      sc_violin(plotted, facts, "nFeature_RNA", c("min_genes", "max_genes"), "Genes per cell"),
      sc_violin(plotted, facts, "nCount_RNA", c("min_counts", "max_counts"), "Counts per cell"),
      sc_violin(plotted, facts, "percent.mt", "max_mito", "% mitochondrial"),
      sc_violin(plotted, facts, "percent.hb", if (remove_hb) "max_hb", "% hemoglobin"),
      sc_violin(plotted, facts, "percent.ribo", if (!is.null(max_ribo)) "max_ribo", "% ribosomal"),
      sc_violin(plotted, facts, "featurecount_dist", "min_genes_for_counts", "Genes-for-counts residual")
    ), ncol = 2L)
    render(metrics, "quality-metrics", "Cell quality metrics", width = 2000L, height = 1800L)
    reason <- c(low_counts = "Few counts", high_counts = "Many counts", low_genes = "Few genes",
                high_genes = "Many genes", low_genes_for_counts = "Few genes for counts",
                high_mito = "High % mitochondrial", high_hb = "High % hemoglobin",
                high_ribo = "High % ribosomal", doublets = "Doublets")
    present <- names(failed)[vapply(failed, any, logical(1))]
    reason_plot <- function(title, selected = all_cells) {
      scop::CellStatPlot(plotted, stat.by = "CellQC", group.by = "sample", cells = selected,
                        plot_type = "bar", stat_type = "count", keep_empty = TRUE,
                        palcolor = group_palette(plotted[[]]$CellQC), title = title, xlab = "Sample", ylab = "Cells",
                        legend.position = "none", force = TRUE)
    }
    outcomes <- if (length(present)) {
      patchwork::wrap_plots(lapply(present, function(key) reason_plot(reason[[key]], all_cells[failed[[key]]])),
                            ncol = min(length(present), 3L)) +
        patchwork::plot_annotation(title = "Why cells failed quality checks",
                                   subtitle = "A cell can be counted under more than one reason.")
    } else {
      reason_plot("No cells failed quality checks")
    }
    render(outcomes, "filter-outcomes", "Quality check outcomes",
           width = if (length(present) >= 3L) 2400L else 1600L,
           height = if (length(present) > 6L) 1800L else 1200L)
    if (all(vapply(facts, function(x) x$kept > 0L, logical(1)))) {
      sc <- subset(sc, cells = all_cells[keep])
      if (!identical(colnames(sc), all_cells[keep]) || !identical(sc[[]][columns], metadata[keep, , drop = FALSE])) {
        fail("Filtering changed cell order or sample metadata.")
      }
      layers <- sc_layers(sc, "counts")
      if (length(layers) != length(objects) ||
          !all(vapply(seq_along(layers), function(i) {
            measured <- sc_layer(sc, layers[i])
            source <- sc_layer(objects[[i]], "counts")
            retained <- colnames(source)[keep[match(colnames(source), all_cells)]]
            setequal(rownames(measured), rownames(source)) &&
              sc_same_counts(source[, retained, drop = FALSE], measured[rownames(source), , drop = FALSE])
          }, logical(1)))) {
        fail("Quality check changed the retained raw RNA counts or feature/cell alignment.")
      }
      SeuratObject::Misc(sc, slot = "sandhill_qc") <- facts
      sc_save(sc, request$output)
      assign("sc", sc, envir = .GlobalEnv)
      sentences <- c(sentences, paste0("Saved ", basename(request$output), "."))
    }
    list(sentence = paste(sentences, collapse = " "),
         facts = list(samples = I(facts), checks = I(checks), methods = methods))
  }

  sc_embedding <- function(sc, reduction, dimensions = 1L) {
    if (!reduction %in% SeuratObject::Reductions(sc)) fail(paste0("The ", reduction, " embedding is missing."))
    x <- SeuratObject::Embeddings(sc[[reduction]])
    if (!identical(rownames(x), colnames(sc)) || ncol(x) < dimensions || any(!is.finite(x))) {
      fail(paste0("The ", reduction, " embedding is nonfinite, too small or out of step with the cells."))
    }
    x
  }

  sc_partition <- function(sc) {
    clusters <- sc[[]]$cluster
    numbers <- suppressWarnings(as.integer(levels(clusters)))
    if (!is.factor(clusters) || anyNA(clusters) || !length(numbers) || anyNA(numbers) ||
        any(numbers < 1L) || is.unsorted(numbers, strictly = TRUE) ||
        any(tabulate(clusters, nbins = nlevels(clusters)) == 0L) ||
        !identical(as.character(SeuratObject::Idents(sc)), as.character(clusters))) {
      fail("The saved cluster labels do not match the cell identities. Run Clusters again.")
    }
    clusters
  }

  sc_umap <- function(sc, group, title, legend, labels = NULL) {
    colours <- group_palette(group)
    if (anyNA(group)) {
      group <- addNA(group)
      missing <- make.unique(c(names(colours), "Not recorded"))[nlevels(group)]
      levels(group)[is.na(levels(group))] <- missing
      colours <- c(colours, stats::setNames("grey60", missing))
    }
    sc[[".sandhill_umap_group"]] <- group
    p <- scop::CellDimPlot(sc, reduction = "umap", group.by = ".sandhill_umap_group",
                           palette = "d3-category10", palcolor = colours, pt.size = 0.55, pt.alpha = 0.8,
                           title = title, xlab = "UMAP 1", ylab = "UMAP 2", legend.title = legend,
                           legend.position = if (is.null(legend)) "none" else "bottom",
                           legend.direction = "horizontal", show_stat = FALSE, force = TRUE, verbose = FALSE)
    if (!is.null(labels)) {
      # Center each label by cluster, not by name: several clusters can share one name.
      points <- as.data.frame(SeuratObject::Embeddings(sc[["umap"]])[, 1:2, drop = FALSE])
      names(points) <- c("x", "y")
      centres <- stats::aggregate(points, list(cluster = labels$cluster), stats::median)
      centres$label <- labels$name[match(centres$cluster, labels$levels)]
      p <- p + ggplot2::geom_label(data = centres, ggplot2::aes(x, y, label = label), inherit.aes = FALSE,
                                  size = 3.2, fill = "white", linewidth = 0.15)
    }
    p
  }

  sc_cluster <- function(request, render) {
    s <- request$settings
    integrate <- isTRUE(s$integrate)
    packages <- sc_packages(c("scop", "Matrix", "ggplot2", "ggsci", "proxyC", "uwot", if (integrate) "harmony"))
    dims <- if (is.null(s$dims)) 30L else s$dims
    resolution <- if (is.null(s$resolution)) 0.5 else s$resolution
    if (!is.finite(dims) || dims < 1 || dims != trunc(dims)) fail("Choose a positive whole number of PCA dimensions.")
    if (dims < 2) fail("Two-dimensional UMAP needs at least two PCA dimensions.")
    if (!is.finite(resolution) || resolution < 0) fail("Choose a nonnegative clustering resolution.")
    sc <- sc_open(request$input)
    if (length(sc_layers(sc, "data"))) fail("Clustering needs the raw counts saved by Quality check.")
    metadata <- sc[[]]
    feature_columns <- c("gene_id", "gene_symbol")
    features <- sc[["RNA"]][[]][feature_columns]
    sample <- factor(metadata$sample, levels = unique(metadata$sample))
    if (integrate && nlevels(sample) < 2L) fail("Correct for Sample Differences needs at least two samples.")
    sc <- SeuratObject::JoinLayers(sc, assay = "RNA")
    counts <- sc_layer(sc, "counts")
    rules <- SeuratObject::Misc(sc, slot = "sandhill_qc")
    sc_verify_qc(sc, counts, rules)
    few_pcs <- function(n) {
      fail(paste0("Asked for ", dims, " PCA dimensions, but only ", n, " are available. Choose fewer dimensions."))
    }
    bound <- min(ncol(sc) - 1L, nrow(sc[["RNA"]]) - 1L, 50L)
    if (dims > bound) few_pcs(bound)
    use_dims <- seq_len(dims)
    seed <- 42L
    k <- min(20L, ncol(sc) - 1L)
    umap_k <- min(30L, ncol(sc) - 1L)
    umap_params <- list(n.neighbors = umap_k, return.model = FALSE)
    if (integrate) {
      # scop can reuse a joined LogNormalize layer. This retains Seurat's
      # normalization command and the original assay metadata.
      sc <- scop::NormalizeData(sc, assay = "RNA", normalization.method = "LogNormalize",
                                scale.factor = 10000, verbose = FALSE)
      harmony_clusters <- max(2L, min(round(ncol(sc) / 30), 100L))
      sc <- scop::RunIntegration(srt_merge = sc, batch = "sample", integration_methods = "Harmony",
                                  assay = "RNA", do_normalization = FALSE,
                                  linear_reduction_dims = bound, linear_reduction_dims_use = use_dims,
                                  nonlinear_reduction_dims = 2L, nonlinear_reduction_params = umap_params,
                                  neighbor_k = k, cluster_resolution = resolution, seed = seed, verbose = FALSE,
                                  RunHarmony_params = list(nclust = harmony_clusters, seed.use = seed))
      pca_name <- "Harmonypca"
      umap_name <- "HarmonyUMAP2D"
      cluster_key <- "Harmonyclusters"
    } else {
      sc <- scop::RunStandardWorkflow(sc, prefix = "", assay = "RNA", do_normalization = TRUE,
                                      linear_reduction_dims = bound, linear_reduction_dims_use = use_dims,
                                      force_linear_reduction = TRUE, nonlinear_reduction_dims = 2L,
                                      nonlinear_reduction_params = umap_params, neighbor_k = k,
                                      cluster_resolution = resolution, seed = seed, verbose = FALSE)
      pca_name <- "pca"
      umap_name <- "UMAP2D"
      cluster_key <- "clusters"
    }
    if (!identical(sc[[]][names(metadata)], metadata) ||
        !identical(sc[["RNA"]][[]][feature_columns], features) ||
        !identical(SeuratObject::Misc(sc, slot = "sandhill_qc"), rules)) {
      fail("Clustering changed the saved cell metadata, feature metadata or quality rules.")
    }
    if (!sc_same_counts(counts, sc_layer(sc, "counts"))) fail("Clustering changed the raw RNA counts.")
    rm(counts)
    sc_expression(sc)
    pca <- sc_embedding(sc, pca_name)
    deviation <- SeuratObject::Stdev(sc[[pca_name]])
    variable <- SeuratObject::VariableFeatures(sc[["RNA"]])
    if (!length(deviation) || any(!is.finite(deviation))) fail("PCA did not return finite variation.")
    usable <- sum(deviation > max(deviation) * max(dim(pca), length(variable)) * .Machine$double.eps)
    if (dims > usable) few_pcs(usable)
    sc_embedding(sc, umap_name, 2L)
    umap <- sc[[umap_name]]
    sc[[umap_name]] <- NULL
    if (integrate) {
      sc_embedding(sc, "Harmony", dims)
      corrected <- sc[["Harmony"]]
      pca_reduction <- sc[[pca_name]]
      sc[["Harmony"]] <- NULL
      sc[["HarmonypcaUMAP2D"]] <- NULL
      sc[[pca_name]] <- NULL
      SeuratObject::Key(pca_reduction) <- "PC_"
      SeuratObject::Key(corrected) <- "harmony_"
      SeuratObject::Misc(corrected, slot = "reduction_use") <- "pca"
      SeuratObject::Misc(umap, slot = "reduction_use") <- "harmony"
      sc[["pca"]] <- pca_reduction
      sc[["harmony"]] <- corrected
    } else {
      sc[["pcaUMAP2D"]] <- NULL
    }
    SeuratObject::Key(umap) <- "UMAP_"
    sc[["umap"]] <- umap
    SeuratObject::Misc(sc, slot = "Default_reduction") <- "umap"
    found <- sc[[]][[cluster_key]]
    if (!is.factor(found) || anyNA(found) || length(found) != ncol(sc) ||
        anyNA(suppressWarnings(as.integer(levels(found))))) {
      fail("scop did not produce numeric cluster labels.")
    }
    ids <- droplevels(found)
    # scop reorders multi-cluster identities to start at one, but a
    # one-cluster result can still carry Seurat's zero-based label.
    sc[["cluster"]] <- factor(as.integer(ids), levels = seq_len(nlevels(ids)))
    SeuratObject::Idents(sc) <- "cluster"
    cluster <- sc_partition(sc)
    by_sample <- table(cluster, sample)
    checks <- list()
    integration_suggested <- FALSE
    clusters <- lapply(seq_len(nrow(by_sample)), function(i) {
      sizes <- as.integer(by_sample[i, ])
      total <- sum(sizes)
      most <- which.max(sizes)
      id <- rownames(by_sample)[i]
      if (length(sizes) > 1L && total >= 20L && sizes[most] >= 0.9 * total) {
        integration_suggested <<- TRUE
        checks[[length(checks) + 1L]] <<- sc_check("warning", paste0(
          "Cluster ", id, " has ", sizes[most], " of ", total, " cells from ", colnames(by_sample)[most],
          ". Correct for Sample Differences may help, unless this is a sample-specific cell type."))
      }
      list(cluster = id, cells = total, samples = as.list(stats::setNames(sizes, colnames(by_sample))))
    })
    elbow <- Seurat::ElbowPlot(sc, ndims = ncol(pca)) +
      ggplot2::scale_x_continuous(labels = decimal_labels) + ggplot2::scale_y_continuous(labels = decimal_labels) +
      ggplot2::geom_vline(xintercept = dims, linetype = "dashed", colour = change_palette()[["down"]]) +
      ggplot2::labs(title = paste0("PCA elbow plot: ", dims, " dimensions used"), x = "Principal component")
    render(elbow + plot_theme(), "pca-elbow", "PCA elbow plot")
    cluster_labels <- paste("Cluster", levels(cluster))
    render(sc_umap(sc, factor(cluster_labels[cluster], levels = cluster_labels), "UMAP by cluster", NULL,
                   list(cluster = cluster, levels = levels(cluster), name = cluster_labels)),
           "umap-by-cluster", "UMAP by cluster")
    if (nlevels(sample) > 1L) {
      render(sc_umap(sc, sample, "UMAP by sample", "Sample"), "umap-by-sample", "UMAP by sample")
    }
    condition <- factor(metadata$condition, levels = unique(metadata$condition[!is.na(metadata$condition)]))
    if (nlevels(condition) > 1L) {
      render(sc_umap(sc, condition, "UMAP by condition", "Condition"), "umap-by-condition", "UMAP by condition")
    }
    sc_save(sc, request$output)
    assign("sc", sc, envir = .GlobalEnv)
    methods <- paste(c(
      paste0("Read the quality-filtered ", basename(request$input), ". The original RNA counts and per-cell quality metrics were checked."),
      paste0("scop ", if (integrate) "RunIntegration with Harmony" else "RunStandardWorkflow",
             " used joined RNA, LogNormalize to 10,000 counts per cell, and scaled vst variable genes (",
             length(variable), " selected). PCA returned ", ncol(pca), " components (seed ", seed, ")."),
      if (integrate) paste0("Harmony corrected dimensions 1 to ", dims, " by sample (seed ", seed, ", ",
                            harmony_clusters, " centroids). Harmony did not replace RNA expression values. ",
                            "Variable genes were selected across samples."),
      if (integrate && nlevels(condition) > 1L) "Correction by sample can also remove real condition-associated variation.",
      paste0("The ", if (integrate) "Harmony" else "PCA", " embedding supplied dimensions 1 to ", dims,
             " for the Annoy Euclidean neighbour graph (k = ", k, ") and Louvain clustering at resolution ",
             resolution, " (Seurat seed 0)."),
      paste0("UMAP used the same dimensions (uwot, cosine, ", umap_k, " neighbours, minimum distance 0.3, seed ",
             seed, "). Clusters were numbered from one."),
      sc_versions(packages)), collapse = " ")
    list(sentence = paste0(sc_number(nlevels(cluster)), " clusters from ", sc_number(ncol(sc)), " cells, using ",
                           dims, " PCA dimensions at resolution ", resolution, ". Saved ", basename(request$output), "."),
         facts = list(clusters = I(clusters), checks = I(checks), methods = methods,
                      integration_suggested = integration_suggested))
  }

  sc_clustered <- function(input) {
    sc <- sc_open(input)
    if (!identical(sc_layers(sc, "counts"), "counts") || !identical(sc_layers(sc, "data"), "data")) {
      fail("Use the joined raw counts and normalized RNA saved by Clusters.")
    }
    sc_verify_qc(sc, sc_layer(sc, "counts"), SeuratObject::Misc(sc, slot = "sandhill_qc"))
    sc_partition(sc)
    sc_embedding(sc, "pca")
    sc_embedding(sc, "umap", 2L)
    if ("harmony" %in% SeuratObject::Reductions(sc)) sc_embedding(sc, "harmony")
    sc
  }

  sc_expression <- function(sc) {
    normalization <- grep("(^|::)NormalizeData[.]RNA$", SeuratObject::Command(sc), value = TRUE)
    if (length(normalization) != 1L ||
        !identical(SeuratObject::Command(sc, normalization, value = "normalization.method"), "LogNormalize") ||
        !isTRUE(SeuratObject::Command(sc, normalization, value = "scale.factor") == 10000)) {
      fail("RNA must be LogNormalize expression from Clusters, with a scale factor of 10,000.")
    }
    x <- sc_layer(sc, "data")
    if (!inherits(x, "dgCMatrix") || !identical(dimnames(x), dimnames(sc[["RNA"]])) ||
        any(!is.finite(x@x) | x@x < 0)) {
      fail("The normalized RNA data layer is missing, misaligned or contains invalid values. Run Clusters again.")
    }
    x
  }

  sc_write_csv <- function(tab, output) {
    if (!dir.exists(dirname(output))) dir.create(dirname(output), recursive = TRUE)
    tryCatch(utils::write.csv(tab, output, row.names = FALSE, na = ""), error = function(e) {
      fail(paste0("Could not write ", basename(output), ": ", conditionMessage(e)))
    })
  }

  sc_markers <- function(request, render) {
    packages <- sc_packages(c("scop", "Matrix", "ggplot2", "ggsci"))
    sc <- sc_clustered(request$input)
    expression <- sc_expression(sc)
    cluster <- sc[[]]$cluster
    ids <- levels(cluster)
    presto <- length(ids) >= 2L && requireNamespace("presto", quietly = TRUE)
    marker_seed <- 1L
    empty <- data.frame(cluster = character(), gene = character(), avg_log2FC = numeric(),
                        pct.1 = numeric(), pct.2 = numeric(), p_val = numeric(), p_val_adj = numeric())
    tab <- if (length(ids) >= 2L) {
      sc <- scop::RunDEtest(sc, assay = "RNA", layer = "data", group.by = "cluster", markers_type = "all",
                            test.use = "wilcox", only.pos = TRUE, min.pct = 0.25, fc.threshold = 2^0.25,
                            p.adjust.method = "bonferroni", seed = marker_seed, verbose = FALSE)
      result <- SeuratObject::Tool(sc, slot = "DEtest_cluster")[["AllMarkers_wilcox"]]
      if (!is.data.frame(result)) fail("scop did not return a marker table.")
      result
    }
    checks <- list()
    if (is.null(tab) || !nrow(tab)) {
      tab <- empty
    } else {
      names(tab)[names(tab) == "group1"] <- "cluster"
      if (!all(names(empty) %in% names(tab))) fail("scop did not return the expected marker statistics.")
      tab <- tab[, names(empty), drop = FALSE]
      tab$cluster <- as.character(tab$cluster)
      tab$gene <- as.character(tab$gene)
      expected <- pmin(1, tab$p_val * nrow(expression))
      # scop's non-presto path adjusts its result rows. Keep the same
      # Bonferroni family (all RNA features) on either backend.
      if (!presto) tab$p_val_adj <- expected
      if (!all(tab$cluster %in% ids) || !all(tab$gene %in% rownames(expression)) ||
          anyDuplicated(tab[c("cluster", "gene")]) ||
          any(!is.finite(tab$avg_log2FC) | tab$avg_log2FC <= 0) ||
          any(!is.finite(tab$p_val) | tab$p_val < 0 | tab$p_val > 1) ||
          !identical(as.numeric(tab$p_val_adj), as.numeric(expected))) {
        fail("Marker IDs, fold changes or Bonferroni p-values do not match the normalized RNA analysis.")
      }
      tab <- tab[tab$p_val < 0.01 & tab$avg_log2FC >= 0.25, , drop = FALSE]
      keep <- rep(FALSE, nrow(tab))
      for (rows in split(seq_len(nrow(tab)), tab$cluster)) {
        in_cluster <- cluster == tab$cluster[rows[1L]]
        detected <- expression[tab$gene[rows], , drop = FALSE] > 0
        inside <- Matrix::rowSums(detected[, in_cluster, drop = FALSE])
        overall <- Matrix::rowSums(detected)
        pct1 <- inside / sum(in_cluster)
        pct2 <- (overall - inside) / sum(!in_cluster)
        if (!sc_same_values(round(pct1, 3L), tab$pct.1[rows]) || !sc_same_values(round(pct2, 3L), tab$pct.2[rows])) {
          fail("scop marker detection fractions do not match the normalized RNA layer.")
        }
        # scop's min.pct prefilter also admits genes detected in 25% of the
        # comparison cells. Apply the unrounded within-cluster requirement.
        keep[rows] <- pct1 >= 0.25
      }
      tab <- tab[keep, , drop = FALSE]
      tab <- tab[order(match(tab$cluster, ids), tab$p_val_adj, -tab$avg_log2FC, tab$gene, method = "radix"), , drop = FALSE]
      rownames(tab) <- NULL
    }
    if (nrow(tab)) {
      checks[[1L]] <- sc_check("pass", paste0("Marker detection fractions and Bonferroni p-values were checked against all ",
                                            sc_number(nrow(expression)), " genes in the normalized RNA layer."))
    }
    top <- lapply(ids, function(id) {
      genes <- utils::head(tab$gene[tab$cluster == id], 5L)
      if (!length(genes)) {
        n <- sum(cluster == id)
        reason <- if (length(ids) == 1L) "there is no other cluster to compare it with."
          else if (min(n, ncol(sc) - n) < 3L) "the Wilcoxon test needs at least three cells on each side."
          else "no markers were returned with these filters."
        checks[[length(checks) + 1L]] <<- sc_check("warning", paste0("Cluster ", id, ": ", reason))
      }
      list(cluster = id, genes = I(genes))
    })
    shown <- unique(unlist(lapply(top, function(x) utils::head(as.character(x$genes), 3L)), use.names = FALSE))
    if (length(shown)) {
      need_packages("ComplexHeatmap")
      packages <- c(packages, "ComplexHeatmap")
      colours <- group_palette(cluster)
      p <- scop::GroupHeatmap(sc, features = shown, group.by = "cluster", assay = "RNA", layer = "data",
                              exp_method = "raw", exp_legend_title = "Mean log-normalized RNA",
                              add_dot = TRUE, group_palette = "d3-category10", group_palcolor = colours,
                              heatmap_palcolor = c("#F7FBFF", unname(colours[1L])),
                              show_row_names = TRUE, show_column_names = TRUE, nlabel = 0L,
                              column_title = "Top cluster marker genes", verbose = FALSE)
      render(p$plot, "marker-heatmap", "Top cluster marker genes")
    }
    output <- request$output
    directory <- if (is.null(request$directory)) "results" else request$directory
    if (is.null(output)) output <- file.path(directory, paste0(request$table, ".csv"))
    sc_write_csv(tab, output)
    leaders <- vapply(top, function(x) paste0("Cluster ", x$cluster, ": ",
                                               if (length(x$genes)) x$genes[1L] else "none"), character(1))
    methods <- paste(c(
      paste0("Markers used the normalized RNA data layer in ", basename(request$input), "."),
      if (length(ids) >= 2L) paste0("scop RunDEtest compared each cluster with all other cells using the Wilcoxon rank-sum test (",
                                   if (presto) "presto" else "Seurat/stats", ", seed ", marker_seed, ").")
      else "No test was possible because only one cluster was present.",
      "Markers were screened at raw p < 0.01, log2 fold change at least 0.25 and detection in at least 25% of the cluster's cells.",
      paste0("Bonferroni adjustment used all ", nrow(expression), " RNA genes per comparison, not only exported genes. ",
             "Markers were ranked by adjusted p-value, then larger log2 fold change."),
      "Markers describe clusters formed from the same data. Cells are not independent biological replicates; this is not evidence of differences between conditions or independent validation of the clusters.",
      sc_versions(c(packages, if (presto) "presto"))), collapse = " ")
    assign("sc", sc, envir = .GlobalEnv)
    list(sentence = paste0(sc_number(nrow(tab)), " exploratory markers from ", basename(request$input), ". ",
                           paste(leaders, collapse = "; "), ". These describe clusters, not differences between conditions."),
         table = describe_table(request$table, tab),
         facts = list(top = I(top), checks = I(checks), methods = methods))
  }

  sc_names <- function(request, render) {
    packages <- sc_packages(c("scop", "Matrix", "ggplot2", "ggsci"))
    sc <- sc_clustered(request$input)
    expression <- sc_expression(sc)
    cluster <- sc[[]]$cluster
    ids <- levels(cluster)
    given <- vapply(request$names, `[[`, character(1), "cluster")
    unknown <- setdiff(given, ids)
    missing <- setdiff(ids, given)
    duplicates <- unique(given[duplicated(given)])
    problems <- c(if (length(unknown)) paste("Unknown cluster:", paste(sQuote(unknown), collapse = ", ")),
                  if (length(missing)) paste("Missing cluster:", paste(missing, collapse = ", ")),
                  if (length(duplicates)) paste("Cluster named more than once:", paste(duplicates, collapse = ", ")))
    if (length(problems)) fail(paste0(paste(problems, collapse = "; "), "."))
    chosen <- request$names[match(ids, given)]
    names <- trimws(vapply(chosen, `[[`, character(1), "name"))
    names[!nzchar(names)] <- "Unknown"
    markers <- lapply(chosen, function(x) unique(strings(x$markers)))
    evidence <- vapply(seq_along(ids), function(i) {
      genes <- markers[[i]]
      prefix <- paste0("Cluster ", ids[i], ": ", names[i], ".")
      if (!length(genes)) return(paste(prefix, "No supporting markers were recorded."))
      missing <- setdiff(genes, rownames(expression))
      if (length(missing)) fail(paste0("Cluster ", ids[i], " has markers not found in RNA: ", paste(missing, collapse = ", "), "."))
      values <- expression[genes, cluster == ids[i], drop = FALSE]
      pct <- 100 * Matrix::rowSums(values > 0) / ncol(values)
      average <- Matrix::rowMeans(values)
      paste0(prefix, " Recorded markers: ",
             paste(sprintf("%s (%.1f%% of cells; mean log-normalized expression %.3g)", genes, pct, average),
                   collapse = ", "), ".")
    }, character(1))
    summary <- data.frame(cluster = ids, name = names, cells = tabulate(cluster, nbins = length(ids)),
                          markers = vapply(markers, paste, character(1), collapse = "; "))
    sc[["cell_type"]] <- factor(summary$name[cluster], levels = unique(summary$name))
    if (!identical(as.character(sc[[]]$cell_type), summary$name[cluster]) || sum(summary$cells) != ncol(sc)) {
      fail("Cluster names did not align with the cells in the saved clustering.")
    }
    directory <- if (is.null(request$directory)) "results" else request$directory
    render(sc_umap(sc, sc[[]]$cell_type, "UMAP by named cluster", "Cell type",
                   list(cluster = cluster, levels = ids, name = summary$name)),
           "umap-by-cell-type", "UMAP by named cluster")
    sc_save(sc, request$output)
    sc_write_csv(summary, file.path(directory, "sc_cluster_names.csv"))
    assign("sc", sc, envir = .GlobalEnv)
    unnamed <- sum(summary$name == "Unknown")
    list(sentence = paste0("Named ", sc_number(length(ids) - unnamed), " of ", sc_number(length(ids)), " clusters from ",
                           basename(request$input), if (unnamed) paste0("; ", unnamed, " left Unknown"),
                           ". Saved ", basename(request$output), " and sc_cluster_names.csv."),
         facts = list(methods = paste(c(
           "Clusters were named by the user from their marker genes. Empty labels were saved as Unknown.",
           evidence,
           "Marker summaries were recalculated from normalized RNA for the named cluster. Names are user interpretations; tissue references, conflicting evidence and biological validity were not independently reviewed.",
           sc_versions(packages)), collapse = " ")))
  }

  sc_compare_basename <- function(labels) gsub("[^A-Za-z0-9_-]", "_", labels, perl = TRUE)

  sc_compare_unique <- function(bases, limit, file_names = FALSE) {
    key <- if (file_names) function(x) chartr("ABCDEFGHIJKLMNOPQRSTUVWXYZ", "abcdefghijklmnopqrstuvwxyz", x) else identity
    names <- used <- character(length(bases))
    for (i in seq_along(bases)) {
      base <- bases[i]
      name <- substr(base, 1L, limit)
      j <- 1L
      while (key(name) %in% used) {
        j <- j + 1L
        suffix <- paste0("_", j)
        name <- paste0(substr(base, 1L, limit - nchar(suffix)), suffix)
      }
      names[i] <- name
      used[i] <- key(name)
    }
    names
  }

  sc_result_paths <- function(directory, folders = character(), files = character()) {
    paths <- c(dirname(directory), directory,
               if (length(folders)) file.path(directory, folders),
               if (length(files)) file.path(directory, files))
    links <- Sys.readlink(paths)
    if (any(!is.na(links) & nzchar(links))) fail("Results cannot use a symbolic link.")
  }

  sc_comparison_names <- function(cell_types, conditions, prefix, directions = "") {
    folders <- sc_compare_unique(sc_compare_basename(cell_types), 255L, file_names = TRUE)
    safe <- sc_compare_unique(sc_compare_basename(conditions), 119L, file_names = TRUE)
    stems <- paste0(safe[-1L], "_vs_", safe[1L])
    bases <- outer(folders, stems, function(f, s) make.names(paste(prefix, f, s, sep = "_")))
    suffixes <- ifelse(nzchar(directions), paste0("_", directions), "")
    bases <- sc_compare_unique(as.vector(bases), 241L - max(nchar(suffixes)))
    list(folders = folders, stems = stems,
         tables = array(as.vector(outer(bases, suffixes, paste0)),
                        dim = c(length(folders), length(stems), length(directions))))
  }

  sc_figure_names <- function(request, naming, kind) {
    if (is.null(request$figure_directory) || isTRUE(request$report)) return(NULL)
    limit <- 250L - nchar(request$figure_prefix)
    room <- limit - nchar(kind) - 2L
    names <- outer(naming$folders, naming$stems, function(folder, stem) {
      # Keep both the cell type and contrast readable when one is very long.
      stem <- substr(stem, 1L, pmax(room %/% 2L, room - nchar(folder)))
      paste(kind, substr(folder, 1L, room - nchar(stem)), stem, sep = "-")
    })
    # Disambiguate joins that collide after truncation or on case-insensitive filesystems.
    names[] <- sc_compare_unique(as.vector(names), limit, file_names = TRUE)
    names
  }

  sc_compare_cutoffs <- function(cutoffs) {
    p <- cutoffs$padj
    fc <- cutoffs$lfc
    if (length(p) != 1L || !is.finite(p) || p <= 0 || p > 1 ||
        length(fc) != 1L || !is.finite(fc) || fc < 0) {
      fail("Choose an adjusted p-value cutoff above 0 and at most 1 and a nonnegative log2 fold change cutoff.")
    }
    list(padj = as.double(p), lfc = as.double(fc))
  }

  sc_compare_genes <- function(markers, key) {
    if (nrow(markers)) {
      markers <- markers[markers$group1 == key, , drop = FALSE]
      markers <- markers[order(markers$p_val_adj, markers$p_val, markers$gene), , drop = FALSE]
    }
    # Pinned scop makes group1 the reference and reports group2 / group1.
    # Keep the native result in the RDS; expose the requested higher / lower.
    fc <- -as.double(markers$avg_log2FC)
    data.frame(gene = as.character(markers$gene), log2FoldChange = fc,
               pvalue = as.double(markers$p_val), padj = as.double(markers$p_val_adj),
               average_expression = as.double(markers$ave_expr),
               pct_higher = as.double(markers$pct.1), pct_lower = as.double(markers$pct.2))
  }

  sc_no_results_plot <- function(label, title) {
    ggplot2::ggplot() + ggplot2::annotate("text", x = 0, y = 0, label = label) +
      ggplot2::labs(title = title) + ggplot2::theme_void()
  }

  sc_share_test <- function(sc, pairs, higher, lower, colours) {
    if (!length(pairs)) return(list())
    # Use internal condition keys because scop reserves "_vs_" as a delimiter.
    sc <- scop::RunProportionTest(sc, group.by = "cell_type", split.by = "condition",
                                  sample.by = "sample", comparison = pairs, proportion_method = "propeller",
                                  seed = 42L, verbose = FALSE)
    native <- sc@tools[["ProportionTest"]][["results"]]
    keys <- vapply(pairs, paste, character(1), collapse = "_vs_")
    figures <- scop::ProportionTestPlot(sc, comparison = keys, proportion_method = "propeller",
                                      cols.increase = colours[2L],
                                      cols.decrease = colours[1L], log2FD_threshold = 0, combine = FALSE,
                                      seed = 42L, verbose = FALSE)
    tables <- lapply(seq_along(keys), function(j) {
      result <- native[[keys[j]]]
      data.frame(cell_type = result$clusters, higher = higher[j], lower = lower,
                 log2_ratio = result$obs_log2FD, padj = result$FDR,
                 log2_ratio_low = result$boot_CI_2.5, log2_ratio_high = result$boot_CI_97.5)
    })
    for (j in seq_along(keys)) {
      figures[[keys[j]]] <- figures[[keys[j]]] +
        ggplot2::labs(title = paste(higher[j], "vs", lower), y = expression(log[2] ~ "ratio of mean sample shares"))
    }
    list(table = do.call(rbind, tables), plots = figures)
  }

  # The single-cell Guide's volcano (scop's) names its two groups over its
  # two halves, between the title and the panel, as the bulk volcanoes do
  # (Juanjose, 2026-12-07, Q910): `colours` are the ends of scop's
  # palcolor, the colours of its strongest down and up dots. A half off
  # the plot gets no name.
  sc_volcano_names <- function(plot, lower, higher, colours, size = 12) {
    x <- tryCatch(ggplot2::ggplot_build(plot)$layout$panel_params[[1L]]$x.range, error = function(e) NULL)
    if (length(x) != 2L || !all(is.finite(x))) return(plot)
    from <- c(x[1L], max(0, x[1L]))
    to <- c(min(0, x[2L]), x[2L])
    keep <- from < to & !is.na(c(lower, higher)) & nzchar(c(lower, higher))
    if (!any(keep)) return(plot)
    gap <- 1.9 * size
    suppressMessages(
      plot +
        ggplot2::annotate("text", x = ((from + to) / 2)[keep], y = Inf, label = c(lower, higher)[keep],
                          colour = unname(colours[keep]), vjust = -0.7, size = size / ggplot2::.pt) +
        ggplot2::coord_cartesian(clip = "off") +
        ggplot2::theme(plot.title = ggplot2::element_text(margin = ggplot2::margin(b = gap)),
                       plot.margin = ggplot2::margin(t = if (is.null(plot$labels$title)) gap else 6, r = 6, b = 6, l = 6))
    )
  }

  sc_compare <- function(request, render) {
    packages <- sc_packages("Matrix")
    sc <- sc_open(request$input)
    samples <- vapply(request$samples, `[[`, character(1), "name")
    metadata <- sc[[]]
    if (!sc_ids(samples) || is.null(metadata$sample) || anyNA(metadata$sample) ||
        !setequal(samples, as.character(metadata$sample))) {
      fail("The samples in Your samples do not match the named cells. Run the single-cell steps again.")
    }
    conditions <- strings(request$conditions)
    assigned <- vapply(request$samples, function(s) {
      if (is.null(s$condition) || !nzchar(trimws(s$condition))) NA_character_ else s$condition
    }, character(1))
    if ((length(conditions) && (!sc_ids(conditions) || any(!nzchar(trimws(conditions))))) ||
        any(!is.na(assigned) & !assigned %in% conditions)) {
      fail("The conditions in the comparison must match the assignments in Your samples.")
    }

    s <- request$settings
    min_cells <- s$min_cells
    if (!is.finite(min_cells) || min_cells < 1 || min_cells != trunc(min_cells)) {
      fail("Choose a positive whole number of cells per sample.")
    }
    cutoffs <- sc_compare_cutoffs(s$cutoffs)
    unassigned <- samples[is.na(assigned)]
    methods <- c(
      "Raw RNA counts were summed within each sample and named cell type (pseudobulk); clusters with the same name were combined and Unknown clusters were kept separate.",
      "Each sample's cells of a cell type are added up, so each sample counts once. The test compares samples, not cells, because cells from one person are not independent.",
      paste0("Samples with fewer than ", sc_number(min_cells),
             " cells of a type were excluded for that type (default 10, as in muscat's pbDS; Crowell et al. 2020). ",
             "A cell type was compared only if every condition retained at least 2 samples."),
      if (length(unassigned)) paste0("Samples without a condition were excluded: ", paste(unassigned, collapse = ", "), "."))
    if (length(unique(assigned[!is.na(assigned)])) < 2L) {
      sentence <- paste("Your samples are all in one condition, so there is nothing to compare.",
                        "Give each sample its condition in Your samples to compare them.")
      facts <- list(cell_types = I(list()), shares = I(list()), checks = I(list(sc_check("fail", sentence))),
                    methods = paste("No differential expression test was run.", sc_versions(packages)), outputs = I(character()))
      result <- list(sentence = sentence, facts = facts, tables = I(list()))
      if (isTRUE(request$report)) result$volcanoes <- list()
      return(result)
    }

    cluster <- sc_partition(sc)
    cell_cluster <- as.integer(cluster)
    names_by_cell <- as.character(metadata$cell_type)
    if (length(names_by_cell) != ncol(sc) || anyNA(names_by_cell) || any(!nzchar(names_by_cell))) {
      fail("Name the clusters before comparing conditions.")
    }
    labels <- names_by_cell[match(seq_len(nlevels(cluster)), cell_cluster)]
    if (!identical(names_by_cell, labels[cell_cluster])) fail("The saved names do not agree within each cluster.")
    type <- match(labels, labels)
    type[labels == "Unknown"] <- which(labels == "Unknown")
    first <- unique(type)
    cell_type <- match(type[cell_cluster], first)
    cell_types <- labels[first]
    unknown <- cell_types == "Unknown"
    cell_types[unknown] <- paste0("Unknown (cluster ", levels(cluster)[first[unknown]], ")")
    path_labels <- cell_types
    naming <- sc_comparison_names(cell_types, conditions, "pb")
    folders <- naming$folders
    # A user-provided name can otherwise coincide with a generated Unknown label.
    cell_types <- make.unique(cell_types, sep = " #")

    sample_order <- order(match(assigned, conditions), na.last = NA, method = "radix")
    sample_names <- samples[sample_order]
    group <- factor(assigned[sample_order], levels = conditions)
    sizes <- tabulate(group, nbins = length(conditions))
    short <- sizes < 2L
    global_reason <- if (any(short)) paste0("Comparing conditions needs at least 2 samples in each condition; ",
                                           paste(paste(conditions[short], "has", sizes[short]), collapse = ", "), ".")
    shares_only <- !is.null(global_reason)
    sample_id <- match(metadata$sample, sample_names)
    used <- which(!is.na(sample_id))
    ns <- length(sample_names)
    group_id <- sample_id[used] + ns * (cell_type[used] - 1L)
    cells <- matrix(tabulate(group_id, ns * length(cell_types)), nrow = ns)
    keep <- cells >= min_cells
    abundance_warning <- paste("Genes changed in a cell type say what changed inside those cells.",
                     "A change in how many cells there are of a type is not tested here; the shares figure only shows it.")
    checks <- list()
    if (shares_only) {
      sentence <- paste(global_reason,
                        "With one sample, a difference between conditions can't be told apart from a difference between samples.",
                        "The figure shows each sample's share of each cell type.")
      checks <- c(list(sc_check("fail", sentence)), checks)
      checks[[length(checks) + 1L]] <- sc_check("warning", abundance_warning)
    }
    facts <- lapply(seq_along(cell_types), function(i) {
      sizes <- tabulate(group[keep[, i]], nbins = length(conditions))
      short <- sizes < 2L
      reason <- if (shares_only) global_reason else if (any(short)) {
        paste(paste0("only ", sizes[short], " ", conditions[short], " ",
                     ifelse(sizes[short] == 1L, "sample has", "samples have"),
                     " ", sc_number(min_cells), " or more of them"), collapse = "; ")
      }
      if (!shares_only && !is.null(reason)) {
        checks[[length(checks) + 1L]] <<- sc_check("warning", paste0(cell_types[i], ": ", reason, "."))
      }
      list(cell_type = cell_types[i], folder = folders[i], compared = is.null(reason), reason = reason,
           cells = sum(cells[, i]), samples = as.list(stats::setNames(sizes, conditions)),
           left_out = I(samples[is.na(assigned) | samples %in% sample_names[!keep[, i]]]), comparisons = I(list()))
    })

    compared <- vapply(facts, `[[`, logical(1), "compared")
    higher <- conditions[-1L]
    lower <- conditions[1L]
    comparison_labels <- paste(higher, "vs", lower)
    portable <- "results/pseudobulk"
    directory <- request$directory
    report <- isTRUE(request$report)
    method <- switch(s$method, deseq2 = "DESeq2", edger = "edgeR", limma = "limma",
                     fail("Choose DESeq2, edgeR or limma for Compare conditions."))
    # A single cell type in a pair has share one in every sample, so propeller cannot test it.
    share_pairs <- if (!shares_only) which(vapply(higher, function(level) {
      sum(colSums(cells[group %in% c(level, lower), , drop = FALSE]) > 0L) > 1L
    }, logical(1))) else integer()
    if (!shares_only && length(share_pairs) < length(higher)) {
      missing <- setdiff(seq_along(higher), share_pairs)
      checks[[length(checks) + 1L]] <- sc_check("warning", paste0(
        "propeller needs at least two cell types to test whether the shares changed. Not tested: ",
        paste(comparison_labels[missing], collapse = ", "), "."))
    }
    plot_packages <- c("scop", "ggplot2", "ggsci", "geomtextpath",
                       if (!shares_only) "ggrepel", if (length(share_pairs) > 1L) "patchwork")
    test_packages <- c(if (any(compared)) c(method, if (method == "limma") "edgeR"),
                       if (length(share_pairs)) "speckle")
    need_packages(unique(c(plot_packages, test_packages)))
    changed_files <- paste0("changed_", naming$stems, ".csv")
    count_files <- c("counts.csv", "samples.csv")
    files <- c("summary.csv", if (length(share_pairs)) "shares.csv",
               if (!shares_only) unlist(lapply(seq_along(folders), function(i) {
                 file.path(folders[i], c(count_files, if (compared[i]) changed_files))
               }), use.names = FALSE))
    sc_result_paths(directory, if (!shares_only) folders else character(), files)
    sc_result_paths(dirname(request$output), files = basename(request$output))

    condition_keys <- paste0("condition", seq_along(conditions))
    type_keys <- paste0("type", seq_along(cell_types))
    sc[["condition"]] <- condition_keys[match(assigned[match(metadata$sample, samples)], conditions)]
    sc[["cell_type"]] <- factor(cell_types[cell_type], levels = cell_types)
    names_by_gene <- sc[["RNA"]][[]]$gene_symbol
    names(names_by_gene) <- rownames(sc[["RNA"]])
    de <- stats::setNames(vector("list", length(higher)), naming$stems)
    tables <- list()
    plots <- list()
    colours <- unname(group_palette(factor(c("first", "second"), levels = c("first", "second"))))
    if (!shares_only) {
      if (!identical(sc_layers(sc, "counts"), "counts")) {
        sc <- SeuratObject::JoinLayers(sc, assay = "RNA", layers = "counts", new = "counts")
      }
      counts <- sc_layer(sc, "counts")
      if (!inherits(counts, "dgCMatrix")) fail("Compare conditions needs sparse raw RNA counts.")
      sc_verify_qc(sc, counts, SeuratObject::Misc(sc, slot = "sandhill_qc"))
      # Have scop/Seurat sum raw counts for the exported counts and diagnostics.
      # Keep grouping keys independent of user-provided sample or cell type names.
      aggregate_keys <- paste0("g", seq_along(cells))
      aggregate_group <- rep(NA_character_, ncol(sc))
      aggregate_group[used] <- aggregate_keys[group_id]
      sc[["sandhill_aggregate"]] <- aggregate_group
      bulk <- scop::AggregateExpression(sc, assays = "RNA", group.by = "sandhill_aggregate", verbose = FALSE)[["RNA"]]
      sc[["sandhill_aggregate"]] <- NULL
      genes <- rownames(bulk)
      rm(counts)
      pca <- vector("list", length(cell_types))
      for (i in seq_along(cell_types)) {
        selected <- which(keep[, i])
        kept_samples <- sample_names[selected]
        kept_groups <- as.character(group[selected])
        keys <- aggregate_keys[ns * (i - 1L) + selected]
        x <- as.matrix(bulk[, keys, drop = FALSE])
        colnames(x) <- kept_samples
        counts_table <- data.frame(gene = genes, x, check.names = FALSE)
        names(counts_table) <- c("gene", kept_samples)
        dir <- file.path(directory, folders[i])
        sc_write_csv(counts_table, file.path(dir, count_files[1L]))
        sc_write_csv(data.frame(sample = kept_samples, condition = kept_groups), file.path(dir, count_files[2L]))

        if (length(selected) >= 2L) {
          logged <- log_cpm(x)
          variance <- row_variances(logged)
          top <- utils::head(order(variance, decreasing = TRUE), 500L)
          if (length(top) >= 2L && any(variance[top] > 0)) {
            pc <- stats::prcomp(t(logged[top, , drop = FALSE]), rank. = 2L)$x
            pca[[i]] <- data.frame(folder = folders[i], sample = kept_samples, condition = group[selected],
                                   pc1 = pc[, 1L], pc2 = pc[, 2L])
          }
          if (compared[i]) {
            for (text in group_similarity(logged, kept_groups, top[variance[top] > 0])) {
              checks[[length(checks) + 1L]] <- sc_check("warning", paste0(cell_types[i], ": ", text))
            }
          }
        }
      }
      rm(bulk)
      if (any(compared)) {
        sc[["sandhill_de_type"]] <- ifelse(compared[cell_type], type_keys[cell_type], NA_character_)
        tool <- "DEtest_sandhill_de_type"
        for (j in seq_along(higher)) {
          sc <- scop::RunDEtest(sc, group.by = "sandhill_de_type", group1 = condition_keys[j + 1L],
                                group2 = condition_keys[1L], sample_col = "sample", condition_col = "condition",
                                min.cells.sample = min_cells, test.use = method, layer = "counts", assay = "RNA",
                                only.pos = FALSE, fc.threshold = 1, p.adjust.method = "BH", seed = 42L, verbose = FALSE)
          # scop stores one result per grouping column and method, not per contrast.
          de[[j]] <- sc@tools[[tool]][[paste0("AllMarkers_", method)]]
          sc@tools[[tool]] <- NULL
        }
        threshold <- sprintf("abs(avg_log2FC) > %.17g & p_val_adj < %.17g", cutoffs$lfc, cutoffs$padj)
        for (i in which(compared)) {
          facts[[i]]$comparisons <- I(lapply(seq_along(higher), function(j) {
            tab <- sc_compare_genes(de[[j]], type_keys[i])
            changes <- de_changes(tab$log2FoldChange, tab$padj, list(cutoffs = cutoffs))
            name <- naming$tables[i, j, 1L]
            relative <- file.path(folders[i], changed_files[j])
            file <- file.path(portable, relative)
            if (method == "DESeq2") tab$average_expression <- expm1(log(10) * tab$average_expression)
            names(tab)[names(tab) == "average_expression"] <- if (method == "DESeq2") "baseMean" else "AveExpr"
            sc_write_csv(tab, file.path(directory, relative))
            tables[[length(tables) + 1L]] <<- c(describe_table(name, tab), list(file = file))
            title <- if (!report) paste0(cell_types[i], ": ", comparison_labels[j])
            if (any(changes$tested)) {
              tested <- changes$tested
              r <- data.frame(gene = tab$gene[tested], avg_log2FC = tab$log2FoldChange[tested],
                              p_val = tab$pvalue[tested], p_val_adj = tab$padj[tested])
              figure <- scop::VolcanoPlot(res = r, DE_threshold = threshold,
                                          x_metric = "avg_log2FC", y_metric = "p_val_adj",
                                          palcolor = c(colours[1L], "grey90", colours[2L]), verbose = FALSE) +
                ggplot2::labs(title = title, x = bquote(log[2] ~ "fold change" ~ .(paste0("(", comparison_labels[j], ")"))),
                              y = expression(-log[10] ~ "adjusted p-value")) +
                ggplot2::scale_x_continuous(labels = decimal_labels) + ggplot2::scale_y_continuous(labels = decimal_labels)
              figure <- sc_volcano_names(figure, lower, higher[j], colours[1:2])
            } else {
              figure <- sc_no_results_plot("No genes had a fold change and an adjusted p-value.", title)
            }
            plots[[name]] <<- figure
            list(higher = higher[j], lower = lower, table = name, file = file, tested = sum(changes$tested),
                 up = length(changes$up), down = length(changes$down))
          }))
        }
      }
    }

    summary <- do.call(rbind, lapply(facts, function(fact) {
      comparisons <- fact$comparisons
      data.frame(cell_type = fact$cell_type,
                 comparison = if (fact$compared) comparison_labels else NA_character_,
                 samples = paste(paste(conditions, unlist(fact$samples, use.names = FALSE), sep = ": "), collapse = "; "),
                 cells = fact$cells, tested = if (fact$compared) vapply(comparisons, `[[`, numeric(1), "tested") else NA_integer_,
                 higher = if (fact$compared) vapply(comparisons, `[[`, numeric(1), "up") else NA_integer_,
                 lower = if (fact$compared) vapply(comparisons, `[[`, numeric(1), "down") else NA_integer_,
                 reason = if (fact$compared) NA_character_ else fact$reason)
    }))
    sc_write_csv(summary, file.path(directory, "summary.csv"))

    type_labels <- stats::setNames(cell_types, folders)
    if (!shares_only) {
      n <- sum(compared)
      total_changed <- summary$higher + summary$lower
      sentence <- paste0("Compared ", sc_number(n), " of ", sc_number(length(cell_types)), " cell types",
                         if (n) "; no genes passed the cutoffs." else "; none kept at least 2 samples in every condition.")
      if (any(total_changed > 0, na.rm = TRUE)) {
        best <- which.max(total_changed)
        sentence <- paste0("In ", sc_number(n), " of ", sc_number(length(cell_types)), " cell types: most changed in ",
                           summary$cell_type[best], " (", sc_number(summary$higher[best]), " genes higher, ",
                           sc_number(summary$lower[best]), " lower in ", higher[match(summary$comparison[best], comparison_labels)], ").")
      }
      if (n) {
        bars <- summary[!is.na(summary$comparison), ]
        bars$folder <- factor(rep(folders[compared], each = length(higher)), levels = folders)
        bars$comparison <- factor(bars$comparison, levels = comparison_labels)
        bars <- rbind(transform(bars, change = "up", genes = higher), transform(bars, change = "down", genes = lower))
        bars$change <- factor(bars$change, levels = c("up", "down"))
        p <- ggplot2::ggplot(bars, ggplot2::aes(folder, genes, fill = change)) +
          ggplot2::scale_y_continuous(labels = decimal_labels) +
          ggplot2::geom_col(position = "dodge") + ggplot2::scale_x_discrete(labels = type_labels) +
          plot_scale("fill", limits = c("up", "down"), labels = c("Higher", "Lower")) +
          ggplot2::labs(title = "Genes higher and lower by cell type", subtitle = if (length(higher) == 1L) comparison_labels,
                        x = NULL, y = "Genes", fill = NULL)
        if (length(higher) > 1L) p <- p + ggplot2::facet_wrap(ggplot2::vars(comparison))
        render(p + plot_theme(angled_x = TRUE), "changed-genes-by-cell-type", "Genes higher and lower by cell type")
      }
      coordinates <- do.call(rbind, pca)
      if (is.null(coordinates)) coordinates <- data.frame(folder = character(), condition = group[FALSE],
                                                         pc1 = numeric(), pc2 = numeric(), sample = character())
      coordinates$folder <- factor(coordinates$folder, levels = folders)
      missing_pca <- folders[!lengths(pca)]
      unavailable <- data.frame(folder = factor(missing_pca, levels = folders),
                                pc1 = rep(0, length(missing_pca)), pc2 = rep(0, length(missing_pca)),
                                text = rep("Not enough variation for PCA", length(missing_pca)))
      limits <- range(c(0, coordinates$pc1, coordinates$pc2))
      p <- ggplot2::ggplot(coordinates, ggplot2::aes(pc1, pc2)) +
        ggplot2::scale_x_continuous(labels = decimal_labels) + ggplot2::scale_y_continuous(labels = decimal_labels) +
        ggplot2::geom_point(ggplot2::aes(colour = condition), size = 2.6) +
        ggrepel::geom_text_repel(ggplot2::aes(label = sample), max.overlaps = Inf, seed = 42L, size = 3) +
        ggplot2::geom_text(data = unavailable, ggplot2::aes(label = text)) +
        plot_scale("colour", groups = group, limits = levels(group), drop = FALSE) +
        ggplot2::facet_wrap(ggplot2::vars(folder), labeller = ggplot2::as_labeller(type_labels)) +
        ggplot2::coord_fixed(xlim = limits, ylim = limits) +
        ggplot2::labs(title = "Sample PCA by cell type", x = "PC1", y = "PC2", colour = "Condition")
      render(p + plot_theme(), "sample-pca-by-cell-type", "Sample PCA by cell type")
    }
    sc[["sample"]] <- factor(metadata$sample, levels = c(sample_names, unassigned))
    render(scop::CellStatPlot(sc, stat.by = "cell_type", group.by = "sample",
                              cells = colnames(sc)[used], plot_type = "bar", stat_type = "percent",
                              palcolor = group_palette(sc[[]]$cell_type), NA_stat = FALSE,
                              title = "Each sample's share of each cell type", xlab = "Sample",
                              ylab = "Share of cells (%)", seed = 42L) +
             ggplot2::guides(fill = ggplot2::guide_legend(title = "Cell type")),
           "cell-type-shares", "Each sample's share of each cell type")
    pairs <- lapply(share_pairs, function(j) c(condition_keys[j + 1L], condition_keys[1L]))
    share_result <- sc_share_test(sc, pairs, higher[share_pairs], lower, colours)
    shares <- list()
    if (length(share_result)) {
      tab <- share_result$table
      sc_write_csv(tab, file.path(directory, "shares.csv"))
      tables[[length(tables) + 1L]] <- c(describe_table("pb_shares", tab), list(file = file.path(portable, "shares.csv")))
      shares <- lapply(seq_len(nrow(tab)), function(i) as.list(tab[i, 1:5]))
      render(if (length(share_result$plots) == 1L) share_result$plots[[1L]] else
               patchwork::wrap_plots(share_result$plots, guides = "collect"),
             "cell-type-share-changes", "Cell type share changes",
             width = if (length(share_result$plots) > 1L) 2400L else 1600L)
    }

    # Pathways depends only on this artifact, not on Console variables or CSV rounding.
    # Retain the exact cutoffs and native, unfiltered statistics for every contrast.
    archive <- list(cutoffs = cutoffs, cell_types = cell_types, labels = path_labels, conditions = conditions,
                    method = method, min_cells = min_cells, compared = compared, symbols = names_by_gene, de = de)
    # Read back, as R says nothing when the disk is full at the very end.
    tryCatch({
      saveRDS(archive, request$output)
      invisible(readRDS(request$output))
    }, error = function(e) {
      fail(paste0("Could not save ", basename(request$output), ": ", conditionMessage(e)))
    })
    output <- request$output
    if (startsWith(output, "/")) {
      root <- sub("/$", "", dirname(dirname(directory)))
      output <- substring(output, nchar(root) + 2L)
    }

    if (!report) {
      volcano_files <- sc_figure_names(request, naming, "volcano")
      for (i in which(compared)) {
        for (j in seq_along(higher)) {
          comparison <- facts[[i]]$comparisons[[j]]
          render(plots[[comparison$table]], volcano_files[i, j],
                 paste0("Volcano: ", cell_types[i], ": ", comparison_labels[j]))
        }
      }
    }
    methods <- paste(c(if (!any(compared)) "No differential expression test was run.",
                       methods,
                       if (!shares_only) paste("Summary cell counts include assigned samples below the cutoff.",
                                              "PCA used log2(CPM + 1) from the 500 most variable genes, or all genes if fewer.",
                                              "The sample similarity check used Pearson correlation on the variable genes."),
                       if (any(compared)) paste0(
                         "scop's RunDEtest compared each condition against the reference using ",
                         switch(method, DESeq2 = "DESeq2's Wald test with ratio or positive-count size factors",
                                edgeR = "edgeR's quasi-likelihood F-test with TMM normalization",
                                limma = "limma-voom's moderated t-test with TMM normalization"), ". ",
                         "Each comparison used an unpaired ~ condition design. Donor IDs and batch were not modeled. ",
                         if (method != "DESeq2") "Genes with low expression were filtered with edgeR's filterByExpr. ",
                         "Benjamini-Hochberg correction was applied within each cell type and comparison. ",
                         "The tested column counts genes with a finite fold change and adjusted p-value. ",
                         "Displayed fold changes are unshrunk; changed genes have an adjusted p below ", cutoffs$padj,
                         " and an absolute log2 fold change above ", cutoffs$lfc, "."),
                       if (length(shares)) paste(
                         "propeller tests whether each cell type's share changed between conditions, using the samples as replicates.",
                         "scop used speckle's unpaired moderated t-test on logit-transformed shares and BH adjustment across cell types per comparison.",
                         "Effects are log2 ratios of mean sample shares with 95% percentile bootstrap intervals (1,000 resamples).",
                         "The seed was 42."),
                       if (any(!compared)) paste0("Not compared: ", paste(paste(cell_types[!compared],
                         vapply(facts[!compared], `[[`, character(1), "reason"), sep = ": "), collapse = "; "),
                         if (!shares_only) "."),
                       sc_versions(unique(c(packages, plot_packages, test_packages)))), collapse = " ")
    result <- list(sentence = sentence, table = describe_table("pb_summary", summary), tables = I(tables),
                   facts = list(cell_types = I(facts), shares = I(shares), checks = I(checks), methods = methods,
                                outputs = I(c(file.path(portable, files), output))))
    if (report) result$volcanoes <- plots
    result
  }

  sc_pathway_genesets <- function(directory, db, organism, species, report, recorded) {
    sc_result_paths(directory)
    prefix <- paste(db, organism, sep = "-")
    pattern <- paste0("^", prefix, "-([A-Za-z0-9_.-]+)\\.gmt$")
    saved <- if (report && !is.null(recorded)) recorded else
      sort(list.files(directory, pattern = pattern), decreasing = TRUE)
    if (report && (!length(saved) || !grepl(pattern, saved[1L]))) {
      fail("The saved gene set file is missing. Run Pathways again before making the report.")
    }
    if (length(saved)) {
      name <- saved[1L]
      sc_result_paths(directory, files = name)
      if (!file.exists(file.path(directory, name))) {
        fail(paste0("The saved gene set file ", name, " is missing. Run Pathways again before making the report."))
      }
    } else {
      prepared <- scop::PrepareDB(species = species, db = db, db_IDtypes = "symbol", verbose = FALSE)
      found <- prepared[[species]][[db]]
      mapping <- found$TERM2GENE[, c("Term", "symbol"), drop = FALSE]
      if (is.null(mapping) || !nrow(mapping)) fail(paste0("No ", db, " gene sets were found for ", organism, "."))
      valid <- function(x) !is.na(x) & nzchar(x) & !grepl("[\t\r\n]", x)
      mapping <- mapping[valid(mapping$Term) & valid(mapping$symbol), , drop = FALSE]
      if (!nrow(mapping)) fail(paste0("No ", db, " gene sets were found for ", organism, "."))
      genes <- lapply(split(mapping$symbol, mapping$Term), function(x) sort(unique(x)))
      ids <- names(genes)
      descriptions <- found$TERM2NAME$Name[match(ids, found$TERM2NAME$Term)]
      descriptions <- trimws(gsub("[\t\r\n]+", " ", descriptions))
      unnamed <- is.na(descriptions) | !nzchar(descriptions)
      descriptions[unnamed] <- ids[unnamed]
      version <- gsub("[^A-Za-z0-9_.-]", "_", paste(as.character(found$version), collapse = "_"))
      version <- if (nzchar(version)) substr(version, 1L, 128L) else "unknown"
      name <- paste0(prefix, "-", version, ".gmt")
      sc_result_paths(directory, files = name)
      if (!dir.exists(directory)) dir.create(directory, recursive = TRUE)
      part <- tempfile(".sandhill-gmt-", tmpdir = directory)
      on.exit(unlink(part))
      written <- tryCatch({
        writeLines(paste(ids, descriptions, vapply(genes, paste, character(1), collapse = "\t"), sep = "\t"), part)
        file.rename(part, file.path(directory, name))
      }, error = function(e) FALSE)
      if (!isTRUE(written)) fail("Could not save the gene sets in the results folder.")
    }
    # GMT stores the stable term ID, its description, then the gene symbols.
    lines <- readLines(file.path(directory, name), warn = FALSE, encoding = "UTF-8")
    parts <- strsplit(lines[nzchar(lines)], "\t", fixed = TRUE)
    if (!length(parts) || any(lengths(parts) < 3L)) fail(paste0(name, " is not a gene set GMT file."))
    ids <- vapply(parts, `[`, character(1), 1L)
    descriptions <- vapply(parts, `[`, character(1), 2L)
    genes <- lapply(parts, function(row) row[-c(1L, 2L)])
    t2g <- unique(data.frame(Term = rep(ids, lengths(genes)), symbol = unlist(genes, use.names = FALSE)))
    t2g <- t2g[nzchar(t2g$Term) & nzchar(t2g$symbol), , drop = FALSE]
    if (!nrow(t2g)) fail(paste0(name, " has no gene sets."))
    t2n <- data.frame(Term = ids, Name = ifelse(nzchar(descriptions), descriptions, ids))
    list(file = file.path("results", "genesets", name), version = sub(pattern, "\\1", name),
         TERM2GENE = t2g, TERM2NAME = t2n[!duplicated(t2n$Term), , drop = FALSE])
  }

  sc_pathway_terms <- function(result, direction, gsea, cutoff, sem_data) {
    tab <- result$enrichment
    if (is.null(tab) || !nrow(tab) || !any(tab$Groups == direction)) {
      if (gsea) {
        return(data.frame(ID = character(), Description = character(), setSize = integer(),
                          enrichmentScore = numeric(), NES = numeric(), pvalue = numeric(),
                          p.adjust = numeric(), core_enrichment = character(), Groups = character()))
      }
      return(data.frame(ID = character(), Description = character(), GeneRatio = character(), BgRatio = character(),
                        FoldEnrichment = numeric(), pvalue = numeric(), p.adjust = numeric(), geneID = character(),
                        Count = integer(), Groups = character()))
    }
    tab <- tab[tab$Groups == direction, , drop = FALSE]
    if (!is.null(sem_data)) {
      # Supplying TERM2GENE makes scop call the database "custom", so its GO
      # branch cannot run. Use the same simplify method on the saved GMT's results.
      native <- result$results[[paste0(direction, "-custom")]]
      if (gsea) native@setType <- sem_data@ont else native@ontology <- sem_data@ont
      passing <- which(is.finite(tab$p.adjust) & tab$p.adjust < cutoff)
      groups <- if (gsea) split(passing, sign(tab$NES[passing])) else list(passing)
      keep <- rep(TRUE, nrow(tab))
      for (rows in groups) {
        if (length(rows) < 2L) next
        native@result <- tab[rows, , drop = FALSE]
        simplified <- clusterProfiler::simplify(native, cutoff = 0.7, measure = "Wang", semData = sem_data)
        keep[rows] <- tab$ID[rows] %in% simplified@result$ID
      }
      tab <- tab[keep, , drop = FALSE]
    }
    tab[order(tab$p.adjust, tab$pvalue, tab$ID), , drop = FALSE]
  }

  sc_pathway_plot <- function(tab, gsea, higher, lower, direction, db, cutoff, title) {
    tab <- tab[is.finite(tab$p.adjust) & tab$p.adjust < cutoff, , drop = FALSE]
    if (!nrow(tab)) return(sc_no_results_plot("No terms passed the adjusted p-value cutoff.", title))
    if (gsea) {
      tab$Count <- lengths(strsplit(tab$core_enrichment, "/", fixed = TRUE))
      tab$Groups <- ifelse(tab$NES > 0, paste("Higher in", higher), paste("Higher in", lower))
    } else {
      tab$Groups <- paste("Higher in", if (direction == "up") higher else lower)
    }
    colours <- if (gsea) group_palette(factor(tab$Groups, levels = unique(tab$Groups)))
    scop::EnrichmentPlot(res = list(enrichment = tab), db = db, plot_type = if (gsea) "bar" else "dot",
                         split_by = "Groups", color_by = "Groups", padjustCutoff = cutoff,
                         palette = "d3-category10", palcolor = colours, seed = 42L, verbose = FALSE) +
      ggplot2::labs(title = title)
  }

  sc_pathways <- function(request, render) {
    cutoffs <- sc_compare_cutoffs(request$cutoffs)
    invalid <- function() fail("Run Compare conditions to make the saved results for Pathways.")
    archive <- tryCatch(readRDS(request$input), error = function(e) invalid())
    if (!is.list(archive) || !is.character(archive$cell_types) || !sc_ids(archive$cell_types) ||
        !is.character(archive$labels) || anyNA(archive$labels) || any(!nzchar(archive$labels)) ||
        length(archive$labels) != length(archive$cell_types) ||
        !is.character(archive$conditions) || length(archive$conditions) < 2L || !sc_ids(archive$conditions) ||
        !is.logical(archive$compared) || anyNA(archive$compared) ||
        length(archive$compared) != length(archive$cell_types) || !is.character(archive$symbols) ||
        !is.list(archive$de) || length(archive$de) != length(archive$conditions) - 1L ||
        (any(archive$compared) && !all(vapply(archive$de, is.data.frame, logical(1))))) invalid()
    if (!identical(cutoffs, archive$cutoffs)) {
      fail("The gene cutoffs do not match the saved Compare conditions results. Run Compare conditions again.")
    }

    s <- request$settings
    gsea <- switch(s$method, ora = FALSE, gsea = TRUE, fail("Choose over-representation or GSEA for Pathways."))
    db <- s$db
    if (!db %in% c("GO_BP", "GO_CC", "GO_MF", "KEGG", "Reactome", "WikiPathway", "TRRUST")) {
      fail("Choose a supported gene set database for Pathways.")
    }
    organism <- request$organism
    species <- switch(organism, human = "Homo_sapiens", mouse = "Mus_musculus",
                      fail("Pathways are available for human and mouse genes only."))
    simplify <- isTRUE(s$simplify)
    if (simplify && !startsWith(db, "GO_")) fail("Only Gene Ontology terms can be simplified.")
    directory <- request$directory
    portable <- "results/pathways"
    report <- isTRUE(request$report)
    directions <- if (gsea) "gsea" else c("up", "down")
    versions <- c("scop", if (gsea) c("clusterProfiler", "fgsea"), if (simplify) c("clusterProfiler", "GOSemSim", "GO.db"))
    need_packages(unique(c(versions, "ggplot2")))
    if (gsea && !"by" %in% names(formals(clusterProfiler::GSEA))) {
      need_packages("enrichit")
      if (!"as_gseaResult" %in% getNamespaceExports("enrichit")) {
        fail("Update the R package enrichit to run GSEA with this version of clusterProfiler.")
      }
      versions <- c(versions, "enrichit")
    }
    sem_data <- if (simplify) GOSemSim::godata(ont = sub("^GO_", "", db), computeIC = FALSE)
    naming <- sc_comparison_names(archive$labels, archive$conditions, "pw", directions)
    # One figure for each direction (Juanjose, 2026-12-12, Q1274): side by
    # side in one picture, the terms' names ran into one another.
    pathway_files <- lapply(stats::setNames(nm = directions), function(direction) {
      sc_figure_names(request, naming, if (gsea) "gsea" else paste0("enrichment-", direction))
    })
    lower <- archive$conditions[1L]
    higher <- archive$conditions[-1L]
    cache <- NULL
    tables <- pathways <- checks <- plots <- list()
    outputs <- character()
    if (gsea) set.seed(42L)
    for (i in which(archive$compared)) {
      folder <- naming$folders[i]
      cell_type <- archive$cell_types[i]
      for (j in seq_along(higher)) {
        title <- paste0(cell_type, ": ", higher[j], " vs ", lower)
        fact <- list(cell_type = cell_type, folder = folder, higher = higher[j], lower = lower,
                     up = 0L, down = 0L, tables = list())
        de <- sc_compare_genes(archive$de[[j]], paste0("type", i))
        symbols <- unname(archive$symbols[de$gene])
        tested <- which(is.finite(de$log2FoldChange) & is.finite(de$padj) & is.finite(de$pvalue) &
                        !is.na(symbols) & nzchar(symbols))
        # For repeated symbols, choose the most expressed tested row, not the one
        # with the smallest p-value. This also avoids counting one gene twice.
        if (anyDuplicated(symbols[tested])) {
          tested <- tested[order(-de$average_expression[tested], de$gene[tested])]
          tested <- tested[!duplicated(symbols[tested])]
        }
        de <- de[tested, , drop = FALSE]
        symbols <- symbols[tested]
        if (gsea) {
          score <- sign(de$log2FoldChange) * -log10(pmax(de$pvalue, .Machine$double.xmin))
          inputs <- list(gsea = symbols)
          if (length(score) < 2L || !any(score != score[1L])) {
            checks[[length(checks) + 1L]] <- sc_check("warning", paste0(title, ": no usable ranking of tested genes."))
            inputs$gsea <- character()
          }
        } else {
          changes <- de_changes(de$log2FoldChange, de$padj, list(cutoffs = cutoffs))
          inputs <- list(up = symbols[changes$up], down = symbols[changes$down])
          for (d in which(lengths(inputs) == 0L)) {
            checks[[length(checks) + 1L]] <- sc_check("warning", paste0(
              title, ": no genes were higher in ", c(higher[j], lower)[d], " at the Compare conditions cutoffs."))
          }
        }

        active <- which(lengths(inputs) > 0L)
        figures <- subtitles <- list()
        captions <- character()
        if (length(active)) {
          if (is.null(cache)) cache <- sc_pathway_genesets(genesets_folder(request, dirname(directory)),
                                                           db, organism, species, report, request$genesets)
          result <- NULL
          term_genes <- cache$TERM2GENE
          if (gsea) {
            if (any(term_genes$symbol %in% symbols)) {
              result <- scop::RunGSEA(geneID = symbols, geneScore = score, geneID_groups = rep("gsea", length(score)),
                                     species = species, db = db, TERM2GENE = term_genes, TERM2NAME = cache$TERM2NAME,
                                     minGSSize = s$min_size, maxGSSize = s$max_size, verbose = FALSE)
            }
          } else {
            # scop has no universe argument. Intersecting the annotation with
            # tested symbols gives the correct background of annotated tested genes.
            term_genes <- term_genes[term_genes$symbol %in% symbols, , drop = FALSE]
            annotated <- lapply(inputs, intersect, y = unique(term_genes$symbol))
            if (any(lengths(annotated))) {
              result <- scop::RunEnrichment(geneID = unlist(annotated, use.names = FALSE),
                                            geneID_groups = rep(directions, lengths(annotated)),
                                            species = species, db = db, TERM2GENE = term_genes, TERM2NAME = cache$TERM2NAME,
                                            backend = if (simplify) "r" else "cpp",
                                            minGSSize = s$min_size, maxGSSize = s$max_size, verbose = FALSE)
            }
          }
          for (d in active) {
            direction <- directions[d]
            tab <- sc_pathway_terms(result, direction, gsea, s$term_padj, sem_data)
            tab$Database <- rep(db, nrow(tab))
            tab$Version <- rep(cache$version, nrow(tab))
            passing <- is.finite(tab$p.adjust) & tab$p.adjust < s$term_padj
            if (gsea) {
              fact$up <- sum(passing & tab$NES > 0, na.rm = TRUE)
              fact$down <- sum(passing & tab$NES < 0, na.rm = TRUE)
            } else {
              fact[[direction]] <- sum(passing)
            }
            name <- naming$tables[i, j, d]
            relative <- file.path(folder, paste0(naming$stems[j], "_", direction, ".csv"))
            file <- file.path(portable, relative)
            sc_result_paths(directory, folder, relative)
            caption <- if (gsea) "Gene set enrichment" else paste("Higher in", c(higher[j], lower)[d])
            figure <- sc_pathway_plot(tab, gsea, higher[j], lower, direction, db, s$term_padj,
                                      if (!report) caption)
            saved <- flat_table(tab)
            names(saved)[1:2] <- c("term_id", "term_name")
            sc_write_csv(saved, file.path(directory, relative))
            tables[[length(tables) + 1L]] <- c(describe_table(name, saved), list(file = file))
            fact$tables[[length(fact$tables) + 1L]] <- list(direction = direction, table = name, file = file)
            outputs <- c(outputs, file)
            figures[[name]] <- figure
            captions[name] <- caption
            # A figure with terms names its direction above its panel; one
            # without has only the words that no terms passed.
            if (!gsea && !any(passing)) subtitles[[name]] <- caption
          }
        }
        fact$tables <- I(fact$tables)
        pathways[[length(pathways) + 1L]] <- fact
        if (report) {
          plots <- c(plots, figures)
        } else {
          for (d in active) {
            name <- naming$tables[i, j, d]
            # The direction first: a caption cut short in the step still says it.
            label <- if (gsea) paste0("Gene set enrichment: ", title) else
              paste0("Pathway enrichment, ", sub("^Higher", "higher", captions[[name]]), ": ", title)
            render(figures[[name]] + ggplot2::labs(title = title, subtitle = subtitles[[name]]),
                   pathway_files[[directions[d]]][i, j], label)
          }
        }
      }
    }
    genesets <- if (is.null(cache)) character() else cache$file
    terms <- sum(vapply(pathways, function(fact) fact$up + fact$down, numeric(1)))
    sentence <- if (!length(pathways)) {
      "No cell types were compared, so there were no pathways to test."
    } else if (!length(tables)) {
      if (gsea) "No comparison had a usable ranking of tested genes." else "No genes passed the Compare conditions cutoffs."
    } else if (!terms) {
      "No terms passed the adjusted p-value cutoff."
    } else {
      paste0(sc_number(terms), if (terms == 1L) " term passed" else " terms passed", " the adjusted p-value cutoff.")
    }
    methods <- paste(c(
      if (gsea) paste("scop's RunGSEA ranked all tested gene symbols by sign of the log2 fold change times",
                      "-log10 of the raw p-value, using seed 42. Positive enrichment favours the non-reference condition.")
      else paste0("scop's RunEnrichment tested higher and lower genes separately per cell type and comparison. ",
                  "Genes passed with an adjusted p below ", cutoffs$padj, " and an absolute log2 fold change above ",
                  cutoffs$lfc, ". The background was the tested gene symbols present in the saved database."),
      "For repeated symbols, the most expressed tested row represented each gene.",
      if (!is.null(cache)) paste0("Gene sets: ", db, " for ", species, ", version ", cache$version, ", read from ", cache$file, "."),
      if (!is.null(cache)) paste0("Gene set sizes were limited to ", s$min_size, " to ", s$max_size,
                                 " genes in the analysis background. Terms passed with a Benjamini-Hochberg adjusted p below ",
                                 s$term_padj, ", adjusted per analysis."),
      if (simplify) "Redundant passing GO terms were simplified using Wang similarity (cutoff 0.7).",
      sc_versions(unique(versions))), collapse = " ")
    out <- list(sentence = sentence, tables = I(tables),
                facts = list(pathways = I(pathways), genesets = I(genesets), outputs = I(c(genesets, outputs)),
                             checks = I(checks), methods = methods))
    if (report) out$plots <- plots
    out
  }

  workbook_names <- function(nms) {
    used <- character()
    for (i in seq_along(nms)) {
      base <- gsub("[\\[\\]:*?/\\\\]", "_", nms[i], perl = TRUE)
      base <- sub("^'+", "", trimws(base))
      short <- function(width) sub("'+$", "", substr(base, 1L, width))
      name <- short(31L)
      if (!nzchar(name)) base <- name <- "Sheet"
      j <- 1L
      while (tolower(name) %in% used) {
        suffix <- paste0("_", j)
        name <- paste0(short(31L - nchar(suffix)), suffix)
        j <- j + 1L
      }
      used <- c(used, tolower(name))
      nms[i] <- name
    }
    nms
  }

  # ---- Bulk ATAC-seq: the Guide after the peaks (Juanjose, 2026-12-06;
  # docs/design/atacseq-plan.md, section 7). Regions are the consensus regions
  # in results/peaks/regions.bed: chromosome, start, end, the region's name and
  # its strongest summit (columns 7 and 8). ----

  atac_number <- function(x) format(x, big.mark = ",", scientific = FALSE, trim = TRUE)

  atac_regions <- function(file) {
    if (!file.exists(file)) fail("The consensus regions are missing. Find the peaks again.")
    bed <- tryCatch(utils::read.table(file, sep = "\t", quote = "", comment.char = "", header = FALSE,
                                      stringsAsFactors = FALSE,
                                      colClasses = c("character", "numeric", "numeric", "character", "NULL", "NULL",
                                                     "numeric", "numeric")),
                    error = function(e) fail("The consensus regions can't be read."))
    names(bed) <- c("chr", "start", "end", "id", "summit", "summit_end")
    if (!nrow(bed) || anyDuplicated(bed$id)) fail("The consensus regions are empty or name a region twice.")
    bed
  }

  # The gene table Nearby genes uses: made once per reference release from its
  # annotation, kept beside BWA's index (question 788). The daemon holds the
  # folder's build lock while this runs.
  atac_gene_table <- function(gtf, folder) {
    db <- file.path(folder, "genes.sqlite")
    names_file <- file.path(folder, "gene-names.tsv")
    if (file.exists(db) && file.exists(names_file)) return(list(db = db, names = names_file, built = FALSE))
    if (!file.exists(gtf)) fail("The reference annotation is missing. Check the reference in Sandhill's Files.")
    dir.create(folder, recursive = TRUE, showWarnings = FALSE)
    txdb <- tryCatch(suppressMessages(suppressWarnings(txdbmaker::makeTxDbFromGFF(gtf, format = "gtf"))),
                     error = function(e) fail(paste0("Could not make the gene table from the annotation: ", conditionMessage(e))))
    partial <- tempfile("genes-", tmpdir = folder, fileext = ".sqlite")
    AnnotationDbi::saveDb(txdb, partial)
    genes <- suppressWarnings(rtracklayer::import(gtf, format = "gtf", feature.type = "gene"))
    meta <- S4Vectors::mcols(genes)
    gene_names <- if (is.null(meta$gene_name)) as.character(meta$gene_id) else as.character(meta$gene_name)
    named <- tempfile("names-", tmpdir = folder, fileext = ".tsv")
    utils::write.table(data.frame(gene_id = as.character(meta$gene_id), gene_name = gene_names),
                       named, sep = "\t", quote = FALSE, row.names = FALSE)
    if (!file.rename(partial, db) || !file.rename(named, names_file)) fail("Could not keep the gene table in the reference folder.")
    list(db = db, names = names_file, built = TRUE)
  }

  # ChIPseeker's genomic annotation as Sandhill names it, in ChIPseeker's order.
  atac_places <- c(`Promoter (<=1kb)` = "Promoter (≤ 1 kb)", `Promoter (1-2kb)` = "Promoter (1–2 kb)",
                   `Promoter (2-3kb)` = "Promoter (2–3 kb)", `5' UTR` = "5′ UTR", `3' UTR` = "3′ UTR",
                   `1st Exon` = "First exon", `Other Exon` = "Other exon", `1st Intron` = "First intron",
                   `Other Intron` = "Other intron", `Downstream (<=300)` = "Downstream (≤ 300 b)",
                   `Distal Intergenic` = "Between genes")

  # Each region's place, from ChIPseeker's annotation text: a promoter by its
  # distance band, else the feature it falls in.
  atac_place <- function(annotation) {
    a <- as.character(annotation)
    out <- rep("Between genes", length(a))
    out[startsWith(a, "Downstream")] <- "Downstream"
    out[grepl("^Intron", a)] <- ifelse(grepl("intron 1 of", a[grepl("^Intron", a)]), "First intron", "Other intron")
    out[grepl("^Exon", a)] <- ifelse(grepl("exon 1 of", a[grepl("^Exon", a)]), "First exon", "Other exon")
    out[startsWith(a, "3' UTR")] <- "3′ UTR"
    out[startsWith(a, "5' UTR")] <- "5′ UTR"
    out[startsWith(a, "Promoter")] <- "Promoter"
    out
  }

  atac_nearby <- function(request, render) {
    s <- request$settings
    w <- region_words(s$chip)
    saved <- file.path(s$directory, "regions_nearby.csv")
    if (isTRUE(request$report) && file.exists(saved)) {
      out <- utils::read.csv(saved, stringsAsFactors = FALSE, check.names = FALSE)
      assign(s$output, out, envir = .GlobalEnv)
      return(list(table = describe_table(s$output, out), facts = list(regions = nrow(out))))
    }
    need_packages(c("ChIPseeker", "txdbmaker", "rtracklayer", "AnnotationDbi", "GenomicRanges", "ggplot2",
                    if (isTRUE(s$wide)) "GenomicFeatures"))
    bed <- atac_regions(s$regions)
    promoter <- if (is.null(s$promoter)) 3000 else as.numeric(s$promoter)
    if (!is.finite(promoter) || promoter <= 0) fail("Choose a promoter distance above zero.")
    gene_table <- atac_gene_table(s$gtf, s$gene_table)
    txdb <- AnnotationDbi::loadDb(gene_table$db)
    gr <- GenomicRanges::GRanges(bed$chr, IRanges::IRanges(bed$start + 1, bed$end), name = bed$id)
    known <- as.character(GenomicRanges::seqnames(gr)) %in% GenomeInfoDb::seqlevels(txdb)
    if (!any(known)) fail("None of the regions are on chromosomes the gene table knows.")
    anno <- suppressMessages(suppressWarnings(
      ChIPseeker::annotatePeak(gr[known], TxDb = txdb, tssRegion = c(-promoter, promoter), verbose = FALSE)))
    df <- as.data.frame(anno)
    names_tab <- utils::read.table(gene_table$names, sep = "\t", header = TRUE, quote = "", comment.char = "",
                                   stringsAsFactors = FALSE)
    symbol <- names_tab$gene_name[match(df$geneId, names_tab$gene_id)]
    symbol <- gene_display(df$geneId, symbol)$labels
    found <- data.frame(region_id = df$name, nearest_gene = symbol, nearest_gene_id = df$geneId,
                        distance_to_start = as.integer(df$distanceToTSS), place = atac_place(df$annotation),
                        stringsAsFactors = FALSE)
    out <- data.frame(region_id = bed$id, stringsAsFactors = FALSE)
    out <- merge(out, found, by = "region_id", all.x = TRUE, sort = FALSE)
    out <- out[match(bed$id, out$region_id), , drop = FALSE]
    # A wide mark's peak covers whole genes: the genes it overlaps, by name.
    covering <- NULL
    if (isTRUE(s$wide)) {
      body <- suppressMessages(GenomicFeatures::genes(txdb))
      hits <- GenomicRanges::findOverlaps(gr, body, ignore.strand = TRUE)
      ids <- names(body)[S4Vectors::subjectHits(hits)]
      names_of <- names_tab$gene_name[match(ids, names_tab$gene_id)]
      names_of <- gene_display(ids, names_of)$labels
      covered <- tapply(names_of, S4Vectors::queryHits(hits), function(x) paste(unique(x), collapse = ";"))
      genes_covered <- rep("", length(gr))
      genes_covered[as.integer(names(covered))] <- unname(covered)
      out$genes_covered <- genes_covered[match(out$region_id, bed$id)]
      covering <- sum(nzchar(out$genes_covered))
    }
    if (!dir.exists(s$directory)) dir.create(s$directory, recursive = TRUE)
    file <- file.path(s$directory, "regions_nearby.csv")
    tryCatch(utils::write.csv(out, file, row.names = FALSE, na = ""),
             error = function(e) fail("Could not write the regions' nearest genes."))
    assign(s$output, out, envir = .GlobalEnv)

    stat <- ChIPseeker::getAnnoStat(anno)
    feature <- as.character(stat$Feature)
    places <- data.frame(place = unname(ifelse(feature %in% names(atac_places), atac_places[feature], feature)),
                         share = stat$Frequency, stringsAsFactors = FALSE)
    places$place <- factor(places$place, levels = rev(unique(c(unname(atac_places), places$place))))
    p <- ggplot2::ggplot(places, ggplot2::aes(x = share, y = place)) +
      ggplot2::scale_x_continuous(labels = decimal_labels) +
      ggplot2::geom_col(fill = change_palette()[["down"]], width = 0.7) +
      ggplot2::labs(x = paste0("Share of ", w$regions, " (%)"), y = NULL, title = paste("Where the", w$regions, "fall"))
    render(p + plot_theme(), stem = "places", label = paste("Where the", w$regions, "fall"))
    distance <- out$distance_to_start[!is.na(out$distance_to_start)]
    breaks <- c(0, 1000, 3000, 10000, 100000, Inf)
    labels <- c("0–1 kb", "1–3 kb", "3–10 kb", "10–100 kb", "> 100 kb")
    band <- cut(abs(distance), breaks, labels = labels, right = FALSE, include.lowest = TRUE)
    side <- ifelse(distance < 0, "upstream", "downstream")
    d <- as.data.frame(table(band = band, side = side), stringsAsFactors = FALSE)
    d$share <- 100 * d$Freq / max(1, length(distance))
    d$share[d$side == "upstream"] <- -d$share[d$side == "upstream"]
    d$band <- factor(d$band, levels = rev(labels))
    q <- ggplot2::ggplot(d, ggplot2::aes(x = share, y = band, fill = side)) + ggplot2::geom_col(width = 0.7) +
      ggplot2::geom_vline(xintercept = 0) +
      ggplot2::scale_x_continuous(labels = function(v) decimal_labels(abs(v))) +
      ggplot2::scale_fill_manual(values = c(upstream = "grey40", downstream = "grey70"), name = NULL) +
      ggplot2::labs(x = paste0("Share of ", w$regions, " (%), by distance from the gene start"), y = NULL,
                    title = "Distance to the nearest gene start")
    render(q + plot_theme(), stem = "distance", label = "Distance to the nearest gene start")

    genes <- length(unique(stats::na.omit(out$nearest_gene_id)))
    at_promoters <- mean(out$place == "Promoter", na.rm = TRUE)
    versions <- c(paste("ChIPseeker", utils::packageVersion("ChIPseeker")), paste("txdbmaker", utils::packageVersion("txdbmaker")))
    methods <- paste0("Each ", w$each_consensus, "'s nearest gene, its distance from that gene's start and where it falls came from ",
                      "ChIPseeker's annotatePeak, with promoters within ", atac_number(promoter), " bases of a gene start, ",
                      "on a gene table made from the analysis's GENCODE annotation by txdbmaker",
                      if (!is.null(covering)) "; the genes each wide peak covers in whole or in part were found with GenomicRanges' findOverlaps on the same table's genes",
                      ". R ", getRversion(), "; ",
                      paste(versions, collapse = ", "), ".")
    sentence <- paste0(atac_number(nrow(out)), " ", w$regions, " near ", atac_number(genes), " genes; ",
                       round(100 * at_promoters), "% at promoters",
                       if (!is.null(covering)) paste0("; ", atac_number(covering), " cover all or part of a gene"),
                       ".")
    list(sentence = sentence,
         table = describe_table(s$output, out),
         facts = list(regions = nrow(out), genes = genes, promoters = round(100 * at_promoters, 1),
                      covering = covering,
                      places = I(Map(function(place, share) list(place = place, share = share),
                                     as.character(places$place), places$share, USE.NAMES = FALSE)),
                      gene_table_built = gene_table$built, methods = methods))
  }

  # The changed regions in five bins by fold change, closed and opened apart
  # (two and three bins of equal size), as monaLisa's bin() does around zero
  # (question 792); at most `per_bin` regions from each, picked with a fixed
  # seed (question 790).
  atac_bins <- function(fc, closed_bins = 2L, opened_bins = 3L) {
    split_side <- function(x, n) {
      if (!length(x)) return(numeric())
      n <- min(n, length(unique(x)))
      if (n <= 1L) return(numeric())
      unname(stats::quantile(x, probs = seq_len(n - 1L) / n, type = 7))
    }
    breaks <- sort(unique(c(min(fc) - 1e-9, split_side(fc[fc < 0], closed_bins), 0,
                            split_side(fc[fc > 0], opened_bins), max(fc) + 1e-9)))
    bins <- cut(fc, breaks, include.lowest = TRUE)
    bins <- droplevels(bins)
    ranges <- vapply(levels(bins), function(b) {
      x <- fc[bins == b]
      paste(formatC(min(x), format = "f", digits = 1), "to", formatC(max(x), format = "f", digits = 1))
    }, character(1))
    list(bins = bins, labels = unname(ranges))
  }

  atac_motif_matrices <- function(s) TFBSTools::toPWM(atac_motif_pfms(s))

  # The motifs' counts, which Motifs against the genome also compares
  # with each other to find motifs that are nearly the same word.
  atac_motif_pfms <- function(s) {
    if (!is.null(s$pwms)) {
      # Motifs given in the request (the tests' own small list).
      pfms <- lapply(s$pwms, function(m) {
        mat <- do.call(rbind, lapply(m$matrix, function(row) as.numeric(unlist(row))))
        rownames(mat) <- c("A", "C", "G", "T")
        TFBSTools::PFMatrix(ID = m$id, name = m$name, profileMatrix = mat)
      })
      return(do.call(TFBSTools::PFMatrixList, pfms))
    }
    jaspar <- s[["jaspar"]]
    if (is.null(jaspar)) fail("The JASPAR motifs file was not specified. Run Motifs again.")
    if (!file.exists(jaspar)) atac_download_jaspar(s, jaspar)
    opts <- list(collection = "CORE", tax_group = "vertebrates", matrixtype = "PFM", all_versions = FALSE)
    pfms <- TFBSTools::getMatrixSet(jaspar, opts)
    if (isTRUE(s$human)) {
      # The newest vertebrate model for a factor can come from another
      # species even when JASPAR has an older human model for that factor.
      opts$species <- 9606
      opts$all_versions <- TRUE
      human <- as.list(TFBSTools::getMatrixSet(jaspar, opts))
      versions <- as.integer(sub(".*\\.", "", vapply(human, TFBSTools::ID, character(1))))
      chosen <- c(human[order(versions, decreasing = TRUE)], as.list(pfms))
      factors <- vapply(chosen, function(pfm) toupper(trimws(TFBSTools::name(pfm))), character(1))
      pfms <- do.call(TFBSTools::PFMatrixList, unname(chosen[!duplicated(factors)]))
    }
    pfms
  }

  # The height in inches of everything in `plot` but its panel, drawn
  # `width` inches wide: titles, axes, legend and margins. Measured on a
  # device of its own, so whatever device is current stays as it was.
  plot_fixed_height <- function(plot, width) {
    current <- grDevices::dev.cur()
    grDevices::pdf(NULL, width = width, height = 10)
    on.exit({
      grDevices::dev.off()
      if (current > 1L) grDevices::dev.set(current)
    })
    g <- ggplot2::ggplotGrob(plot)
    panels <- g$layout[grepl("^panel", g$layout$name), , drop = FALSE]
    rows <- setdiff(seq_along(g$heights), unlist(Map(seq, panels$t, panels$b)))
    sum(grid::convertHeight(g$heights[rows], "in", valueOnly = TRUE))
  }

  # How the motif heatmap's `n` rows fit (Juanjose, 2026-12-07, Q897):
  # rows 1.3 times their names' size apart, so names never touch. The
  # figure grows to fit names of the figure's `text` size, up to a square;
  # past that, or at a paper's fixed `height`, the names get smaller, and
  # when even 5-point names don't fit, only the rows that do are drawn,
  # the most significant first. `fixed` is everything but the panel, in
  # inches. Gives the figure's height, the names' size and the rows drawn.
  motif_rows <- function(n, text, fixed, width = 8, height = NULL) {
    apart <- 1.3
    if (is.null(height)) {
      height <- min(max(6, fixed + n * apart * text / 72), max(width, width * text / 13))
    }
    room <- (height - fixed) * 72
    rows <- n
    size <- min(text, room / (n * apart))
    if (size < 5) {
      rows <- max(1L, min(n, floor(room / (5 * apart))))
      size <- if (room > 0) min(text, room / (rows * apart)) else 5
    }
    list(height = height, text = size, rows = as.integer(rows))
  }


  # Ticks for a colour bar from 0 to `top`, `length` points long, whose
  # numbers (`text` points, a digit taken as 0.6 of that wide) keep at
  # least 0.6 of a letter apart: the most of pretty()'s that fit.
  colour_bar_breaks <- function(top, length, text) {
    if (!is.finite(top) || top <= 0) return(0)
    for (n in 6:2) {
      b <- pretty(c(0, top), n = n)
      b <- b[b >= 0 & b <= top * (1 + 1e-9)]
      if (length(b) < 2L) next
      widest <- 0.6 * text * max(nchar(decimal_labels(b)))
      if (length * (b[2L] - b[1L]) / top >= widest + 0.6 * text) return(b)
    }
    # 0 and the leading digit of `top` (at least half of it): far apart.
    unit <- 10^floor(log10(top))
    c(0, unit * floor(top / unit * (1 + 1e-9)))
  }

  # Motifs by bin: `values` the −log10 adjusted p of the motifs shown
  # (rows, the most significant first) in each bin (columns).
  motif_heatmap <- function(values, names, bin_labels, render, s, stem) {
    paper <- attr(render, "inches")
    width <- if (is.null(paper)) 8 else paper[[1L]]
    theme <- plot_theme(angled_x = TRUE, s = s)
    text <- ggplot2::calc_element("axis.text.y", theme)$size
    legend_text <- ggplot2::calc_element("legend.text", theme)$size
    top <- max(values[is.finite(values)], 0)
    # The colour bar: 12 letters long, or less on a narrow paper's copy.
    bar <- min(12 * legend_text, 0.4 * width * 72)
    draw <- function(rows, size, note = NULL) {
      h <- data.frame(motif = rep(names[rows], times = ncol(values)), bin = rep(bin_labels, each = length(rows)),
                      value = as.vector(values[rows, , drop = FALSE]))
      h$motif <- factor(h$motif, levels = rev(unique(names[rows])))
      h$bin <- factor(h$bin, levels = bin_labels)
      ggplot2::ggplot(h, ggplot2::aes(x = bin, y = motif, fill = value)) + ggplot2::geom_tile(colour = "white") +
        ggplot2::scale_x_discrete(expand = ggplot2::expansion(add = 0.5)) +
        ggplot2::scale_y_discrete(expand = ggplot2::expansion(add = 0.5)) +
        ggplot2::scale_fill_gradient(
          low = "#f7f7f7", high = "#2166ac", name = expression(-log[10] ~ "adj. p"), limits = c(0, top),
          breaks = colour_bar_breaks(top, bar, legend_text), labels = decimal_labels,
          guide = if (utils::packageVersion("ggplot2") >= "3.5.0") {
            ggplot2::guide_colourbar(theme = ggplot2::theme(legend.key.width = grid::unit(bar, "pt")))
          } else ggplot2::guide_colourbar(barwidth = grid::unit(bar, "pt"))
        ) +
        ggplot2::labs(x = expression("Bins by" ~ log[2] ~ "fold change"), y = NULL, title = "Motifs by bin",
                      subtitle = "Each bin against the other bins", caption = note) +
        theme + ggplot2::theme(axis.text.y = ggplot2::element_text(size = size))
    }
    n <- length(unique(names))
    said <- function(rows) paste0("Top ", rows, " of ", n, " motifs (all in the table)")
    note <- NULL
    fit <- motif_rows(n, text, plot_fixed_height(draw(seq_along(names), text), width), width, paper[2L])
    if (fit$rows < n) {
      # A line under the figure says so, and takes room of its own.
      fit <- motif_rows(n, text, plot_fixed_height(draw(seq_along(names), text, said(fit$rows)), width),
                        width, paper[2L])
      note <- said(fit$rows)
    }
    p <- draw(which(names %in% utils::head(unique(names), fit$rows)), fit$text, note)
    render(p, stem = stem, label = "Motifs by bin", draw_live = FALSE,
           width = round(width * 200), height = round(fit$height * 200))
    if (!isTRUE(attr(render, "quiet"))) draw_wide(p, width, fit$height)
    invisible(list(plot = p, fit = fit))
  }

  # Motifs against the genome (Juanjose, 2026-12-07, Q903-Q908;
  # docs/design/motifs-against-the-genome-plan.md). Motifs by bin compares
  # the bins with each other, so a factor whose motif sits in every open
  # region never stands out there. This asks which motifs are more common
  # in the open regions than in the rest of the genome: 20,000 consensus
  # regions picked the same way every time, against monaLisa's genome
  # background (two random stretches of the chromosomes outside the open
  # regions for each region, one of each two kept to match the regions'
  # GC, then weighed by GC); and the opened, unchanged and closed regions,
  # up to 5,000 of each, the same way, for the table only.
  # `group` is each consensus region's: "opened", "unchanged", "closed"
  # or NA. Gives the table, the facts and the step's line.
  # A row of the figure against the genome: one family's count, else its
  # first factors; never a name already used, since two groups of one
  # family can both be shown (HOX twice on GSE252993, 2026-12-11).
  motif_row_label <- function(factors, families, taken) {
    listed <- if (length(factors) > 3L) {
      paste0(paste(factors[1:3], collapse = ", "), " and ", length(factors) - 3L, " alike")
    } else paste(factors, collapse = ", ")
    label <- if (length(factors) > 4L && length(families) == 1L && nzchar(families)) {
      paste0(sub(" factors$", "", sub("/winged helix", "", families)), ": ", length(factors), " factors")
    } else listed
    if (label %in% taken) label <- listed
    base <- label
    n <- 2L
    while (label %in% taken) {
      label <- paste0(base, " (", n, ")")
      n <- n + 1L
    }
    label
  }

  atac_motifs_genome <- function(s, bed, group, fasta, lengths, half, pfms, pwms, workers, render) {
    seed <- if (is.null(s$seed)) 1L else as.integer(s$seed)
    wanted <- if (is.null(s$genome_regions)) 20000L else as.integer(s$genome_regions)
    # The chromosomes: sequences of at least 1 Mb (not scaffolds or chrM).
    main <- names(lengths)[lengths >= 1e6]
    if (!length(main)) main <- names(lengths)
    usable <- which(bed$chr %in% main & bed$summit + 1 - half >= 1 & bed$summit + half <= lengths[bed$chr])
    if (length(usable) < 10L) return(NULL)
    windows <- function(rows) {
      seqs <- Rsamtools::scanFa(fasta, GenomicRanges::GRanges(bed$chr[rows],
                                                              IRanges::IRanges(bed$summit[rows] + 1 - half,
                                                                               bed$summit[rows] + half)))
      names(seqs) <- bed$id[rows]
      seqs
    }
    set.seed(seed)
    picked <- if (length(usable) > wanted) sort(sample(usable, wanted)) else usable
    set.seed(seed)
    per_group <- lapply(split(usable, factor(group[usable], levels = c("opened", "unchanged", "closed"))),
                        function(rows) if (length(rows) > 5000L) sort(sample(rows, 5000L)) else rows)
    per_group <- per_group[lengths(per_group) >= 10L]
    genome <- Rsamtools::scanFa(fasta, GenomicRanges::GRanges(main, IRanges::IRanges(1L, lengths[main])))
    names(genome) <- main
    on.exit(rm(genome), add = TRUE)
    open <- GenomicRanges::reduce(GenomicRanges::GRanges(bed$chr[bed$chr %in% main],
                                                         IRanges::IRanges(bed$start[bed$chr %in% main] + 1,
                                                                          bed$end[bed$chr %in% main])))
    GenomeInfoDb::seqlevels(open) <- main
    GenomeInfoDb::seqlengths(open) <- lengths[main]
    outside <- GenomicRanges::gaps(open)
    outside <- outside[as.character(GenomicRanges::strand(outside)) == "*"]
    # Its own random numbers for each part, whatever the cores.
    bp <- if (workers > 1L) BiocParallel::MulticoreParam(workers, RNGseed = seed) else BiocParallel::SerialParam(RNGseed = seed)
    test <- function(seqs, bins) {
      suppressMessages(suppressWarnings(monaLisa::calcBinnedMotifEnrR(
        seqs = seqs, bins = bins, pwmL = pwms, background = "genome", genome = genome, genome.regions = outside,
        genome.oversample = 2, BPPARAM = bp)))
    }
    numbers <- function(se, j) {
      a <- function(name) SummarizedExperiment::assay(se, name)[, j]
      p <- a("negLog10Padj")
      p[!is.finite(p)] <- 0
      cd <- SummarizedExperiment::colData(se)
      list(log2 = a("log2enr"), p = p, fg = a("sumForegroundWgtWithHits") / cd$totalWgtForeground[j],
           bg = a("sumBackgroundWgtWithHits") / cd$totalWgtBackground[j])
    }
    all <- test(windows(picked), NULL)
    ids <- as.character(SummarizedExperiment::rowData(all)$motif.id)
    names <- as.character(SummarizedExperiment::rowData(all)$motif.name)
    main_numbers <- numbers(all, 1L)
    groups <- NULL
    if (length(per_group)) {
      rows <- unlist(per_group, use.names = FALSE)
      bins <- factor(rep(names(per_group), lengths(per_group)), levels = names(per_group))
      groups <- test(windows(rows), bins)
    }
    pfm_ids <- vapply(pfms, TFBSTools::ID, character(1))
    family <- vapply(pfms, function(p) {
      f <- unlist(TFBSTools::tags(p)$family)
      if (is.null(f) || !length(f)) "" else paste(f, collapse = "; ")
    }, character(1))[match(ids, pfm_ids)]
    out <- data.frame(motif_id = ids, transcription_factor = names, family = family, figure_row = "",
                      figure_order = NA_integer_, share_of_open_regions = round(main_numbers$fg, 4),
                      share_of_genome = round(main_numbers$bg, 4), times_more_common = round(2^main_numbers$log2, 3),
                      log2_enrichment = round(main_numbers$log2, 4), adjusted_p = signif(10^(-main_numbers$p), 4),
                      stringsAsFactors = FALSE)
    if (!is.null(groups)) {
      for (j in seq_len(ncol(groups))) {
        g <- numbers(groups, j)
        out[[paste0("times_more_common_", colnames(groups)[j])]] <- round(2^g$log2, 3)
        out[[paste0("adjusted_p_", colnames(groups)[j])]] <- signif(10^(-g$p), 4)
      }
    }
    # ChIP-seq's table says peaks, gained and lost.
    if (isTRUE(s$chip)) {
      names(out) <- sub("_opened$", "_gained", sub("_closed$", "_lost",
                        sub("^share_of_open_regions$", "share_of_peaks", names(out))))
    }
    order_by <- order(-main_numbers$p, -main_numbers$log2)
    out <- out[order_by, , drop = FALSE]
    p_sorted <- main_numbers$p[order_by]
    # The figure's rows: the most significant motifs more common than in
    # the genome, those that are nearly the same word (monaLisa's motif
    # similarity, 0.75 or more) merged, named by their family or factors.
    candidates <- utils::head(which(p_sorted > -log10(0.05) & out$log2_enrichment > 0), 150L)
    rows <- character()
    if (length(candidates)) {
      alike <- if (length(candidates) > 1L) {
        set <- pfms[match(out$motif_id[candidates], pfm_ids)]
        similar <- monaLisa::motifSimilarity(set, BPPARAM = bp)
        stats::cutree(stats::hclust(stats::as.dist(1 - similar), "average"), h = 0.25)
      } else 1L
      shown <- utils::head(unique(alike), 15L)
      for (k in seq_along(shown)) {
        members <- candidates[alike == shown[k]]
        factors <- unique(out$transcription_factor[members])
        families <- unique(out$family[members])
        label <- motif_row_label(factors, families, rows)
        out$figure_row[members] <- label
        out$figure_order[members] <- k
        rows <- c(rows, label)
      }
    }
    file <- file.path(s$directory, "motifs_vs_genome.csv")
    tryCatch(utils::write.csv(out, file, row.names = FALSE, na = ""),
             error = function(e) fail("Could not write the table of motifs against the genome."))
    name <- paste0(s$output, "_vs_genome")
    assign(name, out, envir = .GlobalEnv)
    if (length(rows)) {
      motifs_genome_figure(out, length(picked), length(usable), render, s, stem = paste0("genome-", s$output))
    }
    # The step's line names the first three rows, a family once.
    lead <- out[!is.na(out$figure_order), , drop = FALSE]
    lead <- lead[order(lead$figure_order), , drop = FALSE]
    lead <- lead[!duplicated(lead$figure_order), , drop = FALSE]
    short <- ifelse(grepl(": [0-9]+ factors$", lead$figure_row), sub(": [0-9]+ factors$", "", lead$figure_row),
                    lead$transcription_factor)
    key <- ifelse(nzchar(lead$family), lead$family, short)
    top <- utils::head(short[!duplicated(key)], 3L)
    said <- if (length(top) <= 1L) paste(top, collapse = "") else
      paste(paste(utils::head(top, -1L), collapse = ", "), "and", utils::tail(top, 1L))
    w <- region_words(s$chip)
    line <- if (length(top)) paste0("Across all ", w$open, ": ", said, " motifs stand out against the genome") else
      paste0("Across all ", w$open, ": no motif stands out against the genome")
    group_words <- c(opened = w$up, unchanged = "unchanged", closed = w$down)
    methods <- paste0(
      "Against the genome, monaLisa's genome background (calcBinnedMotifEnrR with background \"genome\"): ",
      atac_number(length(picked)), " of the ", atac_number(length(usable)),
      " ", w$consensus, " on the chromosomes, picked at random (seed ", seed, "), each read as the ", 2L * half,
      " bases around its summit, against random stretches of the same length from the chromosomes outside the ",
      w$open, ", two drawn for each ", w$region, " and one of each two kept to match the ", w$regions, "' GC content, ",
      "then weighted by GC; ",
      if (length(per_group)) paste0("the ", paste(group_words[names(per_group)], collapse = ", "),
                                    " ", w$regions, ", at most 5,000 of each, the same way; "),
      "p-values adjusted by Benjamini and Hochberg. Motifs at least 0.75 alike (monaLisa's motifSimilarity) share ",
      "a row of the figure.")
    list(table = describe_table(name, out), line = line, methods = methods,
         facts = list(regions = length(picked), open_regions = length(usable), rows = I(rows), top = I(top),
                      groups = I(as.list(lengths(per_group))), file = file))
  }

  # Motifs in all open regions, against the genome: for each row of the
  # table's figure rows, its strongest motif's share of open regions
  # against its share of the genome, and how many times more common.
  motifs_genome_figure <- function(tab, regions, total, render, s, stem) {
    # ChIP-seq's table has its peaks' share, also when the report draws it.
    w <- region_words(isTRUE(s$chip) || !is.null(tab$share_of_peaks))
    share <- if (!is.null(tab$share_of_peaks)) "share_of_peaks" else "share_of_open_regions"
    tab <- tab[!is.na(tab$figure_order) & nzchar(tab$figure_row), , drop = FALSE]
    if (!nrow(tab)) return(invisible(NULL))
    tab <- tab[order(tab$figure_order), , drop = FALSE]
    tab <- tab[!duplicated(tab$figure_order), , drop = FALSE]
    rows <- factor(tab$figure_row, levels = rev(tab$figure_row))
    long <- rbind(data.frame(row = rows, where = "Random genome, same GC", share = 100 * tab$share_of_genome),
                  data.frame(row = rows, where = w$Open, share = 100 * tab[[share]]))
    long$where <- factor(long$where, levels = c("Random genome, same GC", w$Open))
    ends <- data.frame(row = rows, from = 100 * tab$share_of_genome, to = 100 * tab[[share]],
                       fold = sprintf("%.1f×", tab$times_more_common))
    theme <- plot_theme(legend = "bottom", s = s)
    size <- ggplot2::calc_element("axis.text.x", theme)$size
    p <- ggplot2::ggplot() +
      ggplot2::geom_segment(data = ends, ggplot2::aes(x = from, xend = to, y = row, yend = row),
                            colour = "grey75", linewidth = 1) +
      ggplot2::geom_point(data = long, ggplot2::aes(x = share, y = row, colour = where), size = 3) +
      ggplot2::geom_text(data = ends, ggplot2::aes(x = pmax(from, to), y = row, label = fold), hjust = -0.4,
                         size = 0.85 * size / ggplot2::.pt) +
      ggplot2::scale_colour_manual(values = stats::setNames(c("grey65", "grey10"), c("Random genome, same GC", w$Open)),
                                   name = NULL) +
      ggplot2::scale_x_continuous(limits = c(0, NA), expand = ggplot2::expansion(mult = c(0, 0.12)),
                                  labels = function(v) paste0(decimal_labels(v), "%")) +
      ggplot2::labs(x = paste(w$Regions, "with the motif"), y = NULL,
                    title = paste0("Motifs in all ", w$open, ", against the genome"),
                    subtitle = paste0(atac_number(regions), " of ", atac_number(total), " ", w$open,
                                      ", against random stretches of the genome with the same GC"),
                    caption = "A row: motifs that are nearly the same DNA word. ×: how many times more common than in the genome.") +
      theme +
      ggplot2::theme(plot.title.position = "plot", plot.caption.position = "plot",
                     plot.title = ggplot2::element_text(hjust = 0),
                     plot.subtitle = ggplot2::element_text(size = ggplot2::rel(0.8)),
                     plot.caption = ggplot2::element_text(hjust = 0, size = ggplot2::rel(0.7), colour = "grey30"),
                     panel.grid.major.y = ggplot2::element_line(colour = "grey93", linewidth = 0.3),
                     plot.margin = ggplot2::margin(8, 22, 8, 8))
    # 7 by 9 inches for 15 rows, shorter for fewer.
    render(p, stem = stem, label = "Motifs against the genome", width = 1800L,
           height = as.integer(round(200 * max(4, 2.5 + 0.3 * nrow(tab)))))
    invisible(p)
  }

  # The figure again from its saved table, for the Report's script:
  # nothing is analysed again.
  atac_motifs_genome_plot <- function(request, render) {
    need_packages("ggplot2")
    if (requireNamespace("PubOmixR", quietly = TRUE)) invisible(loadNamespace("PubOmixR"))
    tab <- tryCatch(utils::read.csv(request$table, stringsAsFactors = FALSE),
                    error = function(e) fail("Could not read the table of motifs against the genome."))
    s <- request$settings
    p <- motifs_genome_figure(tab, s$regions, s$open_regions, render, s, stem = request$figure_name)
    if (is.null(p)) skip_figure("No motif stands out against the genome.")
    list(facts = list(rows = sum(!duplicated(tab$figure_order[!is.na(tab$figure_order)]))))
  }

  # JASPAR 2024's database, downloaded once into the analysis after the step's
  # line and its Download button, then used offline; its size and MD5 are pinned.
  atac_download_jaspar <- function(s, jaspar) {
    dir.create(dirname(jaspar), recursive = TRUE, showWarnings = FALSE)
    partial <- paste0(jaspar, ".part")
    got <- tryCatch(utils::download.file(s$jaspar_url, partial, mode = "wb", quiet = TRUE),
                    error = function(e) 1L, warning = function(w) 1L)
    if (!identical(as.integer(got), 0L) || !file.exists(partial)) {
      unlink(partial)
      fail("JASPAR 2024's motifs couldn't be downloaded. Check this device's internet connection, then run Motifs again.")
    }
    if (file.size(partial) != s$jaspar_bytes || unname(tools::md5sum(partial)) != s$jaspar_md5) {
      unlink(partial)
      fail("JASPAR 2024's download doesn't match the file Sandhill expects. Run Motifs again later.")
    }
    if (!file.rename(partial, jaspar)) fail("Could not keep JASPAR 2024's motifs in the analysis.")
  }

  # Fewer than 10 changed (Juanjose, 2026-12-10, Q1232): the changed
  # regions aren't tested in bins; every region is compared with the
  # genome, which shows whether the factor's own motif marks its peaks.
  atac_motifs_genome_only <- function(s, ids, fc, padj, changed, render) {
    w <- region_words(s$chip)
    bed <- atac_regions(s$regions)
    genome <- s[["genome"]]
    if (is.null(genome) || !file.exists(genome)) fail("nf-core's copy of the genome is missing. Find the peaks again to make it.")
    if (!file.exists(paste0(genome, ".fai"))) Rsamtools::indexFa(genome)
    fasta <- Rsamtools::FaFile(genome)
    lengths <- tryCatch(GenomeInfoDb::seqlengths(Rsamtools::seqinfo(fasta)),
                        error = function(e) fail("The genome copy can't be read. Find the peaks again, or check results/pipeline/genome."))
    half <- if (is.null(s$width)) 100L else as.integer(s$width) %/% 2L
    pfms <- atac_motif_pfms(s)
    pwms <- TFBSTools::toPWM(pfms)
    workers <- if (is.null(s$cores)) 1L else max(1L, as.integer(s$cores))
    group <- rep(NA_character_, nrow(bed))
    at_table <- match(ids, bed$id)
    known <- !is.na(at_table)
    tested <- is.finite(fc) & is.finite(padj)
    group[at_table[known & changed & fc > 0]] <- "opened"
    group[at_table[known & changed & fc < 0]] <- "closed"
    group[at_table[known & tested & !changed]] <- "unchanged"
    # The bins' table, which would have made the folder, isn't written.
    if (!dir.exists(s$directory)) dir.create(s$directory, recursive = TRUE)
    against <- atac_motifs_genome(s, bed, group, fasta, lengths, half, pfms, pwms, workers, render)
    if (is.null(against)) fail(paste0("Too few ", w$regions, " to compare with the genome."))
    n <- sum(changed)
    lead <- paste0(if (n == 0L) paste("No", w$regions, "changed") else paste("Fewer than 10", w$regions, "changed"),
                   ", so the changed ", w$regions, " weren't tested in bins; every one of the ", w$regions,
                   " was compared with the genome instead.")
    versions <- vapply(c("monaLisa", "TFBSTools", "Biostrings"), function(p) paste(p, utils::packageVersion(p)), character(1))
    methods <- paste0(lead, " ", against$methods, " R ", getRversion(), "; ", paste(versions, collapse = ", "), ".")
    list(sentence = paste(lead, against$line, sep = "\n"), genome_table = against$table,
         facts = list(genome_only = TRUE, changed = n, used = 0L, most_opened = 0L, most_closed = 0L,
                      enriched = 0L, genome = against$facts, methods = methods))
  }

  atac_motifs <- function(request, render) {
    s <- request$settings
    # PubOmixR's style too, loaded here so the figures look the same
    # whatever ran before (Juanjose, 2026-12-07, Q910).
    need_packages(c("monaLisa", "TFBSTools", "Biostrings", "Rsamtools", "GenomicRanges", "SummarizedExperiment",
                    "ggplot2", "PubOmixR", if (is.null(s$pwms)) "RSQLite"))
    tab <- get_table(request$table)
    ids <- as.character(column(tab, s$gene, "region IDs"))
    fc <- column(tab, s$fc, "fold change", numeric = TRUE)
    padj <- column(tab, s$padj, "adjusted p-values", numeric = TRUE)
    p_cutoff <- if (is.null(s$cutoffs$padj)) 0.05 else s$cutoffs$padj
    lfc <- if (is.null(s$cutoffs$lfc)) 1 else s$cutoffs$lfc
    changed <- is.finite(fc) & is.finite(padj) & padj < p_cutoff & abs(fc) > lfc
    if (sum(changed) < 10L) return(atac_motifs_genome_only(s, ids, fc, padj, changed, render))
    bed <- atac_regions(s$regions)
    at <- match(ids[changed], bed$id)
    if (anyNA(at)) fail("Some changed regions aren't in the consensus regions. Run Find changed regions again.")
    chosen <- data.frame(id = ids[changed], fc = fc[changed], chr = bed$chr[at], summit = bed$summit[at],
                         stringsAsFactors = FALSE)
    binned <- atac_bins(chosen$fc)
    chosen$bin <- binned$bins
    # The unchanged regions are the reference bin in the middle, as
    # monaLisa's own binning keeps a bin around zero: against changed
    # regions alone, a motif shared by every opened bin wouldn't stand out.
    side_mean <- tapply(chosen$fc, binned$bins, mean)
    closed_levels <- levels(binned$bins)[side_mean < 0]
    opened_levels <- levels(binned$bins)[side_mean > 0]
    labels_of <- stats::setNames(binned$labels, levels(binned$bins))
    tested <- is.finite(fc) & is.finite(padj) & !changed & ids %in% bed$id
    at_unchanged <- match(ids[tested], bed$id)
    unchanged <- data.frame(id = ids[tested], fc = fc[tested], chr = bed$chr[at_unchanged],
                            summit = bed$summit[at_unchanged], stringsAsFactors = FALSE)
    every <- rbind(chosen[c("id", "fc", "chr", "summit")], unchanged)
    every$bin <- factor(c(as.character(chosen$bin), rep("unchanged", nrow(unchanged))),
                        levels = c(closed_levels, if (nrow(unchanged)) "unchanged", opened_levels))
    all_labels <- c(unname(labels_of[closed_levels]), if (nrow(unchanged)) "unchanged", unname(labels_of[opened_levels]))
    per_bin <- if (is.null(s$per_bin)) 2000L else as.integer(s$per_bin)
    set.seed(if (is.null(s$seed)) 1L else as.integer(s$seed))
    kept <- unlist(lapply(split(seq_len(nrow(every)), every$bin), function(rows) {
      if (length(rows) > per_bin) sort(sample(rows, per_bin)) else rows
    }), use.names = FALSE)
    picked <- every[sort(kept), , drop = FALSE]
    genome <- s[["genome"]]
    if (is.null(genome) || !file.exists(genome)) fail("nf-core's copy of the genome is missing. Find the peaks again to make it.")
    if (!file.exists(paste0(genome, ".fai"))) Rsamtools::indexFa(genome)
    fasta <- Rsamtools::FaFile(genome)
    lengths <- tryCatch(GenomeInfoDb::seqlengths(Rsamtools::seqinfo(fasta)),
                        error = function(e) fail("The genome copy can't be read. Find the peaks again, or check results/pipeline/genome."))
    half <- if (is.null(s$width)) 100L else as.integer(s$width) %/% 2L
    start <- picked$summit + 1 - half
    end <- picked$summit + half
    inside <- picked$chr %in% names(lengths) & start >= 1 & end <= lengths[picked$chr]
    picked <- picked[inside, , drop = FALSE]
    gr <- GenomicRanges::GRanges(picked$chr, IRanges::IRanges(picked$summit + 1 - half, picked$summit + half))
    seqs <- Rsamtools::scanFa(fasta, gr)
    names(seqs) <- picked$id
    pfms <- atac_motif_pfms(s)
    pwms <- TFBSTools::toPWM(pfms)
    workers <- if (is.null(s$cores)) 1L else max(1L, as.integer(s$cores))
    bp <- if (workers > 1L) BiocParallel::MulticoreParam(workers) else BiocParallel::SerialParam()
    bins <- droplevels(picked$bin)
    se <- suppressMessages(suppressWarnings(monaLisa::calcBinnedMotifEnrR(seqs = seqs, bins = bins, pwmL = pwms,
                                                                          BPPARAM = bp)))
    padj_log <- SummarizedExperiment::assay(se, "negLog10Padj")
    enr <- SummarizedExperiment::assay(se, "log2enr")
    motif_names <- as.character(SummarizedExperiment::rowData(se)$motif.name)
    motif_ids <- as.character(SummarizedExperiment::rowData(se)$motif.id)
    bin_labels <- all_labels[match(levels(bins), levels(every$bin))]
    padj_log[!is.finite(padj_log)] <- 0
    threshold <- -log10(0.05)
    enriched <- padj_log > threshold & enr > 0
    out <- data.frame(motif_id = motif_ids, transcription_factor = motif_names, stringsAsFactors = FALSE)
    for (j in seq_along(bin_labels)) {
      out[[paste0("log2_enrichment_", j)]] <- round(enr[, j], 4)
      out[[paste0("adjusted_p_", j)]] <- signif(10^(-padj_log[, j]), 4)
    }
    out <- out[order(-apply(padj_log, 1L, max)), , drop = FALSE]
    if (!dir.exists(s$directory)) dir.create(s$directory, recursive = TRUE)
    tryCatch(utils::write.csv(out, file.path(s$directory, "enriched_motifs.csv"), row.names = FALSE, na = ""),
             error = function(e) fail("Could not write the motifs table."))
    assign(s$output, out, envir = .GlobalEnv)

    top <- function(j, n = 3L) {
      if (is.na(j)) return(character())
      rows <- which(enriched[, j])
      utils::head(unique(motif_names[rows[order(-padj_log[rows, j])]]), n)
    }
    listed_names <- function(x) if (length(x) <= 1L) paste(x, collapse = "") else paste(paste(utils::head(x, -1L), collapse = ", "), "and", utils::tail(x, 1L))
    last <- length(bin_labels)
    opened <- top(if (levels(bins)[last] %in% opened_levels) last else NA)
    closed <- top(if (levels(bins)[1L] %in% closed_levels) 1L else NA)
    any_bin <- sum(apply(enriched, 1L, any))
    w <- region_words(s$chip)
    lines <- c(if (length(opened)) paste0("Most ", w$up, ": ", listed_names(opened), " motifs") else
                 paste("No motif stands out in the most", w$up, "bin"),
               if (length(closed)) paste0("Most ", w$down, ": ", listed_names(closed), " motifs") else
                 paste("No motif stands out in the most", w$down, "bin"))
    sentence <- paste(lines, collapse = "\n")

    # The heatmap: motifs enriched in any bin, the most significant first.
    ranked <- order(-apply(padj_log, 1L, max))
    shown <- utils::head(ranked[apply(enriched, 1L, any)[ranked]], 30L)
    if (length(shown)) {
      motif_heatmap(padj_log[shown, , drop = FALSE], motif_names[shown], bin_labels, render, s,
                    stem = paste0("heatmap-", s$output))
    }
    d <- data.frame(fc = chosen$fc, bin = factor(binned$labels[as.integer(chosen$bin)], levels = binned$labels))
    bp_plot <- ggplot2::ggplot(d, ggplot2::aes(x = fc, fill = bin)) + ggplot2::geom_histogram(bins = 60L) +
      ggplot2::scale_fill_manual(values = grDevices::colorRampPalette(c("#2166ac", "#92c5de", "#f4a582", "#b2182b"))(length(binned$labels)),
                                 name = "Bin") +
      ggplot2::scale_x_continuous(labels = decimal_labels) + ggplot2::scale_y_continuous(labels = decimal_labels) +
      ggplot2::labs(x = expression(log[2] ~ "fold change"), y = paste("Changed", w$regions), title = "The bins")
    render(bp_plot + plot_theme(), stem = paste0("bins-", s$output), label = "The bins")

    # Each consensus region's group, then the motifs against the genome.
    group <- rep(NA_character_, nrow(bed))
    at_table <- match(ids, bed$id)
    known <- !is.na(at_table)
    group[at_table[known & changed & fc > 0]] <- "opened"
    group[at_table[known & changed & fc < 0]] <- "closed"
    group[at_table[known & tested]] <- "unchanged"
    against <- atac_motifs_genome(s, bed, group, fasta, lengths, half, pfms, pwms, workers, render)
    if (!is.null(against)) sentence <- paste(sentence, against$line, sep = "\n")

    bins_facts <- Map(function(label, total, used) list(label = label, regions = total, used = used),
                      all_labels, as.integer(table(every$bin)), as.integer(table(factor(picked$bin, levels(every$bin)))),
                      USE.NAMES = FALSE)
    used_changed <- sum(picked$bin != "unchanged")
    source <- if (is.null(s$pwms)) "JASPAR 2024's core vertebrate motifs" else "the motifs given"
    versions <- vapply(c("monaLisa", "TFBSTools", "Biostrings"), function(p) paste(p, utils::packageVersion(p)), character(1))
    methods <- paste0("Motifs were tested with monaLisa's calcBinnedMotifEnrR, which follows HOMER's findMotifsGenome.pl, on ",
                      source, ", each bin against the others with GC correction. The ", atac_number(nrow(chosen)),
                      " changed ", w$regions, " were split by log2 fold change into five bins, the ", w$down, " and ",
                      w$up, " ", w$regions, " apart, ",
                      "with the unchanged ", w$regions, " as a reference bin between them, ",
                      "and at most ", atac_number(per_bin), " ", w$regions, " were picked from each bin (seed ",
                      if (is.null(s$seed)) 1L else as.integer(s$seed), "); each was read as the ", 2L * half,
                      " bases around its summit. ", if (!is.null(against)) paste0(against$methods, " "),
                      "R ", getRversion(), "; ", paste(versions, collapse = ", "), ".")
    list(sentence = sentence, table = describe_table(s$output, out),
         genome_table = if (!is.null(against)) against$table,
         facts = list(changed = nrow(chosen), used = used_changed, unchanged = nrow(unchanged),
                      unchanged_used = nrow(picked) - used_changed, bins = I(bins_facts), enriched = any_bin,
                      opened = I(opened), closed = I(closed),
                      most_opened = sum(enriched[, last]), most_closed = sum(enriched[, 1L]),
                      motifs = nrow(out), genome = against$facts, methods = methods))
  }

  # ---- The Signal's figures (docs/design/done/genome-browser-plan.md, section 6).
  # The run's bigWig tracks read with rtracklayer in the tab's own columns
  # (`detail` bases each, from the chromosome's start), its rows (each group
  # in Your samples' order, its own track or the mean of its kept samples),
  # one scale rounded up as the tab rounds it, the changed regions and the
  # genes: so a figure's heights are the tab's. No text is bold.

  signal_value <- function(x) if (is.null(x) || !length(x)) NULL else unlist(x, use.names = FALSE)[1L]

  # A figure saved from the tab: "Signal at KLK3".
  signal_label <- function(name) paste("Signal at", signal_value(name))

  # The one scale's top: the highest value rounded up to 1, 1.5, 2, 2.5, 3,
  # 4, 5, 6 or 8 times a power of ten; 1 when nothing shows (the tab's
  # signal_scale_top).
  signal_top <- function(highest) {
    if (!length(highest) || !is.finite(highest) || highest <= 0) return(1)
    power <- 10^floor(log10(highest))
    for (times in c(1, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10)) {
      top <- signif(power * times, 13L)
      if (top >= highest * (1 - 1e-9)) return(top)
    }
    power * 10
  }

  # A number on the scale, as the tab says it: "10", "2.5", "0.4".
  signal_said <- function(x) {
    if (x >= 10 || abs(x - round(x)) < 1e-9) return(format(round(x), big.mark = ",", scientific = FALSE, trim = TRUE))
    sub("0+$", "", sprintf("%.3f", x))
  }

  # "chr19:50,840,001-50,884,000" for the 0-based start..end.
  signal_place <- function(chromosome, start, end) {
    number <- function(x) format(x, big.mark = ",", scientific = FALSE, trim = TRUE)
    paste0(chromosome, ":", number(start + 1), "-", number(end))
  }

  # The rows drawn, as the tab makes them; with `every`, each sample's
  # under its group, those left out in Read quality faint. ChIP-seq's
  # controls are never in a group's mean: grey under their group, together,
  # or one by one with `every` (docs/design/chip-cut-plan.md, section 11).
  signal_control_grey <- "#8c8c8c"

  signal_rows <- function(sig, s, every) {
    tracks <- sig$tracks
    if (!length(tracks)) skip_figure("The run kept no signal tracks, so there is no signal to draw.")
    text <- function(t, key) { value <- signal_value(t[[key]]); if (is.null(value)) NA_character_ else as.character(value) }
    group <- vapply(tracks, text, character(1), "group")
    sample <- vapply(tracks, text, character(1), "sample")
    path <- vapply(tracks, text, character(1), "path")
    control <- vapply(tracks, text, character(1), "control")
    scale <- vapply(tracks, function(t) { value <- signal_value(t[["scale"]]); if (is.null(value)) 1 else as.numeric(value) }, numeric(1))
    scales <- stats::setNames(as.list(scale), path)
    left <- as.character(unlist(sig$left_out))
    levels <- as.character(unlist(s$group_levels))
    groups <- c(levels[levels %in% group], setdiff(unique(group), levels))
    colours <- figure_group_colours(s, groups)
    if (is.null(colours)) colours <- unname(default_group_colours(length(groups)))
    rows <- list()
    for (at in seq_along(groups)) {
      g <- groups[at]
      own <- which(group == g & is.na(sample) & is.na(control))
      samples <- which(group == g & !is.na(sample) & is.na(control))
      controls <- which(group == g & !is.na(control))
      kept <- samples[!sample[samples] %in% left]
      paths <- if (length(own)) path[own[1L]] else path[kept]
      if (length(paths)) {
        rows[[length(rows) + 1L]] <- list(name = g, group = g, paths = paths, colour = colours[at],
                                          group_row = TRUE, faint = FALSE)
      }
      if (every) {
        for (i in samples) {
          rows[[length(rows) + 1L]] <- list(name = sample[i], group = g, paths = path[i], colour = colours[at],
                                            group_row = FALSE, faint = sample[i] %in% left)
        }
      }
      if (length(controls)) {
        word <- if (identical(control[controls[1L]], "igg")) "IgG" else "input"
        rows[[length(rows) + 1L]] <- list(name = paste(g, word), group = g, paths = path[controls],
                                          colour = signal_control_grey, group_row = TRUE, faint = FALSE,
                                          control = TRUE, scales = scales)
        if (every) {
          for (i in controls) {
            rows[[length(rows) + 1L]] <- list(name = sample[i], group = g, paths = path[i],
                                              colour = signal_control_grey, group_row = FALSE, faint = FALSE,
                                              control = TRUE, scales = scales)
          }
        }
      }
    }
    if (!length(rows)) skip_figure("The run kept no signal tracks, so there is no signal to draw.")
    rows
  }

  # A chromosome's length, from the first track's header that knows it.
  signal_length <- function(rows, chromosome) {
    for (row in rows) for (path in row$paths) {
      lengths <- tryCatch(GenomeInfoDb::seqlengths(GenomeInfoDb::seqinfo(rtracklayer::BigWigFile(path))),
                          error = function(e) NULL)
      if (!is.null(lengths) && chromosome %in% names(lengths)) return(as.numeric(lengths[[chromosome]]))
    }
    fail(paste0("The tracks have no chromosome ", chromosome, ", or their files can't be read."))
  }

  # The columns over start..end: `detail` bases each from the chromosome's
  # start, as the tab reads them; one at the chromosome's end is shorter.
  signal_edges <- function(start, end, detail, length) {
    detail <- max(1, detail)
    a0 <- floor(start / detail) * detail
    a1 <- min(ceiling(end / detail) * detail, length)
    if (a1 <= a0) a1 <- min(a0 + detail, length)
    from <- a0 + detail * (seq_len(ceiling((a1 - a0) / detail)) - 1)
    list(from = from, to = pmin(from + detail, a1), detail = detail)
  }

  # Each column's mean over the bases with data (NA where none) of one
  # file, with rtracklayer's summary(), which phase 0 checked against the
  # tab's reader column by column.
  signal_file_means <- function(path, chromosome, edges) {
    bw <- rtracklayer::BigWigFile(path)
    n <- length(edges$from)
    read <- function(a, b, size) {
      which <- GenomicRanges::GRanges(chromosome, IRanges::IRanges(a + 1, b))
      as.numeric(suppressWarnings(rtracklayer::summary(bw, which = which, size = as.integer(size), type = "mean",
                                                       defaultValue = NA_real_, as = "matrix")))
    }
    whole <- sum(edges$to - edges$from == edges$detail)
    out <- if (whole) read(edges$from[1L], edges$from[1L] + whole * edges$detail, whole) else numeric()
    if (whole < n) out <- c(out, read(edges$from[n], edges$to[n], 1L))
    out
  }

  # Each row's columns: its file's, or its files' means averaged (a group
  # without its own track), each file read once.
  signal_row_means <- function(rows, chromosome, edges, read) {
    lapply(rows, function(row) {
      m <- vapply(row$paths, function(path) {
        if (is.null(read[[path]])) {
          read[[path]] <- tryCatch(signal_file_means(path, chromosome, edges),
                                   error = function(e) rep(NA_real_, length(edges$from)))
        }
        # A CUT&RUN or CUT&Tag IgG nf-core halved, drawn at its own size (Q1188).
        read[[path]] * (if (is.null(row$scales[[path]])) 1 else row$scales[[path]])
      }, numeric(length(edges$from)))
      m <- matrix(m, nrow = length(edges$from))
      v <- rowMeans(m, na.rm = TRUE)
      v[is.nan(v)] <- NA_real_
      v
    })
  }

  # The changed rows of the comparison's table: their places, direction,
  # fold change, adjusted p and nearest gene, counted with the step's
  # cutoffs, biggest change first (the Signal's list order).
  signal_changed <- function(tab, s) {
    ids <- as.character(column(tab, s$gene, "region IDs"))
    fc <- column(tab, s$fc, "fold change", numeric = TRUE)
    padj <- column(tab, s$padj, "adjusted p-values", numeric = TRUE)
    changes <- de_changes(fc, padj, s)
    rows <- sort(c(changes$up, changes$down))
    genes <- character(nrow(tab))
    if ((!is.null(s[["label"]]) && s[["label"]] %in% names(tab)) || "nearest_gene" %in% names(tab)) {
      info <- gene_label_info(tab, s, seq_len(nrow(tab)))
      genes <- if (only_named_genes(s)) ifelse(info$named, info$labels, "") else info$labels
    }
    found <- regmatches(ids[rows], regexec("^(.+):([0-9,]+)-([0-9,]+)$", trimws(ids[rows])))
    place <- lengths(found) == 4L
    rows <- rows[place]
    found <- found[place]
    number <- function(i) as.numeric(gsub(",", "", vapply(found, `[`, character(1), i)))
    out <- data.frame(id = ids[rows], chromosome = vapply(found, `[`, character(1), 2L),
                      start = number(3L) - 1, end = number(4L), fc = fc[rows], padj = padj[rows],
                      gene = ifelse(is.na(genes[rows]), "", genes[rows]), stringsAsFactors = FALSE)
    out <- out[out$end > out$start, , drop = FALSE]
    out$opened <- out$fc > 0
    out[order(-abs(out$fc), out$padj), , drop = FALSE]
  }

  # A colour mixed with white: a sample's row, lighter than its group's.
  signal_lighter <- function(colour, white = 0.3) {
    rgb <- grDevices::col2rgb(colour) / 255
    rgb <- rgb + (1 - rgb) * white
    grDevices::rgb(rgb[1L], rgb[2L], rgb[3L])
  }

  # The ruler's marks in Mb, as many decimals as the step needs.
  signal_axis <- function(start, end) {
    breaks <- pretty(c(start, end), n = 5L)
    breaks <- breaks[breaks >= start & breaks <= end]
    step <- if (length(breaks) > 1L) diff(breaks)[1L] else end - start
    digits <- max(0L, min(6L, as.integer(-floor(log10(step / 1e6) + 1e-9))))
    list(breaks = breaks, labels = paste(formatC(breaks / 1e6, format = "f", digits = digits, big.mark = ","), "Mb"))
  }

  # Each gene's lane, so names don't run into each other (at most three),
  # and whether it has room for its name: as the tab places them. A gene
  # whose drawn transcript is out of view takes no lane and has no name.
  signal_lanes <- function(genes, start, end, name_bases) {
    ends <- numeric()
    lane <- rep(NA_integer_, length(genes))
    named <- rep(FALSE, length(genes))
    for (i in seq_along(genes)) {
      span <- genes[[i]]$span
      from <- max(span[1L], start)
      to <- min(span[2L], end)
      if (from >= to) next
      right <- max(to, from + nchar(genes[[i]]$name) * name_bases + 2 * name_bases)
      free <- which(ends + name_bases < from)[1L]
      if (is.na(free)) {
        if (length(ends) < 3L) ends <- c(ends, -Inf)
        at <- length(ends)
        room <- ends[at] == -Inf
      } else {
        at <- free
        room <- TRUE
      }
      if (room) ends[at] <- max(ends[at], right)
      lane[i] <- at
      named[i] <- room
    }
    list(lane = lane, named = named, lanes = max(1L, length(ends)))
  }

  # The genes the tab drew, read from the request: each with its drawn
  # span (its transcript's first to last exon) and the part that codes.
  signal_genes <- function(sig, far, only_named = FALSE) {
    genes <- lapply(sig$genes, function(g) {
      exons <- lapply(g$exons, function(e) as.numeric(unlist(e)))
      exons <- exons[lengths(exons) == 2L]
      start <- as.numeric(signal_value(g$start))
      end <- as.numeric(signal_value(g$end))
      span <- if (length(exons)) c(exons[[1L]][1L], exons[[length(exons)]][2L]) else c(start, end)
      coding <- as.numeric(unlist(g$coding))
      name <- as.character(signal_value(g$name))
      id <- as.character(signal_value(g$id))
      if (!length(id)) id <- NA_character_
      if (!length(name)) name <- NA_character_
      display <- gene_display(id, name)
      name <- if (is.na(display$labels) || (only_named && (!display$named || ensembl_gene_id(display$labels)))) "" else display$labels
      list(name = name, kind = as.character(signal_value(g$kind)),
           strand = as.character(signal_value(g$strand)), start = start, end = end, span = span,
           exons = exons, coding = if (length(coding) == 2L) coding)
    })
    # Far out, protein-coding genes as plain bars (the tab's rule).
    if (far) genes <- Filter(function(g) identical(g$kind, "protein_coding"), genes)
    genes
  }

  # The arrowheads along the part of a gene that shows, the way it reads:
  # one every thirtieth of the view, or one in the middle of a part too
  # short for the first of those. None for a gene without a strand.
  signal_heads <- function(from, to, width, strand) {
    if (!isTRUE(strand %in% c("+", "-"))) return(NULL)
    step <- width / 30
    at <- if (from + step / 2 <= to) seq(from + step / 2, to, by = step) else (from + to) / 2
    way <- if (strand == "+") 1 else -1
    data.frame(x = at - way * width * 1e-4, xend = at)
  }

  # Opened and closed: the project's two change colours, a triangle up and
  # a triangle down, in one legend.
  signal_change_scales <- function(kinds, palette) {
    list(ggplot2::scale_fill_manual(values = stats::setNames(c(palette[["up"]], palette[["down"]]), kinds),
                                    limits = kinds, drop = FALSE, name = NULL),
         ggplot2::scale_shape_manual(values = stats::setNames(c(24, 25), kinds), limits = kinds, drop = FALSE,
                                     name = NULL))
  }

  # The legend of a plot, alone, for the foot of a stacked figure.
  signal_legend <- function(plot) {
    g <- ggplot2::ggplotGrob(plot)
    boxes <- g$grobs[grepl("^guide-box", g$layout$name)]
    boxes <- Filter(function(b) !inherits(b, "zeroGrob"), boxes)
    if (length(boxes)) boxes[[1L]]
  }

  # Plots stacked one under the other with their panels lined up, the
  # panels `heights` apart in proportion; `y_title` beside the rows
  # `y_rows`, and `legend` at the foot.
  signal_stack <- function(plots, heights, y_title = NULL, y_rows = NULL, legend = NULL, size = 13) {
    grobs <- lapply(plots, ggplot2::ggplotGrob)
    g <- do.call(rbind, c(grobs, list(size = "max")))
    panels <- g$layout[grepl("^panel", g$layout$name), , drop = FALSE]
    panels <- panels[order(panels$t), , drop = FALSE]
    g$heights[panels$t] <- grid::unit(heights, "null")
    if (!is.null(y_title) && length(y_rows)) {
      g <- gtable::gtable_add_cols(g, grid::unit(size * 1.6, "pt"), pos = 0)
      rows <- panels$t[y_rows]
      g <- gtable::gtable_add_grob(g, grid::textGrob(y_title, rot = 90, gp = grid::gpar(fontsize = size)),
                                   t = min(rows), b = max(rows), l = 1L, clip = "off", name = "signal-y-title")
      panels$l <- panels$l + 1L
      panels$r <- panels$r + 1L
    }
    if (!is.null(legend)) {
      g <- gtable::gtable_add_rows(g, grid::grobHeight(legend) + grid::unit(size * 0.4, "pt"), pos = -1)
      g <- gtable::gtable_add_grob(g, legend, t = nrow(g), l = min(panels$l), r = max(panels$r),
                                   clip = "off", name = "signal-legend")
    }
    g
  }

  # Save as Figure: the stretch the tab showed, its tracks on one scale,
  # the changed regions and the genes.
  signal_view_plot <- function(tab, s, render) {
    sig <- s$signal
    place <- sig$place
    if (is.null(place)) fail("The figure has no stretch to draw.")
    chromosome <- as.character(signal_value(place$chromosome))
    start <- as.numeric(signal_value(place$start))
    end <- as.numeric(signal_value(place$end))
    detail <- as.numeric(signal_value(place$detail))
    if (!length(start) || !length(end) || !is.finite(start) || !is.finite(end) || end <= start) {
      fail("The figure's stretch is empty.")
    }
    every <- isTRUE(as.logical(signal_value(figure_value(s, "every_sample"))))
    names_on <- !identical(as.logical(signal_value(figure_value(s, "gene_names"))), FALSE)
    size <- figure_number(s, "text_size")
    if (is.null(size)) size <- 13
    rows <- signal_rows(sig, s, every)
    length <- signal_length(rows, chromosome)
    edges <- signal_edges(start, end, detail, length)
    read <- new.env(parent = emptyenv())
    means <- signal_row_means(rows, chromosome, edges, read)
    # The scale is fitted to the samples, as the tab's: not to the controls.
    shown <- !vapply(rows, `[[`, logical(1), "faint") & !vapply(rows, function(r) isTRUE(r$control), logical(1))
    highest <- suppressWarnings(max(unlist(means[shown]), na.rm = TRUE))
    if (!is.finite(highest)) highest <- 0
    limit <- figure_number(s, "scale_limit")
    top <- if (is.null(limit)) signal_top(highest) else limit
    xlim <- c(start, end)
    axis <- signal_axis(start, end)
    width <- end - start
    blank <- ggplot2::element_blank()
    line <- ggplot2::element_line(colour = "black", linewidth = 0.4)
    theme <- plot_theme(s = s) +
      ggplot2::theme(legend.position = "none", plot.title.position = "plot", panel.border = blank,
                     panel.background = blank, plot.title = ggplot2::element_text(hjust = 0),
                     plot.subtitle = ggplot2::element_text(hjust = 0, size = size * 0.85))
    # Room between rows, so one row's top number keeps off the next's 0.
    inner <- ggplot2::theme(axis.title.x = blank, axis.text.x = blank, axis.ticks.x = blank,
                            axis.line.x = line, axis.line.y = line,
                            plot.margin = ggplot2::margin(size * 0.45, size * 0.6, size * 0.45, size * 0.3))
    plots <- list()
    heights <- numeric()
    title <- figure_text(s, "title")
    title <- if (length(title) && nzchar(title[1L])) title[1L] else signal_label(sig$name)
    genome <- signal_value(sig$genome)
    subtitle <- paste0(signal_place(chromosome, start, end), if (!is.null(genome) && nzchar(genome)) paste0(" (", genome, ")"))
    for (k in seq_along(rows)) {
      row <- rows[[k]]
      v <- means[[k]]
      d <- data.frame(xmin = edges$from, xmax = edges$to, value = v)
      d <- d[is.finite(d$value) & d$value > 0, , drop = FALSE]
      d$ymax <- pmin(d$value, top)
      colour <- if (row$group_row || isTRUE(row$control)) row$colour else signal_lighter(row$colour)
      name <- if (row$faint) paste(row$name, "(left out)") else row$name
      p <- ggplot2::ggplot(d) +
        ggplot2::geom_rect(ggplot2::aes(xmin = xmin, xmax = xmax, ymin = 0, ymax = ymax), fill = colour, colour = NA,
                           alpha = if (row$faint) 0.35 else 1) +
        ggplot2::annotate("text", x = start + width * 0.004, y = top, label = name, hjust = 0, vjust = 1,
                          size = (if (row$group_row) size else size * 0.85) / ggplot2::.pt) +
        ggplot2::scale_y_continuous(breaks = c(0, top / 2, top), labels = c("0", signal_said(top / 2), signal_said(top))) +
        ggplot2::coord_cartesian(xlim = xlim, ylim = c(0, top), expand = FALSE) +
        theme + inner + ggplot2::theme(axis.title.y = blank)
      if (k == 1L) p <- p + ggplot2::labs(title = title, subtitle = subtitle)
      plots[[k]] <- p
      heights <- c(heights, if (row$group_row && !isTRUE(row$control)) 1 else 0.55)
    }
    track_rows <- seq_along(rows)

    # The changed regions in view: opened in the project's higher colour,
    # closed in its lower one; a region narrower than a hair drawn as one.
    changed <- signal_changed(tab, s)
    here <- changed[changed$chromosome == chromosome & changed$end > start & changed$start < end, , drop = FALSE]
    palette <- change_palette(s)
    higher <- if (!is.null(s$comparison$higher)) as.character(signal_value(s$comparison$higher)) else "the first group"
    kinds <- c(paste(region_words(s$chip)$Up, "with", higher), paste(region_words(s$chip)$Down, "with", higher))
    if (nrow(here)) {
      here$xmin <- pmax(here$start, start)
      here$xmax <- pmax(pmin(here$end, end), here$xmin + width * 0.002)
      here$kind <- factor(ifelse(here$opened, kinds[1L], kinds[2L]), levels = kinds)
    } else {
      here <- data.frame(xmin = numeric(), xmax = numeric(), kind = factor(character(), levels = kinds))
    }
    side <- ggplot2::theme(axis.title.y = ggplot2::element_text(angle = 0, vjust = 0.5, hjust = 1),
                           axis.text.y = blank, axis.ticks.y = blank, axis.line = blank)
    # Each region's extent, and a triangle over it the way it changed (the
    # tab's arrows): Sandhill's closed blue is close to the first group's.
    plots[[length(plots) + 1L]] <- ggplot2::ggplot(here) +
      ggplot2::geom_rect(ggplot2::aes(xmin = xmin, xmax = xmax, ymin = 0.08, ymax = 0.38, fill = kind), colour = NA) +
      # A border of no width: ggplot2 drops a point whose colour is NA.
      ggplot2::geom_point(ggplot2::aes(x = (xmin + xmax) / 2, y = 0.72, shape = kind, fill = kind),
                          colour = "transparent", stroke = 0, size = size / 4.5) +
      signal_change_scales(kinds, palette) +
      ggplot2::coord_cartesian(xlim = xlim, ylim = c(0, 1), expand = FALSE, clip = "off") +
      ggplot2::labs(y = "Changed") + theme + inner + side
    heights <- c(heights, 0.3)

    # The genes, one transcript each, as the tab drew them: a line, its
    # exons (taller where it codes), arrowheads the way it reads, its name
    # under where its line comes into view.
    far <- width > 2e6
    genes <- signal_genes(sig, far, only_named_genes(s))
    inches <- attr(render, "inches")
    panel_inches <- max(2, (if (length(inches) == 2L) inches[1L] else 9) - 1.6)
    name_bases <- width / panel_inches * (size * 0.85 * 0.55 / 72)
    lanes <- signal_lanes(genes, start, end, if (names_on && !far) name_bases else 0)
    lane_y <- function(lane) -(lane - 0.5)
    lines <- list(); boxes <- list(); labels <- list(); heads <- list()
    for (i in seq_along(genes)) {
      lane <- lanes$lane[i]
      if (is.na(lane)) next
      g <- genes[[i]]
      y <- lane_y(lane) + if (names_on && !far) 0.18 else 0
      from <- max(g$span[1L], start)
      to <- min(g$span[2L], end)
      if (far) {
        boxes[[length(boxes) + 1L]] <- data.frame(xmin = from, xmax = max(to, from + width * 0.001), ymin = y - 0.1, ymax = y + 0.1)
        next
      }
      lines[[length(lines) + 1L]] <- data.frame(x = from, xend = to, y = y)
      for (e in g$exons) {
        a <- max(e[1L], start); b <- min(e[2L], end)
        if (a >= b) next
        boxes[[length(boxes) + 1L]] <- data.frame(xmin = a, xmax = max(b, a + width * 0.0005), ymin = y - 0.1, ymax = y + 0.1)
        if (!is.null(g$coding)) {
          ca <- max(a, g$coding[1L]); cb <- min(b, g$coding[2L])
          if (ca < cb) boxes[[length(boxes) + 1L]] <- data.frame(xmin = ca, xmax = max(cb, ca + width * 0.0005), ymin = y - 0.2, ymax = y + 0.2)
        }
      }
      along <- signal_heads(from, to, width, g$strand)
      if (!is.null(along)) heads[[length(heads) + 1L]] <- data.frame(along, y = y)
      if (names_on && lanes$named[i] && nzchar(g$name)) {
        labels[[length(labels) + 1L]] <- data.frame(x = from, y = y - 0.3, label = g$name)
      }
    }
    bind <- function(parts, columns) if (length(parts)) do.call(rbind, parts) else as.data.frame(stats::setNames(rep(list(numeric()), length(columns)), columns))
    lines <- bind(lines, c("x", "xend", "y"))
    boxes <- bind(boxes, c("xmin", "xmax", "ymin", "ymax"))
    heads <- bind(heads, c("x", "xend", "y"))
    labels <- if (length(labels)) do.call(rbind, labels) else data.frame(x = numeric(), y = numeric(), label = character())
    ink <- "grey15"
    genes_plot <- ggplot2::ggplot() +
      ggplot2::geom_segment(data = lines, ggplot2::aes(x = x, xend = xend, y = y, yend = y), colour = ink, linewidth = 0.4) +
      ggplot2::geom_rect(data = boxes, ggplot2::aes(xmin = xmin, xmax = xmax, ymin = ymin, ymax = ymax), fill = ink, colour = NA) +
      ggplot2::geom_segment(data = heads, ggplot2::aes(x = x, xend = xend, y = y, yend = y), colour = ink, linewidth = 0.3,
                            arrow = grid::arrow(length = grid::unit(size * 0.28, "pt"), angle = 35, type = "open")) +
      ggplot2::geom_text(data = labels, ggplot2::aes(x = x, y = y, label = label), hjust = 0, vjust = 1,
                         fontface = "italic", size = size * 0.85 / ggplot2::.pt) +
      ggplot2::scale_x_continuous(breaks = axis$breaks, labels = axis$labels) +
      ggplot2::coord_cartesian(xlim = xlim, ylim = c(-lanes$lanes, 0), expand = FALSE) +
      ggplot2::labs(y = "Genes", x = NULL) + theme + side +
      ggplot2::theme(axis.line.x = line,
                     plot.margin = ggplot2::margin(size * 0.15, size * 0.6, size * 0.4, size * 0.3))
    plots[[length(plots) + 1L]] <- genes_plot
    heights <- c(heights, lanes$lanes * if (names_on && !far) 0.5 else 0.25)

    legend <- signal_legend(ggplot2::ggplot(data.frame(kind = factor(kinds, levels = kinds), x = 0, y = 0)) +
                              ggplot2::geom_point(ggplot2::aes(x = x, y = y, shape = kind, fill = kind),
                                                  colour = "transparent", stroke = 0, size = size / 3.5) +
                              signal_change_scales(kinds, palette) +
                              plot_theme(s = s) + ggplot2::theme(legend.position = "bottom"))
    figure <- signal_stack(plots, heights, y_title = "Signal (per million reads)", y_rows = track_rows,
                           legend = legend, size = size)
    tall <- 520 + 300 * sum(vapply(rows, `[[`, logical(1), "group_row")) + 170 * sum(!vapply(rows, `[[`, logical(1), "group_row"))
    render(figure, width = 1800L, height = as.integer(min(4000, max(1000, tall))))
    facts <- list(top = top, highest = highest, detail = edges$detail, columns = length(edges$from),
                  start = edges$from[1L], end = edges$to[length(edges$to)], changed = nrow(here),
                  rows = I(lapply(seq_along(rows), function(k) {
                    row <- list(name = rows[[k]]$name, group = rows[[k]]$group, colour = rows[[k]]$colour,
                                faint = rows[[k]]$faint)
                    if (isTRUE(sig$columns_in_facts)) row$means <- I(signif(means[[k]], 9L))
                    row
                  })))
    list(facts = facts)
  }

  # The step's own picture: the signal at the most changed regions, each in
  # its own small panel with each group's signal on the panel's one scale
  # and the region under it, biggest change first (the Signal's list).
  signal_top_plot <- function(tab, s, render) {
    sig <- s$signal
    n <- signal_value(sig$regions)
    n <- if (is.null(n)) 6L else max(1L, as.integer(n))
    size <- figure_number(s, "text_size")
    if (is.null(size)) size <- 13
    changed <- utils::head(signal_changed(tab, s), n)
    if (!nrow(changed)) nothing_changed("No region passed the cutoffs, so there is no changed region's signal to show.")
    rows <- signal_rows(sig, s, FALSE)
    groups <- vapply(rows, `[[`, character(1), "name")
    colours <- vapply(rows, `[[`, character(1), "colour")
    limit <- figure_number(s, "scale_limit")
    palette <- change_palette(s)
    higher <- if (!is.null(s$comparison$higher)) as.character(signal_value(s$comparison$higher)) else "the first group"
    kinds <- c(paste(region_words(s$chip)$Up, "with", higher), paste(region_words(s$chip)$Down, "with", higher))
    lengths <- list()
    gap <- 0.2
    K <- length(rows)
    bars <- list(); regions <- list(); bases <- list(); scales <- list(); panels <- character(); facts <- list()
    quote <- function(x) paste0("\"", gsub("([\"\\\\])", "\\\\\\1", x), "\"")
    for (i in seq_len(nrow(changed))) {
      r <- changed[i, ]
      chromosome <- r$chromosome
      if (is.null(lengths[[chromosome]])) lengths[[chromosome]] <- signal_length(rows, chromosome)
      length <- lengths[[chromosome]]
      # Twenty times the region, never less than 10 kb (the tab's way to a
      # region, signal_region_view).
      region <- max(1, r$end - r$start)
      width <- min(max(region * 20, 1e4), length)
      wstart <- min(max(r$start + region / 2 - width / 2, 0), length - width)
      wend <- wstart + width
      detail <- 2^floor(log2(max(1, width / 400)))
      edges <- signal_edges(wstart, wend, detail, length)
      read <- new.env(parent = emptyenv())
      means <- signal_row_means(rows, chromosome, edges, read)
      highest <- suppressWarnings(max(unlist(means), na.rm = TRUE))
      if (!is.finite(highest)) highest <- 0
      top <- if (is.null(limit)) signal_top(highest) else limit
      said <- quote(signal_place(chromosome, r$start, r$end))
      panel <- if (nzchar(r$gene)) paste0("atop(italic(", quote(r$gene), "), ", said, ")") else said
      panels <- c(panels, panel)
      for (k in seq_len(K)) {
        base <- (K - k) * (1 + gap)
        d <- data.frame(panel = panel, xmin = edges$from, xmax = edges$to, value = means[[k]])
        d <- d[is.finite(d$value) & d$value > 0, , drop = FALSE]
        d$ymin <- rep(base, nrow(d))
        d$ymax <- base + pmin(d$value / top, 1)
        d$kind <- rep(groups[k], nrow(d))
        bars[[length(bars) + 1L]] <- d
        bases[[length(bases) + 1L]] <- data.frame(panel = panel, x = wstart, xend = wend, y = base)
      }
      regions[[i]] <- data.frame(panel = panel, xmin = r$start, xmax = max(r$end, r$start + width * 0.004),
                                 ymin = -0.3, ymax = -0.16, kind = if (r$opened) kinds[1L] else kinds[2L],
                                 x = wstart + width * 0.06)
      scales[[i]] <- data.frame(panel = panel, x = wend, y = (K - 1) * (1 + gap) + 1, label = paste0("0-", signal_said(top)))
      facts[[i]] <- list(id = r$id, gene = r$gene, fold = r$fc, padj = r$padj, chromosome = chromosome,
                         start = wstart, end = wend, detail = detail, top = top)
    }
    levels <- c(groups, kinds)
    values <- stats::setNames(c(colours, palette[["up"]], palette[["down"]]), levels)
    shapes <- stats::setNames(c(rep(22, length(groups)), 24, 25), levels)
    bars <- do.call(rbind, bars)
    regions <- do.call(rbind, regions)
    bases <- do.call(rbind, bases)
    scales <- do.call(rbind, scales)
    for (name in c("bars", "regions", "bases", "scales")) {
      d <- get(name)
      d$panel <- factor(d$panel, levels = panels)
      if (!is.null(d$kind)) d$kind <- factor(d$kind, levels = levels)
      assign(name, d)
    }
    # An unseen point for each group and each way of changing, so the
    # legend has every key (ggplot2 draws a layer's key only for values it
    # holds; the six regions may all have opened).
    keys <- data.frame(panel = factor(panels[1L], levels = panels), x = bases$x[1L], y = 0,
                       kind = factor(levels, levels = levels))
    blank <- ggplot2::element_blank()
    title <- figure_text(s, "title")
    p <- ggplot2::ggplot() +
      ggplot2::geom_point(data = keys, ggplot2::aes(x = x, y = y, fill = kind, shape = kind), alpha = 0,
                          colour = "transparent", stroke = 0) +
      ggplot2::geom_rect(data = bars, ggplot2::aes(xmin = xmin, xmax = xmax, ymin = ymin, ymax = ymax, fill = kind), colour = NA,
                         show.legend = FALSE) +
      ggplot2::geom_segment(data = bases, ggplot2::aes(x = x, xend = xend, y = y, yend = y), colour = "grey30", linewidth = 0.3) +
      ggplot2::geom_rect(data = regions, ggplot2::aes(xmin = xmin, xmax = xmax, ymin = ymin, ymax = ymax, fill = kind), colour = NA,
                         show.legend = FALSE) +
      # The way it changed, as a triangle at the region's left (the tab's
      # arrows): Sandhill's closed blue is close to the first group's.
      ggplot2::geom_point(data = regions, ggplot2::aes(x = (xmin + xmax) / 2, y = -0.04, fill = kind, shape = kind),
                          colour = "transparent", stroke = 0, size = size / 5) +
      ggplot2::geom_text(data = scales, ggplot2::aes(x = x, y = y, label = label), hjust = 1, vjust = 1,
                         size = size * 0.7 / ggplot2::.pt, colour = "grey30") +
      ggplot2::scale_fill_manual(values = values, limits = levels, drop = FALSE, name = NULL) +
      ggplot2::scale_shape_manual(values = shapes, limits = levels, drop = FALSE, name = NULL) +
      # The legend from the points: a square for each group, a triangle
      # for each way of changing.
      ggplot2::guides(fill = ggplot2::guide_legend(override.aes = list(size = size / 3.2, alpha = 1))) +
      ggplot2::coord_cartesian(ylim = c(-0.36, K * (1 + gap) - gap + 0.02), expand = FALSE) +
      ggplot2::facet_wrap(~panel, ncol = min(3L, length(panels)), scales = "free_x", labeller = ggplot2::label_parsed) +
      plot_theme(s = s) +
      ggplot2::theme(axis.text = blank, axis.ticks = blank, axis.line = blank, axis.title = blank,
                     panel.border = blank, panel.background = blank,
                     strip.background = blank, strip.text = ggplot2::element_text(size = size * 0.85),
                     panel.spacing.x = grid::unit(size * 1.2, "pt"), panel.spacing.y = grid::unit(size * 0.8, "pt"),
                     legend.position = "bottom")
    if (length(title) && nzchar(title[1L])) p <- p + ggplot2::labs(title = title[1L])
    columns <- min(3L, length(panels))
    render(p, width = 1600L, height = as.integer(if (length(panels) > columns) 1200L else 700L))
    list(facts = list(regions = I(facts), groups = I(groups), colours = I(unname(colours))))
  }

  signal_plots <- function(plot, tab, s, render) {
    if (plot == "signal_view") signal_view_plot(tab, s, render) else signal_top_plot(tab, s, render)
  }

  enrichment_plot_names <- c("enrichment_dot", "enrichment_bar", "gsea_volcano", "gsea_ridge", "gsea_bar")

  # RT-qPCR's tests and figures (assets/quick/qpcr.R, read before this file
  # in Sandhill's templates; absent when this file is read alone).
  qpcr <- if (exists("sandhill_qpcr", mode = "function")) sandhill_qpcr(environment()) else
    list(plots = character(), compare = function(request) fail("RT-qPCR's R code isn't loaded."))
  # A Western blot's Normalise figures (assets/quick/blots.R, read the same
  # way); its Compare groups is RT-qPCR's.
  blots <- if (exists("sandhill_blots", mode = "function")) sandhill_blots(environment()) else
    list(plots = character())

  run <- function(request, render) {
    if (request$action == "sample_size") {
      if (identical(request$plan$design,"visits")) need_packages("nlme")
      if (identical(request$plan$design,"batch") && identical(request$plan$goal,"all")) need_packages("mvtnorm")
      if (identical(request$plan$design,"time")) need_packages("survival")
      return(sandhill_size(request$plan))
    }
    if (request$action == "sheets") {
      need_packages("readxl")
      sheets <- tryCatch(readxl::excel_sheets(request$file), error = function(e) fail("Could not read the workbook."))
      return(list(sheets = I(sheets)))
    }
    if (request$action == "tximport") return(tximport_counts(request))
    if (request$action == "load") return(load_table(request))
    if (request$action == "load_geo_counts") return(load_geo_counts(request))
    if (request$action == "combine_counts") return(combine_counts(request))
    if (request$action == "symbols") return(add_symbols(request))
    if (request$action == "factors") return(sample_factors(request))
    if (request$action == "de_coefficients") {
      model <- de_model(strings(request$samples), request$design, request$batch)
      return(list(coefficients = I(colnames(model$m)[attr(model$m, "assign") != 0L])))
    }
    if (request$action == "differential") return(differential(request))
    if (request$action == "quality") return(quality_checks(request))
    if (request$action == "sc_read") return(sc_read(request))
    if (request$action == "sc_quality") return(sc_quality(request, render))
    if (request$action == "sc_cluster") return(sc_cluster(request, render))
    if (request$action == "sc_markers") return(sc_markers(request, render))
    if (request$action == "sc_names") return(sc_names(request, render))
    if (request$action == "sc_compare") return(sc_compare(request, render))
    if (request$action == "sc_pathways") return(sc_pathways(request, render))
    if (request$action == "enrich") return(enrich(request))
    if (request$action == "atac_nearby") return(atac_nearby(request, render))
    if (request$action == "atac_motifs") return(atac_motifs(request, render))
    if (request$action == "atac_motifs_genome_plot") return(atac_motifs_genome_plot(request, render))
    if (request$action == "qpcr_compare") return(qpcr$compare(request))
    # Compare Groups on a table of measurements (stats.R; docs/design/stats-graphs-plan.md, phase 1).
    if (request$action == "compare_groups") {
      result <- sandhill_compare$run(request$spec)
      return(list(sentence = result$sentence, facts = result[setdiff(names(result), c("sentence", "figures"))],
                  figures = result$figures))
    }
    # A figure page: the session's figures on one page (stats.R, phase 5).
    if (request$action == "figure_page") {
      result <- sandhill_page$run(request$spec)
      return(list(sentence = if (isTRUE(result$can_draw)) result$legend else result$why,
                  facts = result[setdiff(names(result), "figures")], figures = result$figures))
    }
    if (request$action == "pairs") {
      tab <- get_table(request$table)
      key <- as.character(column(tab, request$key, "the samples"))
      value <- as.character(column(tab, request$value, "the groups"))
      keep <- !is.na(key) & nzchar(key) & !is.na(value) & nzchar(value)
      return(list(pairs = I(Map(function(k, v) I(c(k, v)), key[keep], value[keep], USE.NAMES = FALSE))))
    }
    if (request$action == "workbook") {
      need_packages("writexl")
      first <- function(pairs) vapply(pairs, `[[`, character(1), 1L)
      second <- function(pairs) vapply(pairs, `[[`, character(1), 2L)
      sheets <- c(list(data.frame(Field = first(request$readme), Description = second(request$readme))),
                  lapply(second(request$sheets), get_table))
      names(sheets) <- workbook_names(c("Read_me", first(request$sheets)))
      tryCatch(writexl::write_xlsx(sheets, path = request$path), error = function(e) fail("Could not write the workbook."))
      return(list(facts = list(path = request$path)))
    }

    plot <- request$plot
    s <- request$settings
    groups <- if (!is.null(s$groups) && length(s$groups)) "ggsci"
    need_packages(switch(plot, top_genes = , results_heatmap = , variable_heatmap = ,
                         correlation = character(), pca = c("ggplot2", "ggrepel", groups),
                         library_sizes = , count_distribution = , gene_by_group = c("ggplot2", groups),
                         volcano = c("ggplot2", if (!is.null(s$gene)) "ggrepel"),
                         enrichment_dot = c("ggplot2", "patchwork"),
                         gsea_volcano = c("ggplot2", "ggrepel"),
                         gsea_ridge = c("ggplot2", "ggridges"),
                         signal_view = , signal_top = c("ggplot2", "gtable", "rtracklayer", "GenomicRanges",
                                                        "IRanges", "GenomeInfoDb"), "ggplot2"))
    if (plot %in% enrichment_plot_names) {
      return(enrichment_plots(plot, request$table, s, render))
    }
    if (plot %in% c("signal_view", "signal_top")) {
      return(signal_plots(plot, get_table(request$table), s, render))
    }
    if (plot %in% qpcr$plots) return(qpcr$plot(plot, get_table(request$table), s, render))
    if (plot %in% blots$plots) return(blots$plot(plot, get_table(request$table), s, render))
    tab <- get_table(request$table)
    if (plot %in% c("volcano", "ma", "up_down", "top_genes", "results_heatmap")) {
      return(de_plots(plot, tab, s, request$output, render))
    }
    if (plot %in% c("enrich_dot", "enrich_bar")) return(enrich_plots(plot, tab, s, render))
    expression_plots(plot, tab, s, render)
  }

  run_request <- function(request, template_plot) {
    uses_style <- template_plot || request$action %in% c("sc_quality", "sc_cluster", "sc_markers", "sc_names", "sc_compare")
    style_problem <- if (uses_style) plot_style_problem()
    if (!is.null(style_problem) && template_plot && request$plot %in% c("volcano", enrichment_plot_names)) {
      fail(paste0(style_problem, " to draw this plot."))
    }
    figures <- list()
    lacks <- character()
    drew <- FALSE
    directory <- request$figure_directory
    if (isTRUE(request$report)) directory <- NULL
    # A figure's preview or a copy at a paper's size
    # (docs/design/figure-options-plan.md) is drawn only into its file,
    # never live as well: nothing reaches the Console or the session's plots.
    quiet <- isTRUE(request$figure_quiet)
    relative <- if (is.null(request$figure_relative)) file.path("results", "figures") else request$figure_relative
    format <- if (is.null(request$figure_format)) "png" else request$figure_format
    size <- function(width, height) {
      inches <- c(request$figure_width, request$figure_height)
      if (length(inches) != 2L) return(list(width = width, height = height, res = 200))
      res <- if (is.null(request$figure_dpi)) 200 else request$figure_dpi
      list(width = round(inches[[1L]] * res), height = round(inches[[2L]] * res), res = res)
    }
    render <- function(plot, stem = request$figure_name, label = request$figure_label,
                       draw = plain_draw, draw_live = TRUE, width = 1600L, height = 1200L) {
      if (draw_live && !quiet) draw(plot)
      drew <<- TRUE
      if (!is.null(directory)) {
        file <- paste0(request$figure_prefix, "-", stem, ".", format)
        at <- size(width, height)
        lacks <<- union(lacks, write_figure(directory, file, plot, draw, at$width, at$height, format, at$res))
        figures[[length(figures) + 1L]] <<- list(file = file.path(relative, file), label = label)
      }
      invisible(NULL)
    }
    attr(render, "quiet") <- quiet
    # A paper's size in inches, which the figure keeps whatever it asks.
    paper <- as.numeric(unlist(c(request$figure_width, request$figure_height)))
    attr(render, "inches") <- if (length(paper) == 2L) paper
    if (quiet) {
      # PubOmixR's volcano and pheatmap draw as they are made: into nothing.
      grDevices::pdf(NULL)
      nothing <- grDevices::dev.cur()
      on.exit(if (nothing %in% grDevices::dev.list()) grDevices::dev.off(nothing), add = TRUE)
    }
    result <- run(request, render)
    if (!drew && template_plot && !is.null(request$figure_label) && !isTRUE(request$report)) {
      fail("The plot returned no figure.")
    }
    if (length(figures)) result$figures <- I(figures)
    if (drew && !is.null(style_problem)) {
      result$plot_style_note <- paste0("Drawn with basic styling. ", style_problem, " for the full plot style.")
    }
    if (length(lacks)) result$plot_style_note <- paste(c(result$plot_style_note, sandhill_font$missing(lacks)), collapse = " ")
    result
  }

  function(request) {
    if (identical(request$action, "compare_image_groups")) {
      # The tests are the engine's (stats.R, phase 2): R's own, and nlme's
      # mixed model from the Statistics kit when asked (Q1148).
      need_packages(c("ggplot2", "PubOmixR",
                      if (identical(request$comparison$test, "mixed_model")) "nlme"))
      problem <- plot_style_problem()
      result <- sandhill_image_compare(request, plot_theme, group_palette, plain_draw)
      if (!is.null(problem)) result$warnings <- I(c(result$warnings, problem))
      return(result)
    }
    template_plot <- identical(request$action, "plot") && !identical(request$plot, "top_genes")
    if (!template_plot) {
      if (request$action %in% c("differential", "de_coefficients")) {
        return(tryCatch(run_request(request, FALSE), error = function(e) {
          text <- conditionMessage(e)
          if (grepl("not (of )?full rank|rank.deficient", text, ignore.case = TRUE)) {
            fail("The design can't separate some groups or factors. Use factors whose groups overlap, or choose a simpler design.")
          }
          if (grepl("no (such )?level|levels? .* (not found|does not exist)", text, ignore.case = TRUE)) {
            fail("A group in this comparison has no samples in the design. Choose groups with samples or a different design.")
          }
          stop(e)
        }))
      }
      return(run_request(request, FALSE))
    }
    tryCatch(run_request(request, TRUE), error = function(e) {
      text <- trimws(gsub("[[:space:]]+", " ", conditionMessage(e)))
      if (inherits(e, "sandhill_nothing_changed") && !isTRUE(request$report)) {
        return(list(sentence = text, facts = list(nothing_changed = TRUE)))
      }
      if (!is.null(request$figure_label) && !isTRUE(request$report)) {
        return(list(problem = list(
          message = paste0(request$figure_label, " was not drawn. ", text),
          missing_packages = I(if (is.null(e$packages)) character() else e$packages)
        )))
      }
      if (!inherits(e, "sandhill_skip_figure")) stop(e)
      cat(text, "\n", sep = "")
      list(sentence = text)
    })
  }
})
