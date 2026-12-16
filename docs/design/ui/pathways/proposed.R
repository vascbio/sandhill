# How fig/proposed-* were drawn, for docs/design/pathways-plan.md (P4).
# Not Sandhill's code: the saved Pathways results of a Bulk RNA-seq Guide
# (GEO's GSE52778, Find changed genes' "Each cell_line against N61311",
# over-representation with clusterProfiler on GO biological process) drawn
# with PubOmixR 0.3.7 and a few lines of ggplot2, to show what a fix would
# look like.
#
#   Rscript --vanilla proposed.R <the project's results folder> <out folder>

args <- commandArgs(TRUE); dir <- args[1]; out <- args[2]
library(ggplot2)
draw <- function(p, file, w, h) {
  png(file.path(out, file), width = w, height = h, res = 200, type = "cairo"); print(p); dev.off()
}
r <- function(n) readRDS(file.path(dir, paste0("airway_counts_deseq2_", n, "_vs_N61311_go_bp.rds")))
up <- "#E41A1C"; down <- "#1F78B4"
sides <- function(hi, lo) {
  scale_fill_manual(values = c(Up = up, Down = down), name = NULL,
                    labels = c(Up = paste("Higher in", hi), Down = paste("Higher in", lo)))
}
key <- theme(legend.position = "top", legend.justification = "center", legend.text = element_text(size = 12))

# N061011 vs N61311: 39 terms higher, none lower.
one <- r("N061011")
# The dot plot: only the panel that has terms, at the full width.
p <- PubOmixR::vizEnrichment(one, type = "dot", title_up = "Higher in N061011", title_down = "Higher in N61311")
draw(p[[1]] + theme(plot.title = element_text(colour = up, hjust = 0.5)), "proposed-dot-n061011-vs-n61311.png", 1600, 1200)
# The bar plot: no empty half, its side named, the names beside the bars,
# the gene sets in words.
b <- PubOmixR::vizEnrichment(one, type = "bar", title = "N061011 vs N61311", geneset_label = "GO biological process")
b$layers <- Filter(function(l) !inherits(l$geom, "GeomText"), b$layers)
m <- max(abs(b$data$score)) * 1.08
b1 <- suppressMessages(b +
  scale_x_continuous(limits = c(0, m), expand = expansion(mult = c(0, 0.02)), labels = function(x) x) +
  sides("N061011", "N61311") + key + labs(y = NULL) +
  theme(axis.text.y = element_text(size = 11, colour = "black")) +
  scale_y_discrete(labels = function(x) PubOmixR:::.wrap_text(x, width = 32)))
draw(b1, "proposed-bar-n061011-vs-n61311.png", 1600, 1200)

# N052611 vs N61311, both sides: the key names them, names on one line up
# to 60 characters, and the figure taller so a name of two lines has room.
two <- r("N052611")
b2 <- PubOmixR::vizEnrichment(two, type = "bar", title = "N052611 vs N61311",
                              geneset_label = "GO biological process", label_wrap = 60)
draw(suppressMessages(b2 + sides("N052611", "N61311") + key), "proposed-bar-n052611-vs-n61311.png", 1600, 1400)
