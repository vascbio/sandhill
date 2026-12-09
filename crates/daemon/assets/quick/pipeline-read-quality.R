# The full pipeline's Read quality figures, in base R so any R draws them
# without adding to the person's R libraries. Arguments: the quality table,
# the coverage along genes, and the folder for the pictures.
# The picture's device: the step's PNG, or with SANDHILL_FIGURE_DEVICE
# ("pdf 3.5 2.6 300": the format, the width and height in inches and the
# dpi) a copy for a paper at that size, as the plot window's Save asks.
sandhill_device <- function(file, ...) {
    asked <- strsplit(Sys.getenv("SANDHILL_FIGURE_DEVICE"), " ", fixed = TRUE)[[1L]]
    if (length(asked) != 4L) return(grDevices::png(file, ...))
    size <- as.numeric(asked[2:4])
    switch(asked[1L],
        svg = grDevices::svg(file, width = size[1L], height = size[2L]),
        pdf = (if (capabilities("cairo")) grDevices::cairo_pdf else grDevices::pdf)(file, width = size[1L], height = size[2L]),
        grDevices::png(file, width = round(size[1L] * size[3L]), height = round(size[2L] * size[3L]),
                       res = size[3L], type = if (capabilities("cairo")) "cairo" else getOption("bitmapType")))
}

args <- commandArgs(TRUE)
d <- read.delim(args[1], quote = "", check.names = FALSE,
                colClasses = c(sample = "character", group = "character", library_type = "character"))
d$paired <- tolower(d$paired) == "true"
d$group[is.na(d$group) | d$group == ""] <- "Samples"
levels <- unique(d$group)
npg <- c("#E64B35", "#4DBBD5", "#00A087", "#3C5488", "#F39B7F",
                 "#8491B4", "#91D1C2", "#DC0000", "#7E6148", "#B09C85")
palette <- if (length(levels) <= length(npg)) npg else
    c("#1F77B4", "#FF7F0E", "#2CA02C", "#D62728", "#9467BD",
                 "#8C564B", "#E377C2", "#7F7F7F", "#BCBD22", "#17BECF")
colors <- setNames(rep_len(palette, length(levels)), levels)
grey <- "#C8C8C8"
out <- args[3]

picture <- function(name, width, body) {
    target <- file.path(out, paste0(name, ".png"))
    temporary <- tempfile(tmpdir = out, fileext = ".png")
    on.exit(unlink(temporary))
    sandhill_device(temporary, width = width, height = 900, res = 150, type = "cairo")
    tryCatch(body(), finally = dev.off())
    if (!file.rename(temporary, target)) stop("The figure couldn't be saved.")
}

# The sample names under the bars: their size and slant, and the margins (in
# lines) that keep them inside the picture (Juanjose, 2026-12-07, Q877 and
# Q879). The bottom holds the longest name as drawn, never less than a quarter
# of the picture's height (the step's own 6-inch picture keeps its 7.5 lines)
# nor more than half of it. On the right, the last names lean past the frame,
# which spans .4 to n + .6: the margin leaves them room, never less than
# `least` lines nor more than half the width.
name_cex <- .72
name_angle <- 310
name_slant <- (360 - name_angle) * pi / 180
bottom_margin <- function(sample) {
    room <- max(strwidth(sample, "inches", cex = name_cex)) * sin(name_slant) +
        strheight("M", "inches", cex = name_cex) * cos(name_slant)
    height <- par("din")[2L]
    min(height / 2, max(height / 4, room + par("csi"))) / par("csi")
}
right_margin <- function(sample, left, least) {
    line <- par("csi")
    lean <- strwidth(sample, "inches", cex = name_cex) * cos(name_slant) + line / 4
    inside <- par("din")[1L] - left * line
    share <- (seq_along(sample) - .4) / (length(sample) + .2)
    min(inside / 2, max(least * line, (lean - (1 - share) * inside) / share)) / line
}

