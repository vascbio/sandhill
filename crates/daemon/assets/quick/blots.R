# A Western blot's Normalise figures (docs/design/western-qpcr-plan.md,
# section 6; phase 4), drawn from results/blots/loading.tsv, which the
# daemon writes: one row for each sample lane with its loading control.
# Compare groups' tests and figures are RT-qPCR's (qpcr.R, `blots`).
# quick.R evaluates this inside its own scope, so its helpers (fail,
# skip_figure, plot_theme, group_palette, figure_text...) are the ones used.
sandhill_blots <- function(env) local({

  blots_levels <- function(groups, wanted, reference) {
    levels <- unique(c(as.character(unlist(wanted)), unique(groups)))
    levels <- levels[levels %in% groups]
    if (!is.null(reference) && reference %in% levels) levels <- c(reference, setdiff(levels, reference))
    levels
  }
  numbers <- function(x) suppressWarnings(as.numeric(x))
  # 209,377: plain numbers with commas, never 2e+05.
  commas <- function(x) ifelse(is.finite(x), formatC(x, format = "f", digits = 0, big.mark = ","), "")
  yes <- function(x) tolower(as.character(x)) %in% c("true", "1")
  titled <- function(p, s) {
    title <- figure_text(s, "title")
    if (length(title) && nzchar(title[1L])) p + ggplot2::labs(title = title[1L]) else p
  }
  # "lanes 5 to 7", "lane 2", "lanes 2 and 4".
  lanes_words <- function(lanes) {
    lanes <- sort(unique(lanes))
    if (length(lanes) == 1L) return(paste("lane", lanes))
    if (all(diff(lanes) == 1L)) return(sprintf("lanes %d to %d", lanes[1L], lanes[length(lanes)]))
    paste0("lanes ", paste(lanes[-length(lanes)], collapse = ", "), " and ", lanes[length(lanes)])
  }
  loading_table <- function(tab, s) {
    for (name in c("membrane", "lane", "sample", "group")) {
      if (!name %in% names(tab)) fail(paste0("The loading table has no column named '", name, "'."))
    }
    tab$membrane <- as.integer(tab$membrane)
    tab$lane <- as.integer(tab$lane)
    for (name in c("total", "total_share", "housekeeping_volume", "housekeeping_share")) {
      tab[[name]] <- if (name %in% names(tab)) numbers(tab[[name]]) else NA_real_
    }
    tab$housekeeping_saturated <- if ("housekeeping_saturated" %in% names(tab)) yes(tab$housekeeping_saturated) else FALSE
    tab$flattened <- if ("flattened" %in% names(tab)) yes(tab$flattened) else FALSE
    tab$housekeeping <- if ("housekeeping" %in% names(tab)) as.character(tab$housekeeping) else ""
    tab$housekeeping[is.na(tab$housekeeping)] <- ""
    groups <- unique(as.character(tab$group))
    reference <- s$qpcr$reference
    tab$group <- factor(as.character(tab$group), levels = blots_levels(groups, s$group_levels, reference))
    tab[order(tab$membrane, tab$lane), , drop = FALSE]
  }

  # The loading control in each lane, as a share of its membrane's
  # average lane, coloured by group, with the line at 1.
  loading <- function(tab, s, render) {
    tab <- loading_table(tab, s)
    total <- any(is.finite(tab$total_share))
    tab$share <- if (total) tab$total_share else tab$housekeeping_share
    tab <- tab[is.finite(tab$share), , drop = FALSE]
    if (!nrow(tab)) skip_figure("No loading control was measured.")
    what <- if (total) "Total protein" else tab$housekeeping[nzchar(tab$housekeeping)][1L]
    several <- length(unique(tab$membrane)) > 1L
    tab$x <- factor(paste(tab$membrane, tab$lane, sep = ":"), levels = unique(paste(tab$membrane, tab$lane, sep = ":")))
    labels <- stats::setNames(as.character(tab$sample), as.character(tab$x))
    colours <- group_palette(factor(levels(tab$group), levels = levels(tab$group)), s)
    p <- ggplot2::ggplot(tab, ggplot2::aes(x = x, y = share, fill = group)) +
      ggplot2::geom_col(width = 0.75, colour = "grey25", linewidth = 0.2) +
      ggplot2::geom_hline(yintercept = 1, linetype = "dashed", colour = "grey45") +
      ggplot2::scale_fill_manual(values = colours, name = NULL) +
      ggplot2::scale_x_discrete(labels = labels) +
      ggplot2::scale_y_continuous(expand = ggplot2::expansion(mult = c(0, 0.08))) +
      ggplot2::labs(x = NULL, y = paste0(what, ", share of the average lane"))
    if (several) {
      p <- p + ggplot2::facet_wrap(~membrane, scales = "free_x", nrow = 1L,
                                   labeller = ggplot2::labeller(membrane = function(m) paste("Membrane", m)))
    }
    p <- titled(p, s)
    width <- as.integer(max(1600L, min(3200L, 90L * nrow(tab) + 400L)))
    render(p + plot_theme(angled_x = TRUE, legend = "bottom", s = s), width = width, height = 1200L)
    spread <- max(abs(tab$share - 1))
    list(facts = list(control = what, lanes = nrow(tab), spread = spread))
  }

  # The housekeeping protein against total protein, lane by lane: in step,
  # the dots follow the dashed line through 0; a band the camera or the
  # antibody couldn't follow falls below it. Saturated bands are open.
  housekeeping <- function(tab, s, render) {
    tab <- loading_table(tab, s)
    tab <- tab[is.finite(tab$total) & is.finite(tab$housekeeping_volume), , drop = FALSE]
    if (!nrow(tab)) skip_figure("The housekeeping protein against total protein needs both on the membrane.")
    what <- tab$housekeeping[nzchar(tab$housekeeping)][1L]
    tab$x <- tab$total / 1000
    tab$y <- tab$housekeeping_volume / 1000
    steady <- tab[!tab$housekeeping_saturated & tab$x > 0, , drop = FALSE]
    slopes <- if (nrow(steady)) tapply(steady$y / steady$x, steady$membrane, stats::median) else numeric()
    tab$slope <- slopes[as.character(tab$membrane)]
    colours <- group_palette(factor(levels(tab$group), levels = levels(tab$group)), s)
    tab$open <- tab$housekeeping_saturated
    p <- ggplot2::ggplot(tab, ggplot2::aes(x = x, y = y))
    if (length(slopes)) {
      lines <- data.frame(membrane = as.integer(names(slopes)), slope = as.numeric(slopes))
      p <- p + ggplot2::geom_abline(data = lines, ggplot2::aes(intercept = 0, slope = slope),
                                    linetype = "dashed", colour = "grey50") +
        ggplot2::annotate("text", x = -Inf, y = Inf, label = "- - -  in step with total protein",
                          hjust = -0.05, vjust = 1.6, size = 3, colour = "grey35")
    }
    p <- p +
      ggplot2::geom_point(data = tab[!tab$open, , drop = FALSE], ggplot2::aes(fill = group),
                          shape = 21, size = 3, stroke = 0.4, colour = "grey20") +
      ggplot2::geom_point(data = tab[tab$open, , drop = FALSE], ggplot2::aes(colour = group),
                          shape = 21, size = 3, stroke = 1, fill = NA) +
      ggplot2::scale_fill_manual(values = colours, name = NULL) +
      ggplot2::scale_colour_manual(values = colours, guide = "none") +
      ggplot2::scale_x_continuous(labels = commas) +
      ggplot2::scale_y_continuous(labels = commas) +
      ggplot2::labs(x = "Total protein in the lane (thousands)", y = paste0(what, " band (thousands)"))
    flat <- tab[tab$flattened | tab$open, , drop = FALSE]
    if (nrow(flat)) {
      notes <- do.call(rbind, lapply(split(flat, flat$membrane), function(f) {
        data.frame(membrane = f$membrane[1L], x = mean(f$x), y = min(f$y), label = lanes_words(f$lane))
      }))
      p <- p + ggplot2::geom_text(data = notes, ggplot2::aes(x = x, y = y, label = label),
                                  vjust = 1.8, size = 3, inherit.aes = FALSE)
    }
    if (length(unique(tab$membrane)) > 1L) {
      p <- p + ggplot2::facet_wrap(~membrane, scales = "free", nrow = 1L,
                                   labeller = ggplot2::labeller(membrane = function(m) paste("Membrane", m)))
    }
    p <- titled(p, s)
    render(p + plot_theme(legend = "bottom", s = s), width = 1600L, height = 1200L)
    list(facts = list(control = what, flattened = I(flat$lane)))
  }

  # Phase 5 (Q1162): each antibody's signal against the amount loaded in
  # the dilution series, from results/blots/linear-range.tsv, on log-log
  # axes: the steps inside its linear range filled, the others open, the
  # line through the range, and the samples' load dashed.
  linear_table <- function(tab) {
    for (name in c("protein", "load_ug", "signal", "in_range")) {
      if (!name %in% names(tab)) fail(paste0("The linear range table has no column named '", name, "'."))
    }
    tab$protein <- as.character(tab$protein)
    tab$load_ug <- numbers(tab$load_ug)
    tab$signal <- numbers(tab$signal)
    tab$in_range <- tolower(as.character(tab$in_range)) == "yes"
    for (name in c("range_low", "range_high", "samples_ug")) {
      tab[[name]] <- if (name %in% names(tab)) numbers(tab[[name]]) else NA_real_
    }
    tab
  }
  # Each load as written: 2.5, never 2.50 (format() pads a vector alike).
  amount <- function(x) vapply(x, function(v) {
    if (v == round(v)) sprintf("%d", as.integer(round(v))) else format(v, trim = TRUE)
  }, character(1))
  linear <- function(tab, s, render) {
    tab <- linear_table(tab)
    shown <- tab[is.finite(tab$load_ug) & is.finite(tab$signal) & tab$signal > 0, , drop = FALSE]
    if (!nrow(shown)) skip_figure("No step of the dilution series had a band.")
    proteins <- unique(shown$protein)
    shown$protein <- factor(shown$protein, levels = proteins)
    # Each protein as a share of its strongest step, so they share an axis.
    shown$share <- shown$signal / stats::ave(shown$signal, shown$protein, FUN = max)
    fits <- do.call(rbind, lapply(split(shown, shown$protein), function(d) {
      d <- d[d$in_range, , drop = FALSE]
      if (nrow(d) < 2L) return(NULL)
      fit <- stats::lm(log10(share) ~ log10(load_ug), data = d)
      x <- range(d$load_ug)
      data.frame(protein = d$protein[1L], load_ug = x,
                 share = 10^stats::predict(fit, newdata = data.frame(load_ug = x)))
    }))
    ranges <- do.call(rbind, lapply(split(tab, factor(tab$protein, levels = proteins)), function(d) {
      label <- if (is.finite(d$range_low[1L]) && is.finite(d$range_high[1L])) {
        sprintf("in range %s to %s \u00b5g", amount(d$range_low[1L]), amount(d$range_high[1L]))
      } else "no range found"
      data.frame(protein = d$protein[1L], label = label, samples = d$samples_ug[1L])
    }))
    ranges$protein <- factor(ranges$protein, levels = proteins)
    # Each panel's title says its range (text placed at -Inf is dropped on
    # log axes: the real run found it missing).
    titles <- stats::setNames(paste0(ranges$protein, ": ", ranges$label), as.character(ranges$protein))
    loads <- sort(unique(shown$load_ug))
    p <- ggplot2::ggplot(shown, ggplot2::aes(x = load_ug, y = share))
    if (!is.null(fits) && nrow(fits)) {
      fits$protein <- factor(as.character(fits$protein), levels = proteins)
      p <- p + ggplot2::geom_line(data = fits, colour = "grey35", linewidth = 0.6)
    }
    samples <- ranges[is.finite(ranges$samples), , drop = FALSE]
    if (nrow(samples)) {
      p <- p + ggplot2::geom_vline(data = samples, ggplot2::aes(xintercept = samples),
                                   linetype = "dashed", colour = "grey45")
    }
    p <- p +
      ggplot2::geom_point(data = shown[shown$in_range, , drop = FALSE], shape = 21, size = 3,
                          fill = "grey20", colour = "grey20") +
      ggplot2::geom_point(data = shown[!shown$in_range, , drop = FALSE], shape = 21, size = 3,
                          fill = NA, colour = "grey20", stroke = 0.9) +
      ggplot2::scale_x_log10(breaks = loads, labels = amount(loads)) +
      ggplot2::scale_y_log10() +
      ggplot2::facet_wrap(~protein, ncol = min(2L, length(proteins)),
                          labeller = ggplot2::as_labeller(titles)) +
      ggplot2::labs(x = "Amount loaded (\u00b5g); dashed: the samples' load",
                    y = "Signal, share of the strongest step")
    p <- titled(p, s)
    # Two panels to a row, so the text stays readable in the step.
    rows <- ceiling(length(proteins) / 2)
    width <- if (length(proteins) > 1L) 1800L else 1100L
    render(p + plot_theme(legend = "none", s = s), width = width, height = as.integer(300L + 650L * rows))
    list(facts = list(proteins = I(proteins), ranges = I(ranges$label)))
  }

  plots <- c("blot_loading", "blot_housekeeping", "blot_linear")
  plot <- function(name, tab, s, render) {
    switch(name,
           blot_loading = loading(tab, s, render),
           blot_housekeeping = housekeeping(tab, s, render),
           blot_linear = linear(tab, s, render))
  }
  list(plots = plots, plot = plot)
}, envir = new.env(parent = env))
