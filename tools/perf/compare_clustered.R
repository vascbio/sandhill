# Compares two clustered single-cell objects (results/sc_clustered.rds of
# two runs of the Guide's Clusters step) stage by stage, to find where
# they first differ: the layers, the variable genes, each reduction, the
# neighbour graphs and the clusters. Reads only.
#
#   Rscript tools/perf/compare_clustered.R A.rds B.rds
#
# Also says which matrix library (BLAS) this R finds first, since that is
# what made two runs on one Mac differ (docs/design/performance-plan.md).
suppressPackageStartupMessages(library(Seurat))
args <- commandArgs(trailingOnly = TRUE)
cat("matrix library this R finds first:", extSoftVersion()[["BLAS"]], "\n")
a <- readRDS(args[1])
b <- readRDS(args[2])
cat("cells:", ncol(a), ncol(b), " same cells in the same order:", identical(colnames(a), colnames(b)), "\n")
va <- VariableFeatures(a)
vb <- VariableFeatures(b)
cat("variable genes:", length(va), length(vb), " identical:", identical(va, vb), "\n")
for (l in intersect(Layers(a), Layers(b))) {
  x <- LayerData(a, layer = l)
  y <- LayerData(b, layer = l)
  cat(sprintf("layer %-12s %s: identical %s\n", l, paste(dim(x), collapse = " x "), identical(x, y)))
}
for (r in intersect(Reductions(a), Reductions(b))) {
  x <- Embeddings(a, r)
  y <- Embeddings(b, r)
  cat(sprintf("reduction %-8s %d x %d: identical %s, largest difference %.3g\n",
              r, nrow(x), ncol(x), identical(x, y), if (identical(dim(x), dim(y))) max(abs(x - y)) else NA))
}
for (g in intersect(names(a@graphs), names(b@graphs))) {
  cat("graph", g, "identical:", identical(a@graphs[[g]], b@graphs[[g]]), "\n")
}
cat("clusters A:", paste(table(a$cluster), collapse = " "), "\n")
cat("clusters B:", paste(table(b$cluster), collapse = " "), "\n")
cat("cells in a different cluster:", sum(as.character(a$cluster) != as.character(b$cluster)), "of", ncol(a), "\n")
