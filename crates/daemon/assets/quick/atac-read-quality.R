# Bulk ATAC-seq's Read quality figures, in base R so any R draws them
# without adding to the person's R libraries. The app draws the same four
# on screen. Each figure is one function, so a script that sources this
# file can call it with its own tables:
#   samples: one row per sample with sample, group, paired_end,
#            usable_fragments and frip (a share from 0 to 1);
#   sizes:   sample, length (bases) and count, for paired-end samples;
#   profile: sample, offset (bases from the gene start) and signal.
# Colours follow the groups in the order of `samples`, the same in every
# figure. Each function writes `file` as a PNG and returns it.

# The picture's device: the step's PNG, or with SANDHILL_FIGURE_DEVICE
# ("pdf 3.5 2.6 300": the format, the width and height in inches and the
# dpi) a copy for a paper at that size, as the plot window's Save asks.
sandhill_device <- function(file, ...) {
    asked <- strsplit(Sys.getenv("SANDHILL_FIGURE_DEVICE"), " ", fixed = TRUE)[[1L]]
    if (length(asked) != 4L) return(grDevices::png(file, ...))
    size <- as.numeric(asked[2:4])
    switch(asked[1L],
        svg = grDevices::svg(file, width = size[1L], height = size[2L]),
        pdf = grDevices::pdf(file, width = size[1L], height = size[2L]),
        grDevices::png(file, width = round(size[1L] * size[3L]), height = round(size[2L] * size[3L]),
                       res = size[3L], type = if (capabilities("cairo")) "cairo" else getOption("bitmapType")))
}

# The sample names under the bars: their size and slant, and the margins (in
# lines) that keep them inside the picture, as RNA-seq's Read quality has them
# (Juanjose, 2026-12-07, Q879). The bottom holds the longest name as drawn,
# never less than a quarter of the picture's height nor more than half of it.
# On the right, the last names lean past the frame, which spans .4 to n + .6:
# the margin leaves them room, never less than `least` lines nor more than half
# the width.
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

# Fragment sizes: each sample's fragment lengths, scaled to its own highest count.
fragment_sizes_plot <- function(sizes, samples, file, width = 1600, height = 1200, res = 200) {
    palette <- c("#1F77B4", "#FF7F0E", "#2CA02C", "#D62728", "#9467BD",
                 "#8C564B", "#E377C2", "#7F7F7F", "#BCBD22", "#17BECF")
    known <- ifelse(is.na(samples$group) | samples$group == "", samples$sample, samples$group)
    names(known) <- samples$sample
    group_of <- function(name) if (name %in% names(known)) known[[name]] else name
    levels <- unique(c(known, setdiff(unique(sizes$sample), names(known))))
    colors <- setNames(rep_len(palette, length(levels)), levels)
    sizes <- sizes[is.finite(sizes$length) & is.finite(sizes$count) & sizes$count >= 0, ]
    drawn <- list()
    for (name in unique(sizes$sample)) {
        s <- sizes[sizes$sample == name, ]
        peak <- max(s$count)
        s <- s[s$length >= 0 & s$length <= 600, ]
        s <- s[order(s$length), ]
        if (peak > 0 && nrow(s)) drawn[[name]] <- data.frame(x = s$length, y = s$count / peak)
    }
    if (!length(drawn)) stop("there are no fragment sizes; they need paired-end reads.")
    shown <- unique(vapply(names(drawn), group_of, ""))
    temporary <- tempfile(tmpdir = dirname(file), fileext = ".png")
    on.exit(unlink(temporary), add = TRUE)
    sandhill_device(temporary, width = width, height = height, res = res,
        type = if (capabilities("cairo")) "cairo" else getOption("bitmapType"))
    tryCatch({
        par(mar = c(4.5, 5, 1.6 + ceiling(length(shown) / 5) * 1.2, 1.5), mgp = c(2.8, 0.7, 0), las = 1)
        plot(NA, xlim = c(0, 600), ylim = c(0, 1.3), xaxs = "i", yaxs = "i", axes = FALSE,
             xlab = "Fragment length (bases)", ylab = "Fragments (scaled)")
        rect(c(0, 147), 0, c(100, 294), 1.3, col = "#F1F1F1", border = NA)
        text(c(50, 220.5), 1.24, c("nucleosome-free", "one nucleosome"), cex = .8)
        axis(1, at = seq(0, 600, 100))
        axis(2, at = c(0, .5, 1), labels = c("0", "0.5", "1"))
        for (name in names(drawn)) {
            lines(drawn[[name]]$x, drawn[[name]]$y, col = colors[[group_of(name)]], lwd = 1.5)
        }
        box()
        legend(grconvertX(.5, "npc"), grconvertY(1, "npc"), legend = shown, col = colors[shown],
               lwd = 2, bty = "n", xjust = .5, yjust = 0, xpd = NA, ncol = min(length(shown), 5), cex = .8)
    }, finally = dev.off())
    if (!file.rename(temporary, file)) stop("the figure couldn't be saved.")
    invisible(file)
}

