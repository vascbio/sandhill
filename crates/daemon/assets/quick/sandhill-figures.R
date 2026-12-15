# Sandhill's figures, called by name.
#
# Each function draws one kind of figure the way the Guide drew it: it
# hands its named arguments to Sandhill's own drawing code in
# .sandhill/quick.R, the code the app ran, and writes the picture to
# `file`. The scripts beside this file call them. Run a script in R from
# the project folder, for example:
#   source("scripts/05-volcano-r1881-vs-vehicle.R")
# The scripts need the R packages the steps used; methods.txt names them
# with their versions.

source(".sandhill/quick.R")

# The settings' names as the scripts write them, and as Sandhill records them.
sandhill_names <- c(ids = "gene", fold_change = "fc", adjusted_p = "padj", average = "mean",
                    average_is_log = "mean_log", group_order = "group_levels",
                    shape_order = "shape_levels", labels = "label",
                    batch = "plot_batch", expression = "expression_table")

# Reads a saved table into the session under the name its file gives it,
# which is the name the figure's settings use.
sandhill_table <- function(file) {
  name <- tools::file_path_sans_ext(basename(file))
  sandhill_quick(list(action = "load", file = file, name = name))
  name
}

# How a figure looks (Options… in the Guide): each option a named argument,
# gathered back into the figure's options; `colours` stays as it is.
sandhill_looks <- c("labelled", "label_genes", "text_size", "dots", "fold_change_limit",
                    "significance_limit", "group_titles", "title", "genes_shown", "gene_names", "only_named_genes",
                    "sample_names", "terms", "wrap", "panel_titles", "every_sample", "scale_limit",
                    "bars", "colour_by", "shape_by", "heatmap_factors")

# The figure's settings from the named arguments: names as Sandhill records
# them, the groups as sample and group pairs, the expression table read in,
# the options together. NULL options are Sandhill's (automatic, no title).
sandhill_settings <- function(args) {
  looks <- names(args) %in% sandhill_looks
  if (any(looks)) {
    figure <- Filter(Negate(is.null), args[looks])
    args <- args[!looks]
    args$figure <- lapply(figure, function(value) if (length(value) > 1L) as.list(value) else value)
  }
  if (!is.null(args$colours)) args$colours <- as.list(args$colours)
  if (!is.null(args$colour_scheme)) {
    args$colours$scheme <- args$colour_scheme
    args$colour_scheme <- NULL
  }
  if (!is.null(args$factor_palettes)) {
    args$colours$factor_palettes <- args$factor_palettes
    args$factor_palettes <- NULL
  }
  if (!is.null(args$group_colours)) {
    args$colours$groups <- as.list(args$group_colours)
    args$group_colours <- NULL
  }
  # The samples' levels of the colour factor, and of the shape factor.
  for (pairs in c("groups", "shapes")) {
    if (!is.null(args[[pairs]])) {
      args[[pairs]] <- unname(Map(function(sample, level) list(sample, level),
                                  names(args[[pairs]]), unname(args[[pairs]])))
    }
  }
  if (!is.null(args$expression)) args$expression <- sandhill_table(args$expression)
  hit <- names(args) %in% names(sandhill_names)
  names(args)[hit] <- sandhill_names[names(args)[hit]]
  args
}

# Runs one of Sandhill's requests with its pictures written into the folder
# of `file`, named after it, and nothing drawn on screen.
sandhill_run <- function(request, file) {
  folder <- dirname(file)
  dir.create(folder, recursive = TRUE, showWarnings = FALSE)
  stem <- tools::file_path_sans_ext(basename(file))
  request$figure_directory <- folder
  request$figure_prefix <- stem
  request$figure_name <- "figure"
  request$figure_label <- stem
  request$figure_quiet <- TRUE
  grDevices::pdf(NULL)
  on.exit(grDevices::dev.off(), add = TRUE)
  result <- sandhill_quick(request)
  if (!is.null(result$sentence) && is.null(result$figures)) message(result$sentence)
  drawn <- vapply(result$figures, function(figure) basename(figure$file), character(1))
  # One picture takes the script's own name; a step that draws several
  # keeps each one's name after the script's.
  if (length(drawn) == 1L) file.rename(file.path(folder, drawn), file)
  invisible(file.path(folder, if (length(drawn) == 1L) basename(file) else drawn))
}

