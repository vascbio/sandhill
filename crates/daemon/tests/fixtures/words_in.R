# For the figures' tests: where every word of a drawn figure stands, and
# which words are not whole. Measured in the figure as R lays it out, not
# read off a picture.

# The words of the gtable `g` drawn on `device`: each one's edges in points
# from the figure's left and bottom, `cut_*`, those of the panel that cuts it
# (infinite where nothing does), and of one at an angle (`slant`) the point
# where it is held, `at` and `at_low`, and how tall its letters stand.
words_in <- function(g, device) {
  device()
  on.exit(grDevices::dev.off())
  grid::grid.newpage()
  grid::grid.draw(g)
  grid::grid.force()
  all <- grid::grid.ls(viewports = TRUE, print = FALSE)
  out <- list()
  points <- function(x, y) cbind(grid::convertX(x, "bigpts", TRUE), grid::convertY(y, "bigpts", TRUE))
  for (i in which(all$type %in% c("grobListing", "gTreeListing"))) {
    path <- paste0(all$gPath[i], if (nzchar(all$gPath[i])) "::", all$name[i])
    t <- tryCatch(grid::grid.get(grid::gPath(path), strict = TRUE), error = function(e) NULL)
    if (!inherits(t, "text") || !length(t$label)) next
    grid::upViewport(0)
    where <- sub("^ROOT(::)?", "", all$vpPath[i])
    if (nzchar(where)) grid::downViewport(where)
    cut <- c(-Inf, -Inf, Inf, Inf)
    if (grepl("panel", where) && isTRUE(grid::current.viewport()$clip)) {
      corners <- grid::deviceLoc(grid::unit(0:1, "npc"), grid::unit(0:1, "npc"))
      cut <- c(t(points(corners$x, corners$y)))
    }
    n <- length(t$label)
    along <- function(x) rep(x, length.out = n)
    at <- grid::deviceLoc(along(t$x), along(t$y))
    at <- points(at$x, at$y)
    just <- grid::valid.just(t$just)
    hjust <- along(if (is.null(t$hjust)) just[1L] else t$hjust)
    vjust <- along(if (is.null(t$vjust)) just[2L] else t$vjust)
    for (j in which(nzchar(as.character(t$label)) & !is.na(t$label))) {
      font <- t$gp
      font$fontsize <- along(t$gp$fontsize)[j]
      font$col <- NULL
      one <- grid::textGrob(t$label[j], gp = font)
      w <- grid::convertWidth(grid::grobWidth(one), "bigpts", TRUE)
      h <- grid::convertHeight(grid::grobHeight(one), "bigpts", TRUE)
      up <- abs(along(t$rot)[j] - 90) < 1
      left <- at[j, 1L] - if (up) (1 - vjust[j]) * h else hjust[j] * w
      low <- at[j, 2L] - if (up) hjust[j] * w else vjust[j] * h
      kind <- if (grepl("panel", where)) "number" else if (grepl("ylab", where)) "y name" else if (grepl("caption", where)) "caption" else "word"
      out[[length(out) + 1L]] <- data.frame(kind = kind, word = gsub("\n", " ", as.character(t$label[j])), left = left, low = low,
                                            right = left + if (up) h else w, high = low + if (up) w else h,
                                            slant = along(t$rot)[j] %% 90 != 0, at = at[j, 1L], at_low = at[j, 2L], tall = h, cut_left = cut[1L], cut_low = cut[2L], cut_right = cut[3L], cut_high = cut[4L])
    }
  }
  do.call(rbind, out)
}

# The brackets' lines in it, as `words_in` gives the words.
brackets_in <- function(g, device) {
  device()
  on.exit(grDevices::dev.off())
  grid::grid.newpage()
  grid::grid.draw(g)
  grid::grid.force()
  all <- grid::grid.ls(viewports = TRUE, print = FALSE)
  out <- list()
  for (i in which(all$type == "grobListing" & grepl("panel", all$vpPath))) {
    path <- paste0(all$gPath[i], if (nzchar(all$gPath[i])) "::", all$name[i])
    t <- tryCatch(grid::grid.get(grid::gPath(path), strict = TRUE), error = function(e) NULL)
    if (!inherits(t, "segments")) next
    grid::upViewport(0)
    grid::downViewport(sub("^ROOT(::)?", "", all$vpPath[i]))
    from <- grid::deviceLoc(t$x0, t$y0)
    to <- grid::deviceLoc(t$x1, t$y1)
    x <- cbind(grid::convertX(from$x, "bigpts", TRUE), grid::convertX(to$x, "bigpts", TRUE))
    y <- cbind(grid::convertY(from$y, "bigpts", TRUE), grid::convertY(to$y, "bigpts", TRUE))
    out[[length(out) + 1L]] <- data.frame(left = pmin(x[, 1L], x[, 2L]), low = pmin(y[, 1L], y[, 2L]), right = pmax(x[, 1L], x[, 2L]),
                                          high = pmax(y[, 1L], y[, 2L]))
  }
  do.call(rbind, out)
}

# What is wrong with them in a figure of `width` by `height` inches.
not_whole <- function(w, width, height) {
  near <- 0.3
  outside <- w$left < -near | w$low < -near | w$right > width * 72 + near | w$high > height * 72 + near
  cut <- w$left < w$cut_left - near | w$low < w$cut_low - near | w$right > w$cut_right + near | w$high > w$cut_high + near
  two <- utils::combn(nrow(w), 2L)
  a <- w[two[1L, ], ]
  b <- w[two[2L, ], ]
  over <- a$left < b$right - near & b$left < a$right - near & a$low < b$high - near & b$low < a$high - near
  c(sprintf("%s “%s” is out of the figure", w$kind, w$word)[outside], sprintf("%s “%s” is cut", w$kind, w$word)[cut],
    sprintf("%s “%s” lies over %s “%s”", a$kind, a$word, b$kind, b$word)[over])
}