# Signal around gene starts: each sample's mean signal from 2 kb before to 2 kb after the gene start.
gene_starts_plot <- function(profile, samples, file, width = 1600, height = 1200, res = 200) {
    palette <- c("#1F77B4", "#FF7F0E", "#2CA02C", "#D62728", "#9467BD",
                 "#8C564B", "#E377C2", "#7F7F7F", "#BCBD22", "#17BECF")
    known <- ifelse(is.na(samples$group) | samples$group == "", samples$sample, samples$group)
    names(known) <- samples$sample
    group_of <- function(name) if (name %in% names(known)) known[[name]] else name
    levels <- unique(c(known, setdiff(unique(profile$sample), names(known))))
    colors <- setNames(rep_len(palette, length(levels)), levels)
    profile <- profile[is.finite(profile$offset) & is.finite(profile$signal) &
                       profile$signal >= 0 & abs(profile$offset) <= 2000, ]
    if (!nrow(profile)) stop("there is no signal around gene starts.")
    drawn <- unique(profile$sample)
    shown <- unique(vapply(drawn, group_of, ""))
    top <- max(1, profile$signal) * 1.1
    temporary <- tempfile(tmpdir = dirname(file), fileext = ".png")
    on.exit(unlink(temporary), add = TRUE)
    sandhill_device(temporary, width = width, height = height, res = res,
        type = if (capabilities("cairo")) "cairo" else getOption("bitmapType"))
    tryCatch({
        par(mar = c(4.5, 5, 1.6 + ceiling(length(shown) / 5) * 1.2, 1.5), mgp = c(2.8, 0.7, 0), las = 1)
        plot(NA, xlim = c(-2000, 2000), ylim = c(0, top), xaxs = "i", yaxs = "i", axes = FALSE,
             xlab = "Distance from the gene start", ylab = "Mean signal (reads per million)")
        axis(1, at = seq(-2000, 2000, 1000), labels = c("-2 kb", "-1 kb", "start", "1 kb", "2 kb"))
        axis(2)
        for (name in drawn) {
            s <- profile[profile$sample == name, ]
            s <- s[order(s$offset), ]
            lines(s$offset, s$signal, col = colors[[group_of(name)]], lwd = 1.5)
        }
        box()
        legend(grconvertX(.5, "npc"), grconvertY(1, "npc"), legend = shown, col = colors[shown],
               lwd = 2, bty = "n", xjust = .5, yjust = 0, xpd = NA, ncol = min(length(shown), 5), cex = .8)
    }, finally = dev.off())
    if (!file.rename(temporary, file)) stop("the figure couldn't be saved.")
    invisible(file)
}

# Usable fragments per sample: one bar per sample in millions, against ENCODE's 25 million and the 10 million warning.
usable_fragments_plot <- function(samples, file, width = NULL, height = 1200, res = 200) {
    palette <- c("#1F77B4", "#FF7F0E", "#2CA02C", "#D62728", "#9467BD",
                 "#8C564B", "#E377C2", "#7F7F7F", "#BCBD22", "#17BECF")
    group <- ifelse(is.na(samples$group) | samples$group == "", samples$sample, samples$group)
    colors <- setNames(rep_len(palette, length(unique(group))), unique(group))
    values <- samples$usable_fragments / 1e6
    has <- is.finite(values)
    if (!any(has)) stop("there are no usable fragment counts.")
    paired <- tolower(as.character(samples$paired_end)) == "true"
    label <- if (all(paired)) {
        "Usable fragments (millions)"
    } else if (!any(paired)) {
        "Usable reads (millions)"
    } else {
        "Usable reads or fragments (millions)"
    }
    cutoffs <- c(25, 10)
    cutoff_labels <- c("25 million (ENCODE)", "10 million")
    n <- nrow(samples)
    if (is.null(width)) width <- min(4800, max(1600, n * 64))
    top <- max(35, values[has]) * 1.08
    shown <- unique(group)
    temporary <- tempfile(tmpdir = dirname(file), fileext = ".png")
    on.exit(unlink(temporary), add = TRUE)
    sandhill_device(temporary, width = width, height = height, res = res,
        type = if (capabilities("cairo")) "cairo" else getOption("bitmapType"))
    tryCatch({
        par(mar = c(bottom_margin(samples$sample), 5, 1.6 + ceiling(length(shown) / 5) * 1.2,
                    right_margin(samples$sample, 5, 1.5)), mgp = c(2.8, 0.7, 0), las = 1)
        x <- seq_len(n)
        plot(NA, xlim = c(.4, n + .6), ylim = c(0, top), xaxs = "i", yaxs = "i", axes = FALSE,
             xlab = "", ylab = label)
        axis(2)
        rect(x[has] - .3, 0, x[has] + .3, values[has], col = colors[group[has]], border = NA)
        text(x, -top * .018, samples$sample, srt = name_angle, adj = c(0, 1), xpd = TRUE,
             cex = name_cex)
        abline(h = cutoffs, lty = 2, col = "grey45")
        text(n + .45, cutoffs, cutoff_labels, adj = c(1, -.5), cex = .75, col = "grey25", font = 2)
        box()
        legend(grconvertX(.5, "npc"), grconvertY(1, "npc"), legend = shown, fill = colors[shown],
               border = NA, bty = "n", xjust = .5, yjust = 0, xpd = NA, ncol = min(length(shown), 5), cex = .8)
    }, finally = dev.off())
    if (!file.rename(temporary, file)) stop("the figure couldn't be saved.")
    invisible(file)
}