# Draws `plot` from `table`, a saved table's file (or, for pathways, the
# saved result's name), with the figure's named settings.
sandhill_draw <- function(plot, table, args, file, load = TRUE) {
  name <- if (load) sandhill_table(table) else table
  sandhill_run(list(action = "plot", plot = plot, table = name, settings = sandhill_settings(args)), file)
}

# Quality check
library_sizes_plot <- function(table, ..., file) sandhill_draw("library_sizes", table, list(...), file)
count_distribution_plot <- function(table, ..., file) sandhill_draw("count_distribution", table, list(...), file)
pca_plot <- function(table, ..., file) sandhill_draw("pca", table, list(...), file)
sample_correlation_plot <- function(table, ..., file) sandhill_draw("correlation", table, list(...), file)
variable_heatmap <- function(table, ..., file) sandhill_draw("variable_heatmap", table, list(...), file)
gene_by_group_plot <- function(table, ..., file) sandhill_draw("gene_by_group", table, list(...), file)

# Find changed genes or regions
volcano_plot <- function(table, ..., file) sandhill_draw("volcano", table, list(...), file)
ma_plot <- function(table, ..., file) sandhill_draw("ma", table, list(...), file)
changed_heatmap <- function(table, ..., file) sandhill_draw("results_heatmap", table, list(...), file)
up_down_plot <- function(table, ..., file) sandhill_draw("up_down", table, list(...), file)

# The Signal's figures, from the run's bigWig tracks (read with rtracklayer)
# and Find changed regions' table: a stretch saved from the Signal tab, and
# the step's own picture of the most changed regions.
signal_plot <- function(table, ..., file) sandhill_draw("signal_view", table, list(...), file)
most_changed_signal_plot <- function(table, ..., file) sandhill_draw("signal_top", table, list(...), file)

# RT-qPCR, from the tables its steps saved in results/qpcr/: each
# reference gene by group and their stability, each target by group with
# the tests' p-values (`tests`, the fold changes' file), every fold change.
qpcr_reference_genes_plot <- function(table, ..., file) sandhill_draw("qpcr_reference_cq", table, list(...), file)
qpcr_stability_plot <- function(table, ..., file) sandhill_draw("qpcr_stability", table, list(...), file)
qpcr_targets_plot <- function(table, reference = NULL, tests = NULL, measure = NULL, fixed = FALSE, ..., file) {
  args <- list(...)
  args$qpcr <- Filter(Negate(is.null), list(reference = reference,
                                            tests = if (!is.null(tests)) sandhill_table(tests),
                                            measure = measure, fixed = if (isTRUE(fixed)) TRUE))
  sandhill_draw("qpcr_by_group", table, args, file)
}
qpcr_fold_changes_plot <- function(table, reference = NULL, ..., file) {
  args <- list(...)
  args$qpcr <- Filter(Negate(is.null), list(reference = reference))
  sandhill_draw("qpcr_fold_changes", table, args, file)
}

# A Western blot's Normalise, from results/blots/loading.tsv: the loading
# control in each lane, and the housekeeping protein against total
# protein. Its Compare groups' figures are RT-qPCR's, with the blot's
# `measure` ("Band ÷ total protein").
blot_loading_plot <- function(table, reference = NULL, ..., file) {
  args <- list(...)
  args$qpcr <- Filter(Negate(is.null), list(reference = reference))
  sandhill_draw("blot_loading", table, args, file)
}
blot_housekeeping_plot <- function(table, reference = NULL, ..., file) {
  args <- list(...)
  args$qpcr <- Filter(Negate(is.null), list(reference = reference))
  sandhill_draw("blot_housekeeping", table, args, file)
}
# Its linear range (phase 5), from results/blots/linear-range.tsv.
blot_linear_plot <- function(table, ..., file) {
  sandhill_draw("blot_linear", table, list(...), file)
}

