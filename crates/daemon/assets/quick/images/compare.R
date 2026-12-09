# Compare the samples, with their fields shown in the SuperPlots.
sandhill_image_compare <- function(s, theme, palette, draw = NULL) {
  # Each figure as a PNG at 300 dots per inch and a PDF, drawn by `draw`
  # when given (Sandhill's, which writes no text in bold) or by ggsave.
  save_figure <- function(path, plot, width, height) {
    for (ext in c("png", "pdf")) {
      file <- paste0(path, ".", ext)
      if (is.null(draw)) {
        ggplot2::ggsave(file, plot, width = width, height = height, dpi = 300, bg = "white")
        next
      }
      was <- grDevices::dev.cur()
      if (ext == "pdf") {
        (if (capabilities("cairo")) grDevices::cairo_pdf else grDevices::pdf)(file, width = width, height = height, bg = "white")
      } else {
        grDevices::png(file, width = round(width * 300), height = round(height * 300), res = 300, bg = "white",
                       type = if (capabilities("cairo")) "cairo" else getOption("bitmapType"))
      }
      device <- grDevices::dev.cur()
      tryCatch(draw(plot), finally = {
        grDevices::dev.off(device)
        if (was > 1L) grDevices::dev.set(was)
      })
    }
  }
  read_fields <- function(path) read.csv(path, check.names = FALSE,
                     colClasses = c(field = "character", sample = "character"))
  fields <- if (!is.null(s$fields)) read_fields(s$fields) else NULL
  areas <- if (!is.null(s$area_fields)) read_fields(s$area_fields) else NULL

  columns <- c("field","sample","measure","value","numerator","denominator","cells","region_name")
  object_fields <- if (!is.null(s$object_fields)) read_fields(s$object_fields) else NULL
  objects <- if (!is.null(s$objects)) read_fields(s$objects) else NULL
  fields <- do.call(rbind, lapply(Filter(Negate(is.null), list(fields, areas, object_fields)), function(tab) {
    if (!"region_name" %in% names(tab)) tab$region_name <- rep("", nrow(tab))
    tab$region_name[is.na(tab$region_name)] <- ""
    tab[columns]
  }))
  vessels <- if (!is.null(s$vessels)) read_fields(s$vessels) else NULL
  if (!is.null(vessels)) {
    vessels$region_name[is.na(vessels$region_name)] <- ""
    if ("counted" %in% names(vessels)) vessels <- vessels[toupper(as.character(vessels$counted)) == "TRUE", , drop = FALSE]
  }
  cells <- if (!is.null(s$cells)) read.csv(s$cells, check.names = FALSE,
                    colClasses = c(field = "character", sample = "character", excluded = "character")) else
                    data.frame(field = character(), sample = character(), excluded = character(), role = character())
  design <- do.call(rbind, lapply(s$samples, as.data.frame, stringsAsFactors = FALSE))
  fields <- merge(fields, design, by = "sample", sort = FALSE)
  cells <- cells[(is.na(cells$excluded) | cells$excluded == "") & cells$role == "sample", , drop = FALSE]
  specs <- c(s$area_measures, s$object_measures)
  area_spec <- if (length(specs)) stats::setNames(specs, vapply(specs, function(row) row$id, character(1))) else list()
  if (!"region_name" %in% names(cells)) cells$region_name <- rep("", nrow(cells))
  cells$region_name[is.na(cells$region_name)] <- ""
  groups_whole <- unique(design$group)
  measured <- character()
  figures <- list()
  tested <- list()
  samples <- list()
  notes <- character()
  format_number <- function(x) if (is.finite(x)) format(signif(x, 3), trim = TRUE) else "NA"
  is_share <- function(id) grepl("^positive_[0-9]+$", id) || identical(id, "double_positive") ||
    grepl("^(area_fraction|vessels_covered|ring_coverage)_", id)
  warn <- function(text) notes <<- unique(c(notes, text))
  levels_n <- function(v, group) table(factor(group[is.finite(v)], levels = ordered_groups))
  labels <- function(counts) stats::setNames(paste0(names(counts), "\nn = ", counts), names(counts))
  config <- s$comparison
  adjust <- is.null(config$adjustment) || identical(config$adjustment, "holm")
  min_fields <- if (is.null(config$min_fields)) 2L else config$min_fields
  min_cells <- if (is.null(config$min_cells)) 100L else config$min_cells
  for (sample in unlist(s$no_fields)) warn(paste(sample, "has no usable fields and no sample value."))
  set.seed(469)
  requested <- if (is.null(s$measures)) unique(fields$measure) else unlist(s$measures)
  scopes <- c(list(list()), lapply(config$region_pairs, function(pair) list(pair=unlist(pair))),
              lapply(config$within_regions, function(region) list(region=region)))
  for (scope_index in seq_along(scopes)) for (id in requested) {
    scope <- scopes[[scope_index]]
    mode_test <- config$test
    ordered_groups <- groups_whole
    f <- fields[fields$measure == id, , drop = FALSE]
    label <- s$labels[[id]]
    if (is.null(label)) label <- id
    key <- id
    if (length(scope$pair)) {
      a <- scope$pair[1L]; b <- scope$pair[2L]
      f <- f[f$region_name %in% c(a,b) & is.finite(f$value), , drop=FALSE]
      complete <- intersect(f$sample[f$region_name == a], f$sample[f$region_name == b])
      f <- f[f$sample %in% complete, , drop=FALSE]
      f$pair <- f$sample
      f$group <- f$region_name
      ordered_groups <- c(a,b)
      mode_test <- "paired"
      label <- paste(label, "·", a, "and", b, "within samples")
    } else if (!is.null(scope$region)) {
      f <- f[f$region_name == scope$region, , drop=FALSE]
      if (!all(ordered_groups %in% f$group[is.finite(f$value)])) {
        if (nrow(f)) warn(paste(label, "has no measured value for", scope$region, "in every group."))
        next
      }
      label <- paste(label, "·", scope$region)
    } else {
      f <- f[f$region_name == "", , drop=FALSE]
    }
    if (!nrow(f)) next
    if (scope_index > 1L) key <- paste0("region_", scope_index, "_", id)
    share <- is_share(id)
    area_config <- area_spec[[id]]
    brightness <- grepl("^brightness_", id)
    column <- if (brightness) sub("^brightness_", "mean_", id) else
      switch(id, cell_area = "area_um2", cell_roundness = "roundness", NULL)
    pooled <- do.call(rbind, lapply(split(f, interaction(f$sample, f$region_name, drop=TRUE)), function(rows) {
      sub <- cells[cells$sample == rows$sample[1L] & cells$region_name == rows$region_name[1L], , drop = FALSE]
      if (brightness) {
        is_positive <- sub[[sub("^brightness_", "positive_", id)]]
        sub <- sub[which(is_positive == 1), , drop = FALSE]
      }
      if (!is.null(column) && !brightness) sub <- sub[sub$edge == 0, , drop = FALSE]
      value <- if (identical(area_config$pooling, "sum")) {
        sum(rows$numerator, na.rm = TRUE)
      } else if (identical(area_config$pooling, "median_vessel")) {
        use <- vessels$sample == rows$sample[1L] & vessels$channel == area_config$channel &
          vessels$region_name == rows$region_name[1L]
        if (area_config$vessel_column != "ring_fraction" && "edges" %in% names(vessels))
          use <- use & (is.na(vessels$edges) | vessels$edges == "")
        v <- vessels[use, area_config$vessel_column]
        if (any(is.finite(v))) stats::median(v, na.rm = TRUE) else NA_real_
      } else if (identical(area_config$pooling, "median_object")) {
        values <- objects$value[objects$sample == rows$sample[1L] & objects$measure == id]
        if (length(values)) stats::median(values) else NA_real_
      } else if (identical(id, "cell_count")) sum(rows$cells) else if (!is.null(column)) {
        v <- sub[[column]]
        if (is.null(v) || !any(is.finite(v))) NA_real_ else median(v, na.rm = TRUE)
      } else if (sum(rows$denominator, na.rm = TRUE) > 0) {
        sum(rows$numerator, na.rm = TRUE) / sum(rows$denominator, na.rm = TRUE)
      } else NA_real_
      usable_fields <- sum(is.finite(rows$value))
      if (usable_fields < min_fields) warn(sprintf("%s has fewer than %.0f usable fields for %s.",
                                                   rows$sample[1L], min_fields, label))
      denominator <- sum(rows$denominator, na.rm = TRUE)
      measured_cells <- if (share) denominator else
        if (!is.null(column)) sum(is.finite(sub[[column]])) else sum(rows$cells)
      if (is.null(area_config) && measured_cells < min_cells) warn(sprintf("%s has fewer than %.0f cells for %s.",
                                                   rows$sample[1L], min_cells, label))
      data.frame(sample = rows$sample[1L], group = rows$group[1L], measure = key, value = value, region = rows$region_name[1L],
                 fields = nrow(rows), cells = sum(rows$cells), denominator = denominator,
                 pair = rows$pair[1L], second = rows$second[1L])
    }))
    if (is.null(pooled)) next
    samples[[key]] <- pooled
    valid <- pooled[is.finite(pooled$value), , drop = FALSE]
    n <- levels_n(pooled$value, pooled$group)
    valid$group <- factor(valid$group, levels = ordered_groups)
    group_means <- vapply(split(valid$value, valid$group), mean, numeric(1))
    used <- n[n > 0L]
    means_text <- function() paste(vapply(names(used), function(g) {
      value <- group_means[[g]]
      mean_text <- if (share) paste0(format_number(100 * value), "%") else format_number(value)
      cells_text <- if (is.null(area_config)) paste0(", ", sum(valid$cells[valid$group == g]), " cells") else ""
      sprintf("%s mean %s (n = %d samples, %d fields%s)", g,
              mean_text, used[[g]], sum(valid$fields[valid$group == g]), cells_text)
    }, character(1)), collapse = "; ")
    conclusion <- function(test, p = NA_real_, effect = NA_real_, low = NA_real_, high = NA_real_, pair = "") {
      data.frame(measure = key, source_measure=id, label = label, test = test, comparison = pair, p_value = p,
                 difference = effect, ci_low = low, ci_high = high, group_means = means_text())
    }
    try_result <- function(expr) tryCatch(expr, error = function(e) {
      warn(paste0(label, ": ", conditionMessage(e)))
      conclusion("No test")
    })
    test <- mode_test
    if (length(n) < 2L || any(n < 2L)) {
      if (length(n) > 1L) warn(paste(label, "needs at least two samples with values in every group."))
      result <- conclusion("No test")
    } else {
      if (any(n == 2L)) warn(paste(label, "has a group with only two samples. Only a large difference may show."))
      if (test %in% c("paired", "rank_sum") || (test == "automatic" && length(n) == 2L)) {
        result <- try_result({
          g <- names(n)
          x <- valid$value[valid$group == g[1L]]
          y <- valid$value[valid$group == g[2L]]
          pair <- paste(g[2L], "minus", g[1L])
          if (test == "paired" || (test == "rank_sum" && any(nzchar(valid$pair)))) {
            a <- valid$pair[valid$group == g[1L]]
            b <- valid$pair[valid$group == g[2L]]
            if (any(!nzchar(c(a,b))) || anyDuplicated(a) || anyDuplicated(b) || !setequal(a,b))
              stop("Each retained sample needs exactly one partner in the other group.")
            if (test == "rank_sum") {
              t <- suppressWarnings(stats::wilcox.test(y[match(a,b)], x, paired = TRUE, conf.int = TRUE))
              conclusion("Wilcoxon signed-rank", t$p.value, t$estimate, t$conf.int[1], t$conf.int[2], pair)
            } else {
              t <- stats::t.test(y[match(a,b)], x, paired = TRUE)
              conclusion("Paired t-test", t$p.value, mean(y)-mean(x), t$conf.int[1], t$conf.int[2], pair)
            }
          } else if (test == "rank_sum") {
            if (length(x) == 3L && length(y) == 3L)
              warn("With three samples against three, the smallest two-sided Mann–Whitney p-value is 0.1.")
            t <- suppressWarnings(stats::wilcox.test(y, x, conf.int = TRUE, exact = NULL))
            conclusion("Mann–Whitney", t$p.value, t$estimate, t$conf.int[1], t$conf.int[2], pair)
          } else {
            t <- stats::t.test(y, x)
            conclusion("Welch's t-test", t$p.value, mean(y)-mean(x), t$conf.int[1], t$conf.int[2], pair)
          }
        })
      } else {
        result <- try_result({
          if (!requireNamespace("emmeans", quietly = TRUE)) stop("Install emmeans for these comparisons.")
          if (test == "mixed_model") {
            if (!requireNamespace("lme4", quietly = TRUE)) stop("Install lme4 for the mixed model.")
            f$group <- factor(f$group, levels = ordered_groups)
            f <- f[is.finite(f$value), , drop = FALSE]
            fit <- lme4::lmer(value ~ group + (1|sample), data = f, REML = FALSE)
            null <- lme4::lmer(value ~ 1 + (1|sample), data = f, REML = FALSE)
            main <- conclusion("Mixed model, likelihood ratio", anova(null, fit)[2L, "Pr(>Chisq)"])
            em <- emmeans::emmeans(fit, ~group, lmer.df = "asymptotic")
          } else {
            model <- switch(test, two_way = value ~ group*second,
                            blocked = value ~ factor(pair) + group, value ~ group)
            if (test == "blocked" && any(table(valid$pair, valid$group) != 1L))
              stop("This measure needs a value in every group of each matched experiment.")
            fit <- stats::aov(model, data = valid)
            a <- summary(fit)[[1L]]
            label_test <- switch(test, two_way = "Two-way ANOVA",
                                  blocked = "Blocked ANOVA", "One-way ANOVA")
            main <- conclusion(label_test, a[if (test == "blocked") 2L else 1L, "Pr(>F)"])
            if (test == "two_way") {
              main$comparison <- "group"
              main <- rbind(main, conclusion(label_test, a[2L, "Pr(>F)"], pair = "second factor"),
                            conclusion(label_test, a[3L, "Pr(>F)"], pair = "interaction"))
            }
            em <- emmeans::emmeans(fit, ~group)
          }
          if (length(config$pairs) && test != "blocked") {
            contrast <- emmeans::contrast(em, "revpairwise", adjust = "tukey")
            keep <- unlist(lapply(config$pairs, function(pair)
              c(paste(pair[[2L]], pair[[1L]], sep = " - "), paste(pair[[1L]], pair[[2L]], sep = " - "))))
            label_method <- "Tukey"
          } else {
            reference <- if (is.null(config$reference)) ordered_groups[1L] else config$reference
            contrast <- emmeans::contrast(em, "trt.vs.ctrl", ref = match(reference, levels(valid$group)), adjust = "mvt")
            keep <- NULL
            label_method <- "Dunnett"
          }
          summary <- as.data.frame(summary(contrast, infer = c(TRUE, TRUE)))
          if (!is.null(keep)) summary <- summary[summary$contrast %in% keep, , drop = FALSE]
          low <- if ("lower.CL" %in% names(summary)) summary$lower.CL else summary$asymp.LCL
          high <- if ("upper.CL" %in% names(summary)) summary$upper.CL else summary$asymp.UCL
          for (i in seq_len(nrow(summary))) {
            main <- rbind(main, conclusion(label_method, summary$p.value[i], summary$estimate[i],
                                           low[i], high[i], summary$contrast[i]))
          }
          main
        })
      }
    }
    tested[[key]] <- result
    if (!nrow(valid)) next
    measured <- c(measured, key)
    stem <- paste0(s$prefix, "-", key)
    f$group <- factor(f$group, levels = ordered_groups)
    f <- f[is.finite(f$value), , drop = FALSE]
    # One hue per group, with sample-specific luminance for both kinds of dot.
    colors <- palette(valid$group)
    sample_colors <- stats::setNames(character(nrow(valid)), valid$sample)
    for (g in names(used)) {
      ids <- valid$sample[valid$group == g]
      rgb <- grDevices::col2rgb(colors[[g]])/255
      shade <- if (length(ids) > 1L) seq(0, .55, length.out = length(ids)) else 0
      sample_colors[ids] <- vapply(shade, function(weight) do.call(grDevices::rgb,
        as.list(as.numeric((1-weight)*rgb + weight))), character(1))
    }
    f <- f[f$sample %in% valid$sample, , drop = FALSE]
    valid$at <- as.numeric(valid$group)
    f$at <- as.numeric(f$group)
    positions <- stats::setNames(rep(0, nrow(valid)), valid$sample)
    for (g in names(used)) {
      selected <- valid$sample[valid$group == g]
      if (length(selected) > 1L) positions[selected] <- seq(-.18, .18, length.out = length(selected))
    }
    valid$at <- valid$at + positions[valid$sample]
    f$at <- f$at + positions[f$sample]
    means <- do.call(rbind, lapply(split(valid, valid$group, drop = TRUE), function(r) {
      m <- mean(r$value)
      sd <- if (nrow(r) > 1L) stats::sd(r$value) else 0
      data.frame(at = as.numeric(r$group[1L]), mean = m, ymin = m-sd, ymax = m+sd)
    }))
    p <- ggplot2::ggplot()
    if (test %in% c("paired", "blocked") && nrow(valid)) {
      blocks <- unique(valid$pair)
      shades <- grDevices::hcl.colors(length(blocks), "Dark 3")
      sample_colors[valid$sample] <- shades[match(valid$pair, blocks)]
      p <- p + ggplot2::geom_line(data = valid, ggplot2::aes(x = at, y = value, group = pair),
                                 linewidth = .25, colour = "grey62")
    }
    p <- p +
      ggplot2::geom_point(data = f, ggplot2::aes(x = at, y = value, colour = sample),
                           alpha = .4, size = 1.5, position = ggplot2::position_jitter(width = .023, height = 0, seed = 469)) +
      ggplot2::geom_errorbar(data = means, ggplot2::aes(x = at, ymin = ymin, ymax = ymax), width = .08, colour = "grey35") +
      ggplot2::geom_crossbar(data = means, ggplot2::aes(x = at, y = mean, ymin = mean, ymax = mean), width = .53) +
      ggplot2::geom_point(data = valid, ggplot2::aes(x = at, y = value, fill = sample), shape = 21, size = 3.3) +
      ggplot2::scale_colour_manual(values = sample_colors) + ggplot2::scale_fill_manual(values = sample_colors) +
      ggplot2::scale_x_continuous(breaks = seq_along(n), labels = labels(n)) +
      ggplot2::labs(x = NULL, y = label) + theme(legend = "none")
    if (is.finite(result$p_value[1L])) {
      span <- range(c(f$value, valid$value, means$ymax))
      y <- span[2L] + max(.08*diff(span), .01)
      p <- p + ggplot2::annotate("segment", x = 1, xend = length(n), y = y, yend = y) +
        ggplot2::annotate("text", x = (length(n)+1)/2, y = y, label = paste("p =", format_number(result$p_value[1L])), vjust = -.4)
    }
    save_figure(file.path(s$plots, stem), p, max(5, length(n)*1.4), 4)
    figures[[length(figures)+1L]] <- list(file = paste0(stem, ".png"), label = label)
  }
  if (!length(samples)) stop("No sample fields have measures.")
  positive_figures <- list()
  save_plot <- function(stem, label, plot) {
    save_figure(file.path(s$positive_plots, stem), plot, 5, 4)
    positive_figures[[length(positive_figures) + 1L]] <<- list(file = paste0(stem, ".png"), label = label)
  }
  signed_log <- function(x) sign(x) * log1p(abs(x))
  thresholds <- stats::setNames(lapply(s$thresholds, `[[`, "value"),
                                vapply(s$thresholds, function(t) as.character(t$channel), character(1)))
  for (marker in s$histograms) {
    data <- marker$histogram
    limit <- thresholds[[as.character(marker$channel)]]
    if (!length(data$counts) || is.null(limit)) next
    edges <- unlist(data$edges)
    bins <- data.frame(left = head(edges, -1L), right = tail(edges, -1L), count = unlist(data$counts))
    p <- ggplot2::ggplot(bins) +
      ggplot2::geom_rect(ggplot2::aes(xmin = left, xmax = right, ymin = 0, ymax = count), fill = "grey65") +
      ggplot2::geom_vline(xintercept = signed_log(limit), linetype = "dashed", colour = "grey30") +
      ggplot2::labs(x = paste(marker$label, "brightness (signed log)"), y = "Cells") + theme()
    save_plot(paste0(s$prefix, "-threshold-", marker$channel), paste(marker$label, "threshold"), p)
  }
  if (length(s$scatter)) {
    ch <- unlist(s$double_positive$channels)
    labels_q <- stats::setNames(vapply(s$marker_labels, `[[`, character(1), "marker"),
                          vapply(s$marker_labels, function(t) as.character(t$channel), character(1)))
    points <- do.call(rbind, lapply(s$scatter, unlist))
    points <- data.frame(x = points[,1L], y = points[,2L])
    p <- ggplot2::ggplot(points, ggplot2::aes(x, y)) + ggplot2::geom_point(alpha = .25, size = 1.2) +
      ggplot2::geom_vline(xintercept = signed_log(thresholds[[as.character(ch[1L])]]), linetype = "dashed") +
      ggplot2::geom_hline(yintercept = signed_log(thresholds[[as.character(ch[2L])]]), linetype = "dashed") +
      ggplot2::labs(x = paste(labels_q[[as.character(ch[1L])]], "brightness (signed log)"),
                    y = paste(labels_q[[as.character(ch[2L])]], "brightness (signed log)")) + theme()
    save_plot(paste0(s$prefix,"-quadrants"), "Double-positive cells", p)
  }
  area_figures <- list()
  save_area <- function(plot, stem, label) {
    save_figure(file.path(s$area_plots, stem), plot, 5, 4)
    area_figures[[length(area_figures)+1L]] <<- list(file = paste0(stem, ".png"), label = label)
  }
  for (marker in s$area_histograms) {
    limit <- Filter(function(line) line$channel == marker$channel, s$area_thresholds)
    if (!length(marker$histogram$counts) || !length(limit)) next
    edges <- unlist(marker$histogram$edges)
    bins <- data.frame(left = head(edges, -1L), right = tail(edges, -1L),
                       count = unlist(marker$histogram$counts))
    plot <- ggplot2::ggplot(bins) +
      ggplot2::geom_rect(ggplot2::aes(xmin = left, xmax = right, ymin = 0, ymax = count), fill = "grey65") +
      ggplot2::geom_vline(xintercept = signed_log(limit[[1L]]$value), linetype = "dashed", colour = "grey30") +
      ggplot2::labs(x = paste(marker$label, "pixel intensity (signed log)"), y = "Sampled tissue pixels") + theme()
    save_area(plot, paste0(s$prefix, "-area-threshold-", marker$channel), paste(marker$label, "area threshold"))
  }
  if (!is.null(vessels)) {
    vessels <- vessels[vessels$region_name == "", , drop=FALSE]
    if ("edges" %in% names(vessels)) vessels <- vessels[is.na(vessels$edges) | vessels$edges == "", , drop=FALSE]
  }
  if (!is.null(vessels) && nrow(vessels)) for (channel in unique(vessels$channel)) {
    rows <- merge(vessels[vessels$channel == channel, ], design, by = "sample", sort = FALSE)
    if (!nrow(rows)) next
    medians <- aggregate(area_um2 ~ sample + group, rows, median)
    rows$group <- factor(rows$group, levels = ordered_groups)
    medians$group <- factor(medians$group, levels = ordered_groups)
    label <- s$labels[[paste0("vessel_size_", channel)]]
    plot <- ggplot2::ggplot(rows, ggplot2::aes(group, area_um2)) +
      ggplot2::geom_jitter(alpha = .22, width = .18, height = 0, size = 1.2) +
      ggplot2::geom_point(data = medians, ggplot2::aes(fill = group), shape = 21, size = 3) +
      ggplot2::scale_fill_manual(values = palette(rows$group)) +
      ggplot2::labs(x = NULL, y = label) + theme(legend = "none")
    save_area(plot, paste0(s$prefix, "-vessel-sizes-", channel), label)
  }
  sample_table <- do.call(rbind, samples)
  tests <- do.call(rbind, tested)
  tests$p_holm <- if (adjust) ave(tests$p_value, interaction(tests$test, tests$comparison, drop = TRUE),
                                   FUN = function(p) stats::p.adjust(p, method = "holm")) else NA_real_
  tests$sentence <- vapply(seq_len(nrow(tests)), function(i) {
    r <- tests[i,]
    share <- is_share(r$source_measure)
    scale <- if (share) 100 else 1
    unit <- if (share) " percentage points" else ""
    effect <- if (is.finite(r$difference)) sprintf(" Difference %s%s (95%% CI %s to %s).",
      format_number(scale * r$difference), unit,
      format_number(scale * r$ci_low), format_number(scale * r$ci_high)) else ""
    probability <- if (!is.finite(r$p_value)) "." else if (adjust) sprintf(
      " p = %s (Holm across measures %s).", format_number(r$p_value), format_number(r$p_holm)) else
      sprintf(" p = %s.", format_number(r$p_value))
    contrast <- if (nzchar(r$comparison)) paste0(" for ", r$comparison) else ""
    paste0(r$label, ": ", r$group_means, ". ", r$test, contrast, probability, effect)
  }, character(1))
  tests$acquisition_warning <- vapply(tests$source_measure, function(id) {
    warning <- s$acquisition[[id]]
    if (is.null(warning)) "" else warning
  }, character(1))
  marked <- nzchar(tests$acquisition_warning)
  tests$sentence[marked] <- paste(tests$sentence[marked], tests$acquisition_warning[marked])
  write.csv(sample_table, file.path(s$output,"samples.csv"), row.names = FALSE, na = "")
  write.csv(tests, file.path(s$output,"comparisons.csv"), row.names = FALSE, na = "")
  dir.create(file.path(s$output,"prism"))
  for (id in names(samples)) {
    rows <- samples[[id]]
    groups <- split(rows$value, factor(rows$group, levels = unique(rows$group)))
    height <- max(lengths(groups))
    for (g in names(groups)) length(groups[[g]]) <- height
    write.csv(as.data.frame(groups, optional = TRUE), file.path(s$output, "prism", paste0(id, ".csv")),
              row.names = FALSE, na = "")
  }
  versions <- sapply(c("ggplot2", "ggsci", "PubOmixR", "emmeans", "multcomp", "lme4"), function(pkg)
    if (requireNamespace(pkg, quietly = TRUE)) as.character(utils::packageVersion(pkg)) else "absent")
  list(figures = I(figures), positive_figures = I(positive_figures), area_figures = I(area_figures), warnings = I(notes), tests = tests,
       versions = as.list(c(R = as.character(getRversion()), versions)), measures = I(measured))
}
