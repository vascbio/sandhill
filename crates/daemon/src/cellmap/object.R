  .map_kind <- function(x) {
    if (inherits(x, "Seurat")) return("seurat")
    if (inherits(x, "SingleCellExperiment")) return("single_cell_experiment")
    NULL
  }
  .map_embeddings <- function(x, kind) {
    if (kind == "seurat") return(SeuratObject::Reductions(x))
    SingleCellExperiment::reducedDimNames(x)
  }
  .map_matrix <- function(x) {
    length(dim(x)) == 2L && ncol(x) >= 2L &&
      ((is.numeric(x) && !is.complex(x)) || inherits(x, c("Matrix", "DelayedMatrix")))
  }
  .map_embedding <- function(x, kind, name) {
    if (kind == "seurat") return(SeuratObject::Embeddings(x, reduction = name))
    SingleCellExperiment::reducedDim(x, name, withDimnames = FALSE)
  }