# Motifs against the genome, from the table its step saved
motifs_genome_plot <- function(table, ..., file) {
  sandhill_run(list(action = "atac_motifs_genome_plot", table = table, settings = list(...)), file)
}

# Pathways, from the saved result in results/<result>.rds
pathway_dot_plot <- function(result, ..., file) sandhill_draw("enrichment_dot", result, list(...), file, load = FALSE)
pathway_bar_plot <- function(result, ..., file) sandhill_draw("enrichment_bar", result, list(...), file, load = FALSE)
gsea_volcano_plot <- function(result, ..., file) sandhill_draw("gsea_volcano", result, list(...), file, load = FALSE)
gsea_ridge_plot <- function(result, ..., file) sandhill_draw("gsea_ridge", result, list(...), file, load = FALSE)
gsea_bar_plot <- function(result, ..., file) sandhill_draw("gsea_bar", result, list(...), file, load = FALSE)
terms_dot_plot <- function(table, ..., file) sandhill_draw("enrich_dot", table, list(...), file)
terms_bar_plot <- function(table, ..., file) sandhill_draw("enrich_bar", table, list(...), file)

# RNA-seq's Read quality and the two countings compared: drawn by
# Sandhill's base-R files, copied beside this one, run as Sandhill runs
# them. `picture` is the one of the file's pictures that becomes `file`;
# without it the file writes `file` itself.
sandhill_base_r <- function(script, tables, picture, file) {
  dir.create(dirname(file), recursive = TRUE, showWarnings = FALSE)
  folder <- tempfile("sandhill-figure-")
  dir.create(folder)
  on.exit(unlink(folder, recursive = TRUE), add = TRUE)
  out <- if (is.null(picture)) file else folder
  status <- system2(file.path(R.home("bin"), "Rscript"),
                    c("--vanilla", shQuote(file.path("scripts", script)), shQuote(c(tables, out))))
  if (!is.null(picture)) {
    drawn <- file.path(folder, paste0(picture, ".png"))
    if (!file.exists(drawn)) stop(picture, " wasn't drawn: its measurements may be missing.")
    file.copy(drawn, file, overwrite = TRUE)
  }
  if (!identical(status, 0L) || !file.exists(file)) stop("R stopped while drawing ", file, ".")
  invisible(file)
}

# Read quality, from the counting's measurements
read_pairs_plot <- function(table, file) sandhill_base_r("read-quality.R", table, "read-pairs-per-sample", file)
ribosomal_rna_plot <- function(table, file) sandhill_base_r("read-quality.R", table, "ribosomal-rna", file)

# Read quality, from the full pipeline's measurements
pipeline_read_pairs_plot <- function(table, coverage, file) {
  sandhill_base_r("pipeline-read-quality.R", c(table, coverage), "read-pairs-per-sample", file)
}
pipeline_ribosomal_rna_plot <- function(table, coverage, file) {
  sandhill_base_r("pipeline-read-quality.R", c(table, coverage), "ribosomal-rna", file)
}
where_reads_fall_plot <- function(table, coverage, file) {
  sandhill_base_r("pipeline-read-quality.R", c(table, coverage), "where-reads-fall", file)
}
coverage_along_genes_plot <- function(table, coverage, file) {
  sandhill_base_r("pipeline-read-quality.R", c(table, coverage), "coverage-along-genes", file)
}

# The two countings compared, gene by gene
counts_both_ways_plot <- function(genes, file) sandhill_base_r("compare-counts.R", genes, NULL, file)

# ATAC-seq's Nearby genes and Motifs: their figures come out of the step's
# analysis, so these run the step again, writing into the folders `settings`
# names (the scripts point them into results/redrawn/).
nearby_genes <- function(table, settings, file) {
  sandhill_run(list(action = "atac_nearby", table = sandhill_table(table), settings = settings), file)
}
motifs <- function(table, settings, file) {
  sandhill_run(list(action = "atac_motifs", table = sandhill_table(table), settings = settings), file)
}
