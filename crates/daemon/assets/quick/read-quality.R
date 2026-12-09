# The counting environment draws these without adding to the person's R libraries.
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
d <- read.delim(args[1], quote = "", check.names = FALSE, colClasses = c(sample = "character", group = "character"))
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

draw <- function(name, values, sample, group, units, cutoff, cutoff_name, stack = FALSE) {
    if (!length(sample)) return(invisible())
    target <- file.path(args[2], paste0(name, ".png"))
    temporary <- tempfile(tmpdir = args[2], fileext = ".png")
    on.exit(unlink(temporary))
    sandhill_device(temporary, width = min(4200, max(1200, length(sample) * 48)), height = 900, res = 150, type = "cairo")
    tryCatch({
        par(mar = c(bottom_margin(sample), 5, 2.5, right_margin(sample, 5, 1)),
            mgp = c(2.7, 0.7, 0))
        top <- max(c(1, values, cutoff), na.rm = TRUE)
        if (stack) top <- max(top, colSums(values))
        legend_labels <- unique(group)
        legend_colors <- colors[legend_labels]
        if (stack) {
            legend_labels <- c(legend_labels, "not counted")
            legend_colors <- c(legend_colors, grey)
        }
        x <- seq_along(sample)
        plot(NA, xlim = c(.4, length(sample) + .6), ylim = c(0, top * 1.16),
             axes = FALSE, xlab = "", ylab = units, yaxs = "i", xaxs = "i")
        axis(2, las = 1)
        if (stack) {
            rect(x - .36, values[1, ], x + .36, colSums(values), col = grey, border = NA)
            rect(x - .36, 0, x + .36, values[1, ], col = colors[group], border = NA)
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
        legend("top", legend = legend_labels, fill = legend_colors, border = NA,
               bty = "n", horiz = length(legend_labels) < 7L, cex = .75)
    }, finally = dev.off())
    if (!file.rename(temporary, target)) stop("The figure couldn't be saved.")
}

tryCatch({
    has_depth <- is.finite(d$reads) & is.finite(d$counted)
    s <- d[has_depth, ]
    scale <- if (any(s$reads >= 1000000)) 1000000 else 1
    units <- if (all(d$paired)) "Read pairs" else if (any(d$paired)) "Reads or read pairs" else "Reads"
    if (scale > 1) units <- paste(units, "(millions)")
    draw("read-pairs-per-sample",
         rbind(s$counted, pmax(0, s$reads - s$counted)) / scale, s$sample, s$group,
         units, median(d$reads, na.rm = TRUE) / (3 * scale), "a third of the median", stack = TRUE)
}, error = function(e) message("Read pairs per sample skipped. ", conditionMessage(e)))

tryCatch({
    s <- d[is.finite(d$percent_ribosomal), ]
    draw("ribosomal-rna", s$percent_ribosomal, s$sample, s$group, "On ribosomal RNA genes (%)", 20, "20%")
}, error = function(e) message("Reads on ribosomal RNA genes skipped. ", conditionMessage(e)))