# Fragments in consensus regions: each sample's FRiP as a percent, against 30% and the 20% warning.
fragments_in_regions_plot <- function(samples, file, width = NULL, height = 1200, res = 200) {
    palette <- c("#1F77B4", "#FF7F0E", "#2CA02C", "#D62728", "#9467BD",
                 "#8C564B", "#E377C2", "#7F7F7F", "#BCBD22", "#17BECF")
    group <- ifelse(is.na(samples$group) | samples$group == "", samples$sample, samples$group)
    colors <- setNames(rep_len(palette, length(unique(group))), unique(group))
    values <- samples$frip * 100
    has <- is.finite(values)
    if (!any(has)) stop("there is no FRiP; it needs two or more samples with peaks.")
    cutoffs <- c(30, 20)
    cutoff_labels <- c("30%", "20%")
    n <- nrow(samples)
    if (is.null(width)) width <- min(4800, max(1600, n * 64))
    top <- max(50, values[has]) * 1.08
    shown <- unique(group)
    temporary <- tempfile(tmpdir = dirname(file), fileext = ".png")
    on.exit(unlink(temporary), add = TRUE)
    sandhill_device(temporary, width = width, height = height, res = res,
        type = if (capabilities("cairo")) "cairo" else getOption("bitmapType"))
    tryCatch({
        par(mar = c(bottom_margin(samples$sample), 5, 1.6 + ceiling(length(shown) / 5) * 1.2,
                    right_margin(samples$sample, 5, 1.5)), mgp = c(2.8, 0.7, 0), las = 1)
        x <- seq_len(n)
        plot(NA, xlim = c(.4, n + .6), ylim = c(0, top), xaxs = "i", yaxs = "i", axes = FALSE,
             xlab = "", ylab = "Fragments in consensus regions (%)")
        axis(2)
        rect(x[has] - .3, 0, x[has] + .3, values[has], col = colors[group[has]], border = NA)
        text(x, -top * .018, samples$sample, srt = name_angle, adj = c(0, 1), xpd = TRUE,
             cex = name_cex)
        abline(h = cutoffs, lty = 2, col = "grey45")
        text(n + .45, cutoffs, cutoff_labels, adj = c(1, -.5), cex = .75, col = "grey25", font = 2)
        box()
        legend(grconvertX(.5, "npc"), grconvertY(1, "npc"), legend = shown, fill = colors[shown],
               border = NA, bty = "n", xjust = .5, yjust = 0, xpd = NA, ncol = min(length(shown), 5), cex = .8)
    }, finally = dev.off())
    if (!file.rename(temporary, file)) stop("the figure couldn't be saved.")
    invisible(file)
}

# Sandhill's own run: the folder of measurement tables, then the folder for
# the pictures. Sourcing this file only defines the functions above.
if (sys.nframe() == 0L && length(commandArgs(TRUE)) == 2L) local({
    args <- commandArgs(TRUE)
    read <- function(name) {
        read.delim(file.path(args[1], name), quote = "", check.names = FALSE,
                   na.strings = character(), colClasses = c(sample = "character"))
    }
    samples <- read.delim(file.path(args[1], "samples.tsv"), quote = "", check.names = FALSE,
                          na.strings = character(),
                          colClasses = c(sample = "character", group = "character"))
    figure <- function(label, stem, draw) {
        tryCatch(draw(file.path(args[2], paste0(stem, ".png"))),
                 error = function(e) message(label, " skipped: ", conditionMessage(e)))
    }
    figure("Fragment sizes", "fragment-sizes",
           function(file) fragment_sizes_plot(read("fragment_sizes.tsv"), samples, file))
    figure("Signal around gene starts", "gene-starts",
           function(file) gene_starts_plot(read("gene_starts.tsv"), samples, file))
    figure("Usable fragments per sample", "usable-fragments",
           function(file) usable_fragments_plot(samples, file))
    figure("Fragments in consensus regions", "fragments-in-regions",
           function(file) fragments_in_regions_plot(samples, file))
})
