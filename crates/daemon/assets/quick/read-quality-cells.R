args <- commandArgs(trailingOnly = TRUE)
table <- read.delim(args[1], check.names = FALSE)
dir.create("results/figures", showWarnings = FALSE, recursive = TRUE)
path <- function(name) file.path("results/figures", paste0(name, ".png"))
draw_bars <- function(name, values, label) {
    png(path(name), width = 1100, height = 680, res = 112)
    par(mar = c(7, 5, 2, 1))
    barplot(values, names.arg = table$Library, ylab = label, las = 2,
            col = "#547d99", border = NA, ylim = c(0, max(1, values) * 1.08))
    dev.off()
}
draw_bars("single-cell-library-sizes", table$Cells, "Cells found")
draw_bars("single-cell-genes-per-cell", table[["Median genes"]], "Median genes per cell")
for (i in seq_len(nrow(table))) {
    library <- table$Library[i]
    ranked <- read.delim(file.path("results/reads", library, "barcode-rank.tsv"))
    png(path(paste0("barcode-rank-", library)), width = 1100, height = 680, res = 112)
    ranked <- ranked[ranked$molecules > 0, ]
    colour <- ifelse(ranked$cell > 0, "#166e73", "#a9afba")
    plot(ranked$rank, ranked$molecules, col = colour, pch = 16, cex = 0.45,
         log = "xy", xlab = "Barcode rank", ylab = "Molecules per barcode")
    legend("topright", c("Cells found", "Other droplets"), pch = 16,
           col = c("#166e73", "#a9afba"), bty = "n")
    dev.off()
}
