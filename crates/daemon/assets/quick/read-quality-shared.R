# The picture's device: the step's PNG, or with SANDHILL_FIGURE_DEVICE
# ("pdf 3.5 2.6 300": the format, the width and height in inches and the
# dpi) a copy for a paper at that size, as the plot window's Save asks.
# Where `words`, the names in the picture, have letters that the device's own
# font may lack (Chinese), they are drawn in a font of the computer that has
# them; plain English is drawn as it always was. Gives the letters that no
# font has, which the file SANDHILL_FIGURE_NOTES names is told of.
sandhill_device <- function(file, words, ...) {
    font <- sandhill_font$font_for(words)
    own <- if (nzchar(font$family)) list(family = font$family)
    open <- function(device, ...) do.call(device, c(list(file, ...), own))
    asked <- strsplit(Sys.getenv("SANDHILL_FIGURE_DEVICE"), " ", fixed = TRUE)[[1L]]
    if (length(asked) != 4L) {
        open(grDevices::png, ...)
    } else {
        size <- as.numeric(asked[2:4])
        switch(asked[1L],
            svg = open(grDevices::svg, width = size[1L], height = size[2L]),
            pdf = open(if (capabilities("cairo")) grDevices::cairo_pdf else grDevices::pdf, width = size[1L], height = size[2L]),
            open(grDevices::png, width = round(size[1L] * size[3L]), height = round(size[2L] * size[3L]),
                 res = size[3L], type = if (capabilities("cairo")) "cairo" else getOption("bitmapType")))
    }
    if (length(font$lacks)) {
        said <- sandhill_font$missing(font$lacks)
        message(said)
        notes <- Sys.getenv("SANDHILL_FIGURE_NOTES")
        if (nzchar(notes)) writeLines(enc2utf8(said), notes, useBytes = TRUE)
    }
    invisible(font$lacks)
}

# In the picture's last line, what its empty boxes are, if it has any.
sandhill_boxes <- function(lacks) {
    said <- sandhill_font$said(lacks)
    if (is.null(said)) return(invisible())
    cex <- .6 * min(1, .97 * par("din")[1L] / strwidth(said, "inches", cex = .6))
    mtext(said, side = 1, line = par("mar")[1L] - .95, at = grconvertX(.01, "ndc", "user"), adj = 0, cex = cex, las = 0)
}
