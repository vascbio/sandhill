# Compare the samples, with their fields shown in the SuperPlots.
sandhill_image_compare <- function(s, theme, palette, draw = NULL) {
  `%||%` <- function(a, b) if (is.null(a) || length(a) == 0L) b else a
  # The letters in the figures that no font of this computer has.
  lacks <- character()
  # Each figure as a PNG at 300 dots per inch and a PDF, drawn by `draw`
  # when given (Sandhill's, which writes no text in bold) or by ggsave. One
  # with letters that the device's own font lacks takes a font that has them.
  save_figure <- function(path, plot, width, height) {
    found <- sandhill_font$font_of(plot)
    lacks <<- c(lacks, found$lacks)
    own <- if (nzchar(found$family)) list(family = found$family)
    if (length(own)) plot <- plot + ggplot2::theme(text = ggplot2::element_text(family = found$family))
    for (ext in c("png", "pdf")) {
      file <- paste0(path, ".", ext)
      if (is.null(draw)) {
        ggplot2::ggsave(file, plot, width = width, height = height, dpi = 300, bg = "white")
        next
      }
      was <- grDevices::dev.cur()
      if (ext == "pdf") {
        do.call(if (capabilities("cairo")) grDevices::cairo_pdf else grDevices::pdf,
                c(list(file, width = width, height = height, bg = "white"), own))
      } else {
        do.call(grDevices::png, c(list(file, width = round(width * 300), height = round(height * 300), res = 300, bg = "white",
                                       type = if (capabilities("cairo")) "cairo" else getOption("bitmapType")), own))
      }
      device <- grDevices::dev.cur()
      # Or R takes the height of a letter from the figure before, now and then.
      sandhill_font$forget()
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
  engine_figures <- list()
  tested <- list()
  samples <- list()
  notes <- character()
  # R's own words for a test that can't be worked out, by its note.
  r_words <- list()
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
    conclusion <- function(test, p = NA_real_, effect = NA_real_, low = NA_real_, high = NA_real_, pair = "", overall = "") {
      data.frame(measure = key, source_measure=id, label = label, test = test, comparison = pair, p_value = p,
                 difference = effect, ci_low = low, ci_high = high, group_means = means_text(), overall = overall)
    }
    # The overall test in words for the page: "F(2, 9) = 28.0, p = 0.0001".
    overall_words <- function(o) {
      if (!is.finite(o$statistic)) return("")
      stat <- if (grepl("Kruskal", o$test)) "H" else if (grepl("Friedman", o$test)) "\u03c7\u00b2" else "F"
      num <- function(x) if (abs(x - round(x)) < 1e-9) format(round(x)) else format(round(x, 1), nsmall = 1)
      df <- if (is.finite(o$df2)) paste0(num(o$df1), ", ", num(o$df2)) else num(o$df1)
      paste0(stat, "(", df, ") = ", format(round(o$statistic, 1), nsmall = 1), ", ", sandhill_compare$pword(o$p))
    }
    try_result <- function(expr) tryCatch(expr, error = function(e) {
      warn(paste0(label, ": ", conditionMessage(e)))
      conclusion("No test")
    })
    # The tests and the figure are the engine's (stats.R; phase 2 of
    # docs/design/stats-graphs-plan.md): the same tests as
    # Explore a Table and the RT-qPCR Guide, by default a bracket for each comparison,
    # the project's colours and the mean's 95% interval.
    test <- mode_test
    k <- length(n)
    paired_rows <- test %in% c("paired", "blocked") || (test == "rank_sum" && any(nzchar(valid$pair)))
    reference <- if (is.null(config$reference) || !config$reference %in% ordered_groups) ordered_groups[1L] else config$reference
    every <- identical(config$compare, "every pair") || (length(config$pairs) && length(config$pairs) >= k * (k - 1L) / 2L)
    chosen <- identical(config$compare, "pairs") && length(config$pairs)
    # Change…'s choices (phase 2): a test from Explore's list, the chosen
    # pairs' adjustment, differences or ratios; none: the design's own.
    ratios <- identical(config$compare_as, "ratios")
    engine_design <- list(groups = ordered_groups, control = reference,
                   compare = if (every) "every pair" else if (chosen || length(config$pairs)) "pairs" else "control",
                   pairs = config$pairs, one_row_is = if (paired_rows) "experiment" else "sample",
                   correction = config$correction, compare_as = if (ratios) "ratios" else "differences",
                   test = if (!is.null(config$engine_test) && !test %in% c("mixed_model", "two_way")) config$engine_test else switch(test,
                     rank_sum = if (k == 2L) (if (paired_rows) "wilcoxon" else "mann_whitney") else if (paired_rows) "friedman" else "kruskal",
                     mixed_model = "mixed", NULL))
    # Rank tests' estimates are mean ranks, never shares.
    share_scale <- if (share && !ratios && !identical(engine_design$test, "friedman") && !identical(engine_design$test, "kruskal")) 100 else 1
    engine_sentence <- function(cmp) {
      if (!nrow(cmp)) return(character())
      said <- cmp
      for (col in c("estimate", "ci_low", "ci_high")) said[[col]] <- said[[col]] * share_scale
      sandhill_compare$sentences(said, list(unit = if (share_scale == 100) "percentage points" else ""), ratios)
    }
    if (length(n) < 2L || any(n < 2L)) {
      if (length(n) > 1L) warn(paste(label, "needs at least two samples with values in every group."))
      result <- conclusion("No test")
      engine <- NULL
    } else {
      if (any(n == 2L)) warn(paste(label, "has a group with only two samples. Only a large difference may show."))
      engine <- tryCatch({
        if (test == "two_way") {
          # The two sample factors: the second as the rows, the groups as
          # the columns, the image Guide's own model (marginal means).
          sandhill_stats$two_way(list(value = valid$value, row = as.character(valid$second), group = as.character(valid$group),
                                      rep = valid$sample),
                                 list(groups = ordered_groups, rows = unique(as.character(valid$second)), control = reference,
                                      repeat_is = "sample", inside = "marginal", compare = engine_design$compare, pairs = config$pairs))
        } else if (test == "mixed_model") {
          f2 <- f[is.finite(f$value), , drop = FALSE]
          sandhill_stats$compare_groups(list(value = f2$value, group = as.character(f2$group), sample = f2$sample), engine_design)
        } else {
          sandhill_stats$compare_groups(list(value = valid$value, group = as.character(valid$group),
                                             block = if (paired_rows) valid$pair else NULL, sample = valid$sample), engine_design)
        }
      }, error = function(e) {
        said <- paste0(label, ": ", conditionMessage(e))
        warn(said)
        if (inherits(e, "sandhill_no_answer")) r_words[[said]] <<- e$r_words
        NULL
      })
      if (is.null(engine)) {
        result <- conclusion("No test")
      } else {
        o <- engine$overall
        if (is.data.frame(o) && !is.null(o$term)) {
          # Two-way: the groups' and the second factor's F and their interplay.
          rows_of <- c(columns = "group", rows = "second factor", interplay = "interaction")
          result <- do.call(rbind, lapply(seq_len(nrow(o)), function(i) {
            if (!o$term[i] %in% names(rows_of)) return(NULL)
            conclusion("Two-way ANOVA", o$p[i], pair = rows_of[[o$term[i]]])
          }))
        } else if (nrow(o)) {
          result <- conclusion(switch(o$test, "One-way ANOVA" = "One-way ANOVA", "ANOVA with the block" = "Blocked ANOVA",
                                      "Mixed model" = "Mixed model", o$test), o$p, overall = overall_words(o))
        } else {
          result <- NULL
        }
        cmp <- engine$comparisons
        if (nrow(cmp)) {
          names_of <- list(dunnett = "Dunnett", tukey = "Tukey", holm = "Holm", bonferroni = "Bonferroni", sidak = "Sidak",
                           games_howell = "Games-Howell", t3 = "Dunnett's T3")
          sentences <- engine_sentence(cmp)
          for (i in seq_len(nrow(cmp))) {
            name <- if (nzchar(cmp$correction[i])) names_of[[cmp$correction[i]]] %||% cmp$correction[i] else
              switch(cmp$test[i], "Welch's t" = "Welch's t-test", "paired t" = "Paired t-test", "Mann-Whitney" = "Mann–Whitney",
                     "Wilcoxon signed-rank" = "Wilcoxon signed-rank", cmp$test[i])
            row <- conclusion(name, cmp$p_adjusted[i], cmp$estimate[i], cmp$ci_low[i], cmp$ci_high[i], cmp$comparison[i])
            row$engine_sentence <- sentences[i]
            result <- rbind(if (is.null(result)) NULL else { if (is.null(result$engine_sentence)) result$engine_sentence <- ""; result }, row)
          }
        }
        if (is.null(result)) result <- conclusion("No test")
      }
    }
    if (is.null(result$engine_sentence)) result$engine_sentence <- ""
    tested[[key]] <- result
    if (!nrow(valid)) next
    measured <- c(measured, key)
    stem <- paste0(s$prefix, "-", key)
    f$group <- factor(f$group, levels = ordered_groups)
    f <- f[is.finite(f$value), , drop = FALSE]
    engine_figures[[key]] <- list(stem = stem, label = label, valid = valid, fields = f[f$sample %in% valid$sample, , drop = FALSE],
                                  groups = ordered_groups, paired = paired_rows, share = share, engine = engine, k = length(n))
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
  # Holm's across every comparison of every measure together, as
  # RT-qPCR and Explore a Table adjust; the overall tests are not
  # comparisons.
  compared <- nzchar(tests$comparison) & is.finite(tests$p_value) & !tests$test %in% c("Two-way ANOVA")
  tests$p_holm <- NA_real_
  if (adjust && any(compared)) tests$p_holm[compared] <- stats::p.adjust(tests$p_value[compared], method = "holm")
  # Each SuperPlot, drawn by the engine with the p across the measures over
  # its brackets.
  marked <- FALSE
  plot_methods <- ""
  for (key in names(engine_figures)) {
    e <- engine_figures[[key]]
    if (is.null(e$engine) || !isTRUE(e$engine$can_test)) {
      cmp <- data.frame()
    } else {
      cmp <- e$engine$comparisons
      at <- tests[tests$measure == key & nzchar(tests$comparison) & !tests$test %in% c("Two-way ANOVA"), , drop = FALSE]
      cmp$p_across <- if (adjust && nrow(at) == nrow(cmp)) at$p_holm else cmp$p_adjusted
      cmp$p_adjusted <- cmp$p_across
      if (!is.null(cmp$row) && any(nzchar(cmp$row))) cmp <- cmp[0L, , drop = FALSE]
    }
    long <- data.frame(row = if (e$paired) e$valid$pair else e$valid$sample, group = as.character(e$valid$group),
                       value = e$valid$value * if (e$share) 100 else 1, used = TRUE, stringsAsFactors = FALSE)
    faint <- data.frame(row = if (e$paired) e$valid$pair[match(e$fields$sample, e$valid$sample)] else e$fields$sample,
                        group = as.character(e$fields$group), value = e$fields$value * if (e$share) 100 else 1,
                        stringsAsFactors = FALSE)
    if (nrow(cmp)) for (col in c("estimate", "ci_low", "ci_high")) cmp[[col]] <- cmp[[col]] * if (e$share) 100 else 1
    colours <- palette(factor(e$groups, levels = e$groups))
    # Options… (phase 2): the engine's figure options over the defaults;
    # its colours only when chosen, else the project's.
    options <- list(colours = as.list(stats::setNames(unname(colours[e$groups]), e$groups)), caption = TRUE)
    chosen <- config$figure
    if (length(chosen)) {
      if (!length(chosen$colours)) chosen$colours <- NULL
      # A title and an axis name belong to one SuperPlot (phase 5): kept
      # only when one measure is compared; the groups' names go on each.
      if (length(engine_figures) > 1L) {
        chosen$title <- NULL
        chosen$axis_name <- NULL
      }
      options <- utils::modifyList(options, chosen)
    }
    spec <- list(groups = e$groups, one_row_is = if (e$paired) "experiment" else "sample", faint = faint,
                 faint_words = "every field", each = "sample", values_name = e$label,
                 unit = if (e$share) "%" else "", figure = list(width = max(5, e$k * 1.4), height = 4),
                 options = options)
    p <- sandhill_font$lettered(function() {
      sandhill_font$read(long, spec)
      sandhill_compare$figure(long, list(ratios = FALSE, comparisons = cmp), spec)
    })
    lacks <- c(lacks, sandhill_font$font_of(p)$lacks)
    # The same options apply to every SuperPlot. Only describe marks if
    # the engine drew a bracket, after filtering and omitting untestable pairs.
    marked <- marked || any(vapply(p$layers, function(layer) inherits(layer$geom, "GeomSegment"), logical(1)))
    bar <- switch(options$bar %||% "ci", sd = "SD", sem = "SEM", "95% confidence intervals")
    marks <- if (!marked) "No comparison brackets are shown." else paste0(
      "Brackets show ", if (identical(options$marks, "stars")) "stars" else "p-values",
      if (isTRUE(options$significant_only)) " only for comparisons below p = 0.05", ".")
    plot_methods <- paste0(" SuperPlots show fields and samples with the group means and their ", bar, ". ", marks)
    for (ext in c("png", "pdf")) {
      sandhill_compare$draw(p, list(file = file.path(s$plots, paste0(e$stem, ".", ext)), format = ext,
                                    width = max(5, e$k * 1.4), height = 4, dpi = 300))
    }
  }
  if (length(lacks)) warn(sandhill_font$missing(unique(lacks)))
  tests$sentence <- vapply(seq_len(nrow(tests)), function(i) {
    r <- tests[i,]
    share <- is_share(r$source_measure)
    scale <- if (share) 100 else 1
    unit <- if (share) " percentage points" else ""
    effect <- if (is.finite(r$difference)) sprintf(" Difference %s%s (95%% CI %s to %s).",
      format_number(scale * r$difference), unit,
      format_number(scale * r$ci_low), format_number(scale * r$ci_high)) else ""
    probability <- if (!is.finite(r$p_value)) "." else if (adjust && is.finite(r$p_holm)) sprintf(
      " p = %s (Holm across measures %s).", format_number(r$p_value), format_number(r$p_holm)) else
      sprintf(" p = %s.", format_number(r$p_value))
    contrast <- if (nzchar(r$comparison)) paste0(" for ", r$comparison) else ""
    if (nzchar(r$engine_sentence %||% "")) {
      # The engine's words (Explore a Table's), with the p across the
      # measures when adjusted.
      said <- r$engine_sentence
      if (adjust && is.finite(r$p_holm)) said <- sub("\\((95% interval [^,]*, )?p [=<] [^)]*\\)",
        sprintf("(\\1%s)", sandhill_compare$pword(r$p_holm)), said)
      return(paste0(r$label, ": ", said))
    }
    paste0(r$label, ": ", r$group_means, ". ", r$test, contrast, probability, effect)
  }, character(1))
  tests$acquisition_warning <- vapply(tests$source_measure, function(id) {
    warning <- s$acquisition[[id]]
    if (is.null(warning)) "" else warning
  }, character(1))
  marked <- nzchar(tests$acquisition_warning)
  tests$sentence[marked] <- paste(tests$sentence[marked], tests$acquisition_warning[marked])
  write.csv(sample_table, file.path(s$output,"samples.csv"), row.names = FALSE, na = "")
  # Explore This Table (phase 2): the samples as a table of several
  # measures, one row a sample, a column for each measure compared (shares
  # in %), the experiment's column when the samples are matched.
  main_keys <- names(samples)[!grepl("^region_", names(samples))]
  if (length(main_keys)) {
    base <- design[!duplicated(design$sample), , drop = FALSE]
    wide <- data.frame(Sample = base$sample, stringsAsFactors = FALSE)
    if (!is.null(base$pair) && any(nzchar(base$pair))) wide$Experiment <- base$pair
    wide$Group <- base$group
    for (k in main_keys) {
      r <- samples[[k]]
      v <- r$value[match(base$sample, r$sample)]
      wide[[s$labels[[k]] %||% k]] <- if (is_share(k)) 100 * v else v
    }
    wide <- wide[base$group %in% groups_whole, , drop = FALSE]
    utils::write.table(wide, file.path(s$output, "measures-per-sample.tsv"), sep = "\t", row.names = FALSE, quote = FALSE, na = "")
  }
  # The groups' colours in this Guide's figures, so Explore draws the same.
  explore_colours <- {
    g <- groups_whole[groups_whole %in% design$group]
    as.list(stats::setNames(as.character(palette(factor(g, levels = g))), g))
  }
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
  tests$engine_sentence <- NULL
  versions <- sapply(c("ggplot2", "ggsci", "PubOmixR", "nlme", "mvtnorm"), function(pkg)
    if (requireNamespace(pkg, quietly = TRUE)) as.character(utils::packageVersion(pkg)) else "absent")
  list(r_words = if (length(r_words)) r_words, figures = I(figures), positive_figures = I(positive_figures), area_figures = I(area_figures), warnings = I(notes), tests = tests,
       plot_methods = plot_methods, explore_colours = explore_colours,
       versions = as.list(c(R = as.character(getRversion()), versions)), measures = I(measured))
}
