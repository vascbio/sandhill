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

  plots <- c("blot_loading", "blot_housekeeping")
  plot <- function(name, tab, s, render) {
    switch(name,
           blot_loading = loading(tab, s, render),
           blot_housekeeping = housekeeping(tab, s, render))
  }
  list(plots = plots, plot = plot)
}, envir = new.env(parent = env))