bars <- function(name, values, sample, group, units, cutoff, cutoff_name,
                 fills = NULL, labels = NULL) {
    if (!length(sample)) return(invisible())
    stacked <- is.matrix(values)
    picture(name, min(4200, max(1200, length(sample) * 48)), function() {
        par(mar = c(bottom_margin(sample), 5, 2.5, right_margin(sample, 5, 1)),
            mgp = c(2.7, 0.7, 0))
        top <- if (stacked) max(colSums(values), cutoff, 1, na.rm = TRUE) else max(c(1, values, cutoff), na.rm = TRUE)
        x <- seq_along(sample)
        plot(NA, xlim = c(.4, length(sample) + .6), ylim = c(0, top * 1.16),
             axes = FALSE, xlab = "", ylab = units, yaxs = "i", xaxs = "i")
        axis(2, las = 1)
        if (stacked) {
            bottom <- rep(0, length(sample))
            for (row in seq_len(nrow(values))) {
                fill <- if (is.null(fills)) colors[group] else fills[row]
                if (is.null(fills) && row > 1) fill <- grey
                rect(x - .36, bottom, x + .36, bottom + values[row, ], col = fill, border = NA)
                bottom <- bottom + values[row, ]
            }
        } else {
            rect(x - .36, 0, x + .36, values, col = colors[group], border = NA)
        }
        text(x, -par("usr")[4] * .018, sample, srt = name_angle, adj = c(0, 1), xpd = TRUE,
             cex = name_cex)
        if (is.finite(cutoff)) {
            abline(h = cutoff, lty = 2, col = "grey45")
            mtext(cutoff_name, side = 4, at = cutoff, line = -1.2, las = 1, adj = 1, cex = .72, col = "grey25")
        }
        box()
        legend_labels <- if (is.null(labels)) unique(group) else labels
        legend_fill <- if (is.null(fills)) colors[legend_labels] else fills
        if (is.null(fills) && stacked) {
            legend_labels <- c(legend_labels, "not aligned")
            legend_fill <- c(legend_fill, grey)
        }
        legend("top", legend = legend_labels, fill = legend_fill, border = NA,
               bty = "n", horiz = length(legend_labels) < 7L, cex = .75)
    })
}

tryCatch({
    s <- d[is.finite(d$reads) & is.finite(d$kept) & is.finite(d$percent_aligned), ]
    scale <- if (any(s$reads >= 1000000)) 1000000 else 1
    units <- if (all(d$paired)) "Read pairs" else if (any(d$paired)) "Reads or read pairs" else "Reads"
    if (scale > 1) units <- paste(units, "(millions)")
    # In decimals: whole-number shares make R read the columns as integers,
    # whose product overflows past 2^31 (Q879).
    aligned <- as.numeric(s$kept) * s$percent_aligned / 100
    bars("read-pairs-per-sample", rbind(aligned, pmax(0, s$reads - aligned)) / scale,
         s$sample, s$group, units, median(d$reads, na.rm = TRUE) / (3 * scale), "a third of the median")
}, error = function(e) message("Read pairs per sample skipped. ", conditionMessage(e)))

tryCatch({
    s <- d[is.finite(d$percent_ribosomal), ]
    bars("ribosomal-rna", s$percent_ribosomal, s$sample, s$group, "On ribosomal RNA genes (%)", 20, "20%")
}, error = function(e) message("Reads on ribosomal RNA genes skipped. ", conditionMessage(e)))

tryCatch({
    s <- d[is.finite(d$percent_exonic) & is.finite(d$percent_intronic) & is.finite(d$percent_intergenic), ]
    bars("where-reads-fall", rbind(s$percent_exonic, s$percent_intronic, s$percent_intergenic),
         s$sample, s$group, "Share of reads (%)", 20, "one in five",
         fills = c(npg[1:2], grey), labels = c("exons", "introns", "between genes"))
}, error = function(e) message("Where the reads fall skipped. ", conditionMessage(e)))

tryCatch({
    profile <- read.delim(args[2], quote = "", check.names = FALSE, colClasses = c(sample = "character"))
    profile <- profile[is.finite(profile$position) & is.finite(profile$coverage), ]
    if (!nrow(profile)) stop("no coverage profile")
    samples <- unique(profile$sample)
    picture("coverage-along-genes", 1500, function() {
        par(mar = c(5, 5, 2.5, 1), mgp = c(2.7, 0.7, 0))
        scaled <- lapply(samples, function(name) {
            p <- profile[profile$sample == name, ]
            p$coverage <- p$coverage / mean(p$coverage[p$coverage > 0])
            p
        })
        top <- max(sapply(scaled, function(p) max(p$coverage, na.rm = TRUE)), 1.2)
        plot(NA, xlim = c(0, 100), ylim = c(0, top * 1.1), axes = FALSE,
             xlab = "Position along genes, 5' to 3' (%)", ylab = "Coverage (1 is the gene's average)",
             yaxs = "i", xaxs = "i")
        axis(1)
        axis(2, las = 1)
        for (i in seq_along(samples)) {
            group <- d$group[match(samples[i], d$sample)]
            if (is.na(group)) group <- "Samples"
            lines(scaled[[i]]$position, scaled[[i]]$coverage, col = colors[group], lwd = 1.4)
        }
        abline(h = 1, lty = 2, col = "grey45")
        box()
        shown <- unique(d$group[match(samples, d$sample)])
        shown <- shown[!is.na(shown)]
        if (length(shown)) {
            legend("top", legend = shown, col = colors[shown], lwd = 2, bty = "n",
                   horiz = length(shown) < 7L, cex = .75)
        }
    })
}, error = function(e) message("Coverage along genes skipped. ", conditionMessage(e)))
