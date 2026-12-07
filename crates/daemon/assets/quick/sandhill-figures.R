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
                    average_is_log = "mean_log", group_order = "group_levels", labels = "label",
                    batch = "plot_batch", expression = "expression_table")

# Reads a saved table into the session under the name its file gives it,
# which is the name the figure's settings use.
sandhill_table <- function(file) {
  name <- tools::file_path_sans_ext(basename(file))
  sandhill_quick(list(action = "load", file = file, name = name))
  name
}

# The figure's settings from the named arguments: names as Sandhill records
# them, the groups as sample and group pairs, the expression table read in.
sandhill_settings <- function(args) {
  if (!is.null(args$groups)) {
    args$groups <- unname(Map(function(sample, group) list(sample, group),
                              names(args$groups), unname(args$groups)))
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

# Pathways, from the saved result in results/<result>.rds
pathway_dot_plot <- function(result, ..., file) sandhill_draw("enrichment_dot", result, list(...), file, load = FALSE)
pathway_bar_plot <- function(result, ..., file) sandhill_draw("enrichment_bar", result, list(...), file, load = FALSE)
gsea_volcano_plot <- function(result, ..., file) sandhill_draw("gsea_volcano", result, list(...), file, load = FALSE)
gsea_ridge_plot <- function(result, ..., file) sandhill_draw("gsea_ridge", result, list(...), file, load = FALSE)
gsea_bar_plot <- function(result, ..., file) sandhill_draw("gsea_bar", result, list(...), file, load = FALSE)
terms_dot_plot <- function(table, ..., file) sandhill_draw("enrich_dot", table, list(...), file)
terms_bar_plot <- function(table, ..., file) sandhill_draw("enrich_bar", table, list(...), file)

# ATAC-seq's Nearby genes and Motifs: their figures come out of the step's
# analysis, so these run the step again, writing into the folders `settings`
# names (the scripts point them into results/redrawn/).
nearby_genes <- function(table, settings, file) {
  sandhill_run(list(action = "atac_nearby", table = sandhill_table(table), settings = settings), file)
}
motifs <- function(table, settings, file) {
  sandhill_run(list(action = "atac_motifs", table = sandhill_table(table), settings = settings), file)
}
