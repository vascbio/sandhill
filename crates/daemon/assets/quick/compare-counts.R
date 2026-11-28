# Both counts, side by side: each gene's mean count both ways, in base R so
# any R draws it without adding to the person's R libraries. Arguments: the
# genes table and the picture to write.
args <- commandArgs(TRUE)
d <- read.delim(args[1], quote = "", check.names = FALSE,
                colClasses = c(gene_id = "character", gene_name = "character"))
d <- d[tolower(d$in_quick) == "true" & tolower(d$in_pipeline) == "true", ]
target <- args[2]
x <- log10(d$mean_quick + 1)
y <- log10(d$mean_pipeline + 1)
most <- tolower(d$differs_most) == "true"
top <- max(1, ceiling(max(c(x, y), na.rm = TRUE)))
temporary <- tempfile(tmpdir = dirname(target), fileext = ".png")
on.exit(unlink(temporary))
png(temporary, width = 1200, height = 1050, res = 150, type = "cairo")
tryCatch({
    par(mar = c(4.6, 4.8, 2.5, 1), mgp = c(2.7, 0.7, 0))
    plot(NA, xlim = c(0, top), ylim = c(0, top), axes = FALSE, xaxs = "i", yaxs = "i",
         xlab = expression("Quick count, log"[10] * "(mean count + 1)"),
         ylab = expression("Full pipeline, log"[10] * "(mean count + 1)"))
    axis(1)
    axis(2, las = 1)
    abline(0, 1, lty = 2, col = "grey50")
    points(x[!most], y[!most], pch = 16, cex = .45, col = adjustcolor("#555555", .35))
    points(x[most], y[most], pch = 16, cex = .8, col = "#D62728")
    if (any(most)) {
        above <- y[most] >= x[most]
        text(x[most], y[most], d$gene_name[most], pos = ifelse(above, 2, 4), cex = .62, col = "#222222")
    }
    box()
    legend("topleft", legend = c("a gene", "differs most"), pch = 16,
           col = c("#8A8A8A", "#D62728"), bty = "n", horiz = TRUE, cex = .75,
           inset = c(0, -.07), xpd = TRUE)
}, finally = dev.off())
if (!file.rename(temporary, target)) stop("The figure couldn't be saved.")
