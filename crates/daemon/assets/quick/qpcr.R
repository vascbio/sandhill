# RT-qPCR's tests and figures (docs/design/western-qpcr-plan.md, sections
# 14 and 15). The daemon works out each sample's relative expression and
# writes it to results/qpcr/samples.tsv; this tests it between the groups,
# on the engine since phase 2 (stats.R; docs/design/stats-graphs-plan.md),
# and draws the figures. A Western blot's Compare groups is the same
# (section 7, phase 4): each sample's band ÷ loading control from
# results/blots/samples.tsv, in a blot's words (`blots`), with each blot
# as a block that needs every group, and the fixed point. quick.R evaluates this inside its own scope, so its
# helpers (fail, get_table, plot_theme, group_palette, figure_text...) are
# the ones used here.
sandhill_qpcr <- function(env) local({

  # A fold as the drawings print it: 32, 4.4, 0.30.
  qpcr_fold <- function(x) {
    if (!is.finite(x)) return("NA")
    v <- signif(x, 2)
    if (abs(v) >= 10) return(format(round(v), big.mark = ",", trim = TRUE))
    formatC(v, digits = 2, format = "fg", flag = "#")
  }
  qpcr_p <- function(p) {
    if (!is.finite(p)) return("NA")
    if (p < 0.0001) return("< 0.0001")
    if (p < 0.001) return(sprintf("%.4f", p))
    formatC(signif(p, 2), digits = 2, format = "fg", flag = "#")
  }
  qpcr_list <- function(items) {
    if (length(items) <= 1L) return(paste(items, collapse = ""))
    paste(paste(items[-length(items)], collapse = ", "), "and", items[length(items)])
  }
  # The groups in Your samples' order, the reference first.
  qpcr_levels <- function(groups, wanted, reference) {
    levels <- unique(c(as.character(unlist(wanted)), unique(groups)))
    levels <- levels[levels %in% groups]
    if (!is.null(reference) && reference %in% levels) levels <- c(reference, setdiff(levels, reference))
    levels
  }
  qpcr_table <- function(tab) {
    for (name in c("sample", "group", "target", "relative_log2")) {
      if (!name %in% names(tab)) fail(paste0("The samples' table has no column named '", name, "'."))
    }
    tab$sample <- as.character(tab$sample)
    tab$group <- as.character(tab$group)
    tab$target <- as.character(tab$target)
    tab$block <- if ("block" %in% names(tab)) as.character(tab$block) else ""
    tab$block[is.na(tab$block)] <- ""
    tab$relative_log2 <- suppressWarnings(as.numeric(tab$relative_log2))
    tab
  }

  # Each target tested between the groups on the log2 scale, sample by
  # sample, as the image Guide's Compare groups chooses its tests.
  compare <- function(request) {
    s <- request$settings
    tab <- qpcr_table(get_table(request$table))
    config <- s$comparison
    test <- if (is.null(config$test)) "automatic" else config$test
    blots <- isTRUE(s$blots)
    if (!test %in% c("automatic", "paired", "blocked", if (blots) "fixed")) {
      fail(if (blots) "A Western blot's Compare groups offers Welch's t-test, ANOVA, the paired test, blocks and the fixed point." else
        "RT-qPCR's Compare groups offers Welch's t-test, ANOVA, the paired test and blocks.")
    }
    groups <- unique(tab$group[!is.na(tab$group)])
    reference <- if (!is.null(config$reference) && config$reference %in% groups) config$reference else NULL
    levels <- qpcr_levels(groups, s$group_levels, reference)
    if (length(levels) < 2L) fail("Compare groups needs two groups or more.")
    reference <- levels[1L]
    pairs <- lapply(config$pairs, function(p) as.character(unlist(p)))
    adjust <- is.null(config$adjustment) || identical(config$adjustment, "holm")
    notes <- character()
    warn <- function(text) notes <<- unique(c(notes, text))
    # What can't be worked out for a target, in plain words, and R's own for
    # each (the app shows them under the pointer).
    r_words <- list()
    no_answer <- function(target, e) {
      said <- paste0(target, ": ", conditionMessage(e))
      warn(said)
      if (inherits(e, "sandhill_no_answer")) r_words[[said]] <<- e$r_words
    }
    rows <- list()
    used_tests <- character()
    conclusion <- function(target, a, b, n, test_name, estimate = NA_real_, low = NA_real_,
                           high = NA_real_, p = NA_real_) {
      data.frame(target = target, comparison = paste(b, "against", a), group = b, reference = a,
                 n_group = as.integer(n[[b]]), n_reference = as.integer(n[[a]]),
                 doublings = estimate, doublings_low = low, doublings_high = high,
                 fold_change = 2^estimate, fold_low = 2^low, fold_high = 2^high,
                 p = p, test = test_name, stringsAsFactors = FALSE)
    }
    for (target in unique(tab$target)) {
      d <- tab[tab$target == target & tab$group %in% levels, , drop = FALSE]
      for (sample in d$sample[!is.finite(d$relative_log2)]) {
        warn(if (blots) sprintf("%s has no value in %s (its band or its loading control at or under its background): that sample adds nothing to %s.",
                                target, sample, target) else
          sprintf("%s has no relative expression in %s (no Cq, or a reference gene without one): that sample adds nothing to %s.",
                  target, sample, target))
      }
      v <- d[is.finite(d$relative_log2), , drop = FALSE]
      n <- table(factor(v$group, levels = levels))
      rows_in <- table(factor(d$group, levels = levels))
      for (g in names(n)[n == 0L]) {
        warn(if (rows_in[[g]] > 0L) {
          sprintf(if (blots) "%s has no value in any sample of %s: no fold change is given for it." else
            "%s wasn't detected in any sample of %s: no fold change is given for it.", target, g)
        } else {
          sprintf("%s wasn't measured in %s: no fold change is given for it.", target, g)
        })
      }
      present <- names(n)[n > 0L]
      wanted <- if (length(pairs)) pairs else lapply(setdiff(present, reference), function(g) c(reference, g))
      wanted <- Filter(function(p) all(p %in% present), wanted)
      if (!length(wanted)) next
      if (any(n[present] == 1L)) {
        warn(sprintf("%s has only one sample in %s: no test, and no interval.", target,
                     qpcr_list(names(n)[n == 1L])))
      } else if (any(n[present] == 2L)) {
        warn(sprintf("%s has a group with only two samples. Only a large difference may show.", target))
      }
      value <- function(g) v$relative_log2[v$group == g]
      # A blot's blocks hold any number of samples of each group, so two
      # groups in blocks take the blocked model too.
      two <- (length(present) == 2L && !(blots && test == "blocked")) || test == "paired"
      if (test == "fixed") {
        # The fixed point (section 7): each blot divided by its reference
        # group's lanes, so the reference is 1 with no spread; each other
        # group's log ratios tested against 0.
        if (any(!nzchar(v$block))) {
          warn(paste0(target, ": the fixed point needs each sample's blot or experiment."))
          next
        }
        centre <- tapply(v$relative_log2[v$group == reference], v$block[v$group == reference], mean)
        shifted <- v$relative_log2 - centre[v$block]
        for (p in wanted) {
          x <- shifted[v$group == p[2L] & is.finite(shifted)]
          if (length(x) < 2L) {
            rows[[length(rows) + 1L]] <- conclusion(target, p[1L], p[2L], n, "No test",
                                                    if (length(x)) mean(x) else NA_real_)
            next
          }
          t <- tryCatch(sandhill_stats$tried(stats::t.test(x, mu = 0), function() sandhill_stats$no_test(
            sprintf("The test of %s against the fixed point", p[2L]), if (length(unique(signif(x, 10))) == 1L) "Every blot gives the same ratio" else "")),
            sandhill_no_answer = function(e) { no_answer(target, e); NULL })
          if (is.null(t)) {
            rows[[length(rows) + 1L]] <- conclusion(target, p[1L], p[2L], n, "No test", mean(x))
            next
          }
          used_tests <- unique(c(used_tests, "fixed"))
          rows[[length(rows) + 1L]] <- conclusion(target, p[1L], p[2L], n, "One-sample t-test (fixed point)",
                                                  mean(x), t$conf.int[1L], t$conf.int[2L], t$p.value)
        }
        next
      }
      if (any(n[present] < 2L)) {
        for (p in wanted) {
          rows[[length(rows) + 1L]] <- conclusion(target, p[1L], p[2L], n, "No test",
                                                  mean(value(p[2L])) - mean(value(p[1L])))
        }
        next
      }
      # The tests are the engine's (stats.R; phase 2): the same as
      # Explore a Table's and the image Guide's, Dunnett's p worked out
      # exactly where the blocks are whole, and by the seeded multivariate t
      # where a blot's blocks hold uneven numbers of a group's samples.
      result <- tryCatch({
        blocked <- test %in% c("paired", "blocked")
        if (test == "paired") {
          p <- wanted[[1L]]
          a <- v$block[v$group == p[1L]]; b <- v$block[v$group == p[2L]]
          if (any(!nzchar(c(a, b))) || anyDuplicated(a) || anyDuplicated(b) || !setequal(a, b)) {
            stop("each sample needs exactly one partner in the other group.")
          }
        }
        if (test == "blocked") {
          if (blots && any(table(v$block, v$group) == 0L)) {
            stop("each blot or experiment needs every group: a group missing from one can't be compared through it.")
          }
          if (!blots && !two && any(table(v$block, factor(v$group, levels = present)) != 1L)) {
            stop("blocks need one sample in every group.")
          }
        }
        # Two groups take Welch's (or the paired) t-test, unless a blot's
        # blocks ask for the blocked model; more take the ANOVA, then
        # Dunnett's against the reference or Tukey's for the pairs chosen.
        model <- !two
        engine <- function(groups, wanted) {
          design <- list(groups = groups, control = reference,
                         compare = if (length(pairs)) "pairs" else "control",
                         pairs = lapply(wanted, function(p) list(p[1L], p[2L])),
                         correction = if (model && length(pairs)) "tukey" else NULL,
                         one_row_is = if (blocked && (model || test == "paired")) "experiment" else "sample",
                         test = if (model) "anova" else "default")
          w <- v[v$group %in% groups, , drop = FALSE]
          res <- sandhill_stats$compare_groups(list(value = w$relative_log2, group = w$group,
                                                    block = if (identical(design$one_row_is, "experiment")) w$block else NULL,
                                                    sample = w$sample), design)
          if (!isTRUE(res$can_test)) stop(res$why)
          res
        }
        # Two groups: each pair on its own, as before; more: one model.
        fits <- if (model) list(engine(present, wanted)) else lapply(wanted, function(p) engine(p, list(p)))
        cmp <- do.call(rbind, lapply(fits, function(f) f$comparisons))
        name <- if (length(pairs)) "Tukey" else "Dunnett"
        used_tests <- unique(c(used_tests, if (!model) (if (test == "paired") "paired" else "welch") else
          c(if (blocked) "blocked" else "anova", tolower(name))))
        if (!all(vapply(fits, function(f) isTRUE(f$exact), logical(1)))) used_tests <- unique(c(used_tests, "mvt"))
        lapply(wanted, function(p) {
          r <- cmp[cmp$group == p[2L] & cmp$against == p[1L], , drop = FALSE]
          if (!nrow(r)) return(NULL)
          label <- if (!model) (if (test == "paired") "Paired t-test" else "Welch's t-test") else
            paste0(if (blocked) "Blocked ANOVA" else "ANOVA", ", ", name)
          conclusion(target, p[1L], p[2L], n, label, r$estimate[1L], r$ci_low[1L], r$ci_high[1L], r$p_adjusted[1L])
        })
      }, error = function(e) {
        if (inherits(e, "sandhill_missing_packages")) stop(e)
        no_answer(target, e)
        lapply(wanted, function(p) conclusion(target, p[1L], p[2L], n, "No test",
                                              mean(value(p[2L])) - mean(value(p[1L]))))
      })
      result <- Filter(Negate(is.null), result)
      rows <- c(rows, result)
    }
    if (!length(rows)) fail("No target has values in two groups to compare.")
    out <- do.call(rbind, rows)
    # Holm's adjustment across every comparison shown (all the targets).
    tested <- is.finite(out$p)
    out$p_adjusted <- NA_real_
    if (adjust && any(tested)) out$p_adjusted[tested] <- stats::p.adjust(out$p[tested], method = "holm")
    dir.create(dirname(s$file), recursive = TRUE, showWarnings = FALSE)
    utils::write.table(out, s$file, sep = "\t", row.names = FALSE, na = "", quote = FALSE)
    assign(s$output, out, envir = .GlobalEnv)
    # The per-sample table laid out for Prism: one column per group, each
    # sample's fold of the reference group's mean, one file per target.
    prism <- file.path(dirname(s$file), "prism")
    dir.create(prism, showWarnings = FALSE)
    for (target in unique(tab$target)) {
      d <- tab[tab$target == target & is.finite(tab$relative_log2) & tab$group %in% levels, , drop = FALSE]
      centre <- mean(d$relative_log2[d$group == reference])
      if (!nrow(d) || !is.finite(centre)) next
      columns <- split(2^(d$relative_log2 - centre), factor(d$group, levels = levels))
      columns <- columns[lengths(columns) > 0L]
      height <- max(lengths(columns))
      for (g in names(columns)) length(columns[[g]]) <- height
      file <- file.path(prism, paste0(gsub("[^A-Za-z0-9._-]+", "_", target), ".csv"))
      utils::write.csv(as.data.frame(columns, optional = TRUE), file, row.names = FALSE, na = "")
    }

    # Explore This Table (phase 2): the samples as a table of
    # several measures, one row a sample, a column for each target, each
    # value its fold of the reference group's mean; the experiment's column
    # when the test used the blocks.
    explore_file <- if (blots) "band-ratios.tsv" else "relative-expression.tsv"
    kept <- tab[tab$group %in% levels, , drop = FALSE]
    names_in <- unique(kept$sample)
    wide <- data.frame(Sample = names_in, stringsAsFactors = FALSE)
    blocks_used <- test %in% c("paired", "blocked", "fixed") && all(nzchar(kept$block[match(names_in, kept$sample)]))
    if (blocks_used) wide$Experiment <- kept$block[match(names_in, kept$sample)]
    wide$Group <- kept$group[match(names_in, kept$sample)]
    wide <- wide[order(match(wide$Group, levels)), , drop = FALSE]
    for (target in unique(kept$target)) {
      d <- kept[kept$target == target & is.finite(kept$relative_log2), , drop = FALSE]
      centre <- mean(d$relative_log2[d$group == reference])
      if (!nrow(d) || !is.finite(centre)) next
      wide[[target]] <- 2^(d$relative_log2[match(wide$Sample, d$sample)] - centre)
    }
    utils::write.table(wide, file.path(dirname(s$file), explore_file), sep = "\t", row.names = FALSE,
                       quote = FALSE, na = "")
    explore_colours <- as.list(group_palette(factor(levels, levels = levels), NULL))

    # The sentence: the first target's fold changes, then whether the
    # others go the same way.
    sentence <- NULL
    firsts <- unique(out$target)
    first <- out[out$target == firsts[1L] & is.finite(out$fold_change), , drop = FALSE]
    if (nrow(first)) {
      parts <- vapply(seq_len(nrow(first)), function(i) {
        r <- first[i, ]
        interval <- if (is.finite(r$fold_low)) sprintf(" (%s%s to %s)", if (i == 1L) "95% interval " else "",
                                                       qpcr_fold(r$fold_low), qpcr_fold(r$fold_high)) else ""
        if (blots && is.finite(r$p)) {
          shown_p <- if (adjust && is.finite(r$p_adjusted)) r$p_adjusted else r$p
          said <- qpcr_p(shown_p)
          said <- if (startsWith(said, "<")) paste("p", said) else paste("p =", said)
          interval <- if (nzchar(interval)) sub("\\)$", paste0(", ", said, ")"), interval) else paste0(" (", said, ")")
        }
        sprintf("%s times%s with %s%s", qpcr_fold(r$fold_change), if (i == 1L || length(unique(first$reference)) > 1L) paste0(" ", r$reference) else "",
                r$group, interval)
      }, character(1))
      sentence <- paste0(firsts[1L], " is ", qpcr_list(parts), ".")
      others <- firsts[-1L]
      if (length(others)) {
        direction <- function(t) {
          r <- out[out$target == t, , drop = FALSE]
          stats::setNames(sign(r$doublings), r$comparison)
        }
        same <- vapply(others, function(t) {
          a <- direction(firsts[1L]); b <- direction(t)
          setequal(names(a), names(b)) && all(a[names(b)] == b)
        }, logical(1))
        if (all(same)) {
          sentence <- paste(sentence, qpcr_list(others), if (length(others) == 1L) "follows" else "follow",
                            "the same pattern.")
        } else {
          sentence <- paste(sentence, "The others differ: see the table.")
        }
      }
    }

    # The checks in plain words, warnings first.
    # Each group's samples with a value for any target.
    measured <- tab[is.finite(tab$relative_log2) & tab$group %in% levels, , drop = FALSE]
    counts <- vapply(levels, function(g) length(unique(measured$sample[measured$group == g])), integer(1))
    counts <- counts[counts > 0L]
    wells <- if ("wells_with_cq" %in% names(tab)) {
      sum(suppressWarnings(as.numeric(tab$wells_with_cq[tab$target == firsts[1L] & tab$group == reference])), na.rm = TRUE)
    } else if (blots && "lanes" %in% names(tab)) {
      sum(suppressWarnings(as.numeric(tab$lanes[tab$target == firsts[1L] & tab$group == reference])), na.rm = TRUE)
    } else NA
    unit <- if (blots) "experiments" else "samples"
    parts_word <- if (blots) "lanes" else "wells"
    checks <- lapply(notes, function(text) list(outcome = "warning", text = text))
    if (length(unique(counts)) == 1L) {
      n <- counts[[1L]]
      line <- sprintf("%d %s in each group", n, unit)
      if (blots) line <- sprintf("Each group has %d %s", n, unit)
      if (is.finite(wells) && wells > n) line <- sprintf("%s; the tests use %d values a group, not %d %s", line, n, wells, parts_word)
      checks[[length(checks) + 1L]] <- list(outcome = "pass", text = paste0(line, "."))
    } else {
      checks[[length(checks) + 1L]] <- list(outcome = "pass", text = paste0(
        "Samples in each group: ", paste(sprintf("%s %d", names(counts), counts), collapse = ", "),
        ". The tests use each sample once, never its ", parts_word, "."))
    }
    checks[[length(checks) + 1L]] <- list(outcome = "pass", text = if (blots) paste(
      "The tests are on each sample's band ÷ loading control in doublings (log2), where a blot's noise is even.",
      "Fold changes and their intervals are worked out from them.") else paste(
      "The tests are on each sample's relative expression in doublings (log2), where the spread is even.",
      "Fold changes and their intervals are worked out from them."))
    if ("fixed" %in% used_tests) {
      checks[[length(checks) + 1L]] <- list(outcome = "pass", text = sprintf(
        "The fixed point: each blot is divided by the geometric mean of its %s samples, so the geometric mean for %s is 1 on every blot. Each other group is tested against 1.",
        reference, reference))
    }
    m <- sum(tested)
    if (adjust && m > 1L) {
      # As drawn (p2-qpcr-compare): each target's own test, then Holm's.
      what <- if (blots) c("protein", "proteins") else c("target", "targets")
      per <- table(out$target[tested])
      each <- if (length(unique(per)) == 1L && length(per) > 1L) sprintf(", %d in each %s", per[[1L]], what[1L]) else ""
      within <- if ("dunnett" %in% used_tests) {
        sprintf(" Dunnett's test keeps the chance of a false alarm at 5%% inside a %s, its p the same on every run;", what[1L])
      } else if ("tukey" %in% used_tests) {
        sprintf(" Tukey's test keeps the chance of a false alarm at 5%% inside a %s;", what[1L])
      } else ""
      checks[[length(checks) + 1L]] <- list(outcome = "pass", text = if (length(per) > 1L) sprintf(
        "%d comparisons%s.%s Holm's adjustment keeps it at 5%% across the %d %s.", m, each, within,
        length(per), what[2L]) else sprintf(
        "%d comparisons;%s each p-value is also adjusted for the %d (Holm's method).", m, within, m))
    }

    versions <- list(R = as.character(getRversion()))
    if ("mvt" %in% used_tests) versions$mvtnorm <- as.character(utils::packageVersion("mvtnorm"))
    if (requireNamespace("ggplot2", quietly = TRUE)) versions$ggplot2 <- as.character(utils::packageVersion("ggplot2"))
    sizes <- if (length(unique(counts)) == 1L) sprintf("n = %d samples per group", counts[[1L]]) else
      paste0("n = ", paste(counts, collapse = ", "), " samples")
    against <- if (length(pairs)) "the pairs chosen" else paste("each group against", reference)
    named <- c(welch = "Welch's t-test for two groups",
               fixed = paste0("the fixed point: each blot divided by the geometric mean of its ", reference,
                              " samples, then each other group's log ratios tested against 0 (one-sample t-test)"),
               paired = "the paired t-test on samples matched by their block",
               anova = paste0("one-way ANOVA then ", against),
               blocked = paste0("ANOVA with the samples' blocks, then ", against),
               dunnett = "with Dunnett's test, its p-values and intervals worked out exactly",
               mvt = "where a blot's blocks hold uneven numbers of a group's samples, Dunnett's p-values from the multivariate t distribution (mvtnorm), seeded so every run gives the same",
               tukey = "with Tukey's test")
    said <- named[intersect(names(named), used_tests)]
    methods <- paste0(
      if (blots) "Each protein's band ÷ loading control was compared between the groups sample by sample on the log2 scale (" else
        "Each target's relative expression was compared between the groups sample by sample on the log2 scale (",
      sizes, if (blots) "; lanes of one sample averaged first): " else "; technical replicates averaged first): ",
      paste(said, collapse = "; "), ".",
      if (adjust && m > 1L) sprintf(" P-values were adjusted with Holm's method across all %d comparisons.", m) else "",
      " Fold changes are 2 to the power of the difference of the groups' means on that scale, with available 95% intervals turned back the same way.",
      " Analysed in R ", versions$R, if (!is.null(versions$mvtnorm)) paste0(" with mvtnorm ", versions$mvtnorm) else "", ".")

    if (blots && !is.null(sentence)) {
      each <- if (length(unique(counts)) == 1L) sprintf("%d %s in each group", counts[[1L]], unit) else
        paste0(paste(sprintf("%s %d", names(counts), counts), collapse = ", "), " ", unit)
      sentence <- paste0(sentence, " ", each, "; ", against, ", on log2 values.")
    }
    list(sentence = sentence,
         facts = list(rows = out, checks = checks, r_words = if (length(r_words)) r_words, methods = methods, versions = versions,
                      reference = reference, levels = I(levels), explore_file = explore_file,
                      explore_colours = explore_colours, blocks_used = blocks_used))
  }

  # Doublings labelled as folds: 1, 2, 4, 0.5…
  fold_labels <- function(b) {
    vapply(b, function(x) {
      if (!is.finite(x)) return("")
      f <- 2^x
      if (f >= 1) format(f, trim = TRUE, scientific = FALSE) else format(signif(f, 3), trim = TRUE, scientific = FALSE)
    }, character(1))
  }
  fold_breaks <- function(limits) {
    lo <- floor(limits[1L]); hi <- ceiling(limits[2L])
    step <- max(1, ceiling((hi - lo) / 7))
    seq(lo - (lo %% step), hi, by = step)
  }
  group_factor <- function(groups, s) {
    levels <- qpcr_levels(groups, s$group_levels, s$qpcr$reference)
    factor(groups, levels = levels)
  }
  titled <- function(p, s) {
    title <- figure_text(s, "title")
    if (length(title) && nzchar(title[1L])) p + ggplot2::labs(title = title[1L]) else p
  }
  interval <- function(x) {
    n <- length(x)
    if (n < 2L) return(c(mean(x), NA_real_, NA_real_))
    half <- stats::qt(0.975, n - 1L) * stats::sd(x) / sqrt(n)
    c(mean(x), mean(x) - half, mean(x) + half)
  }

  # The widths of `labels` in points as a figure writes them in `text` (a
  # theme's element), measured on a page that is never kept; the session's
  # own plot stays the current one. (A picture's own device measures the same
  # but leaves its fonts changed for the figure after it.)
  name_widths <- function(labels, text) {
    was <- grDevices::dev.cur()
    grDevices::pdf(NULL)
    mine <- grDevices::dev.cur()
    on.exit({
      grDevices::dev.off(mine)
      if (was > 1L) grDevices::dev.set(was)
    })
    font <- grid::gpar(fontsize = text$size, fontface = text$face)
    suppressWarnings(vapply(as.character(labels), function(label) {
      grid::convertWidth(grid::grobWidth(grid::textGrob(label, gp = font)), "bigpts", valueOnly = TRUE)
    }, numeric(1), USE.NAMES = FALSE))
  }
  # A name on lines of `letters` at most, broken after a space, _ or /.
  break_name <- function(label, letters) {
    pieces <- regmatches(label, gregexpr("^[ _/]+|[^ _/]+[ _/]*", label))[[1L]]
    lines <- ""
    for (piece in pieces) {
      at <- length(lines)
      longer <- paste0(lines[[at]], piece)
      if (nzchar(lines[[at]]) && nchar(trimws(longer)) > letters) lines <- c(lines, piece) else lines[[at]] <- longer
    }
    trimws(lines, "right")
  }
  # `labels` as they are, those wider than `room` points on lines that fit
  # it and are about as long as one another. Nothing is left out: two
  # groups' names may differ only at their ends.
  fold_lines <- function(labels, text, room) {
    labels <- as.character(labels)
    wide <- name_widths(labels, text)
    folded <- vapply(seq_along(labels), function(i) {
      if (wide[[i]] <= room) return(labels[[i]])
      most <- max(8, floor(0.95 * nchar(labels[[i]]) * room / wide[[i]]))
      lines <- length(break_name(labels[[i]], most))
      for (letters in seq(min(most, ceiling(nchar(labels[[i]]) / lines)), most)) {
        said <- break_name(labels[[i]], letters)
        if (length(said) <= lines) break
      }
      paste(said, collapse = "\n")
    }, character(1))
    if (anyDuplicated(folded) && !anyDuplicated(labels)) labels else folded
  }
  # An axis's title or a note on one line while it fits `room` points, else broken
  # between its `parts` first, then as `fold_lines` breaks a name.
  axis_title <- function(parts, text, room) {
    whole <- paste(parts, collapse = " ")
    if (name_widths(whole, text) <= room) whole else paste(fold_lines(parts, text, room), collapse = "\n")
  }
  # A figure's size in points: a paper's, else its own at 200 dots an inch.
  figure_points <- function(render, width, height) {
    paper <- attr(render, "inches")
    72 * if (is.null(paper)) c(width, height) / 200 else paper
  }
  # Draws `p` with the groups' names under each of its `panels`: side by
  # side while they fit, else at an angle, as sample names stand in the
  # other Guides' figures (`plot_theme`), with the room they need at the
  # left and below. `y` is the y axis's title in the parts it can be broken
  # between: it names a group too, and so may `note`, the lines under the
  # figure.
  draw_by_group <- function(p, names, panels, y, render, s, width, height, angled = FALSE, note = NULL) {
    size <- figure_points(render, width, height)
    theme <- plot_theme(legend = "none", s = s)
    text <- ggplot2::calc_element("axis.text.x", theme)
    title <- ggplot2::calc_element("axis.title.y", theme)
    wide <- name_widths(names, text)
    n <- length(names)
    # What stands left of the first panel: the axis's title and its numbers.
    left <- 1.5 * title$size + 2.5 * text$size
    # From one name's middle to the next, `margin` more points at the left.
    each <- function(margin = 0) (size[[1L]] - left - margin - 6 * panels) / panels / (n + 0.2)
    apart <- (wide[-n] + wide[-1L]) / 2 + 0.4 * text$size
    angled <- angled || any(apart > each()) || wide[[1L]] / 2 > left + 0.6 * each() ||
      wide[[n]] / 2 > 0.6 * each() + 5 ||
      (panels > 1L && (wide[[1L]] + wide[[n]]) / 2 + 0.4 * text$size > 1.2 * each() + 6)
    rise <- 0
    if (angled) {
      theme <- plot_theme(angled_x = TRUE, legend = "none", s = s)
      labels <- names
      # Long names take two lines or more where the lines stand clear.
      folded <- fold_lines(names, text, 18 * text$size)
      if (max(lengths(strsplit(folded, "\n", fixed = TRUE))) * 1.1 * text$size < each() * sqrt(0.5)) labels <- folded
      if (!identical(labels, names)) p <- p + ggplot2::scale_x_discrete(labels = stats::setNames(labels, names))
      reach <- name_widths(labels, text) * sqrt(0.5)
      margin <- 0
      for (i in 1:4) margin <- max(margin, reach - left + text$size - each(margin) * (seq_len(n) - 0.4) + 4)
      if (margin > 0) theme <- theme + ggplot2::theme(
        plot.margin = ggplot2::margin(l = margin) + ggplot2::calc_element("plot.margin", theme))
      rise <- max(reach)
      # A figure of its own size grows by what long names take from it.
      if (is.null(attr(render, "inches")) && rise > 5 * text$size) {
        height <- as.integer(height + round((rise - 5 * text$size) * 200 / 72))
        size <- figure_points(render, width, height)
      }
    }
    if (!is.null(note)) {
      # It ends where the panels do: what it has before the left edge.
      font <- ggplot2::calc_element("plot.caption", theme)
      right <- grid::convertWidth(ggplot2::calc_element("plot.margin", theme)[2L], "bigpts", valueOnly = TRUE)
      said <- axis_title(note, font, size[[1L]] - right)
      more <- (lengths(strsplit(said, "\n", fixed = TRUE)) - 1L) * 1.2 * font$size
      # Its other lines are room of their own too, but on a paper.
      if (more > 0 && is.null(attr(render, "inches"))) {
        height <- as.integer(height + round(more * 200 / 72))
        size <- figure_points(render, width, height)
      }
      rise <- rise + more
      p <- p + ggplot2::labs(caption = said)
    }
    # Its title stands on the panel's middle: what it has before the edge.
    y <- axis_title(y, title, size[[2L]] - rise - 3 * text$size)
    render(p + ggplot2::labs(y = y) + theme, width = width, height = height)
  }

  # Each target by group: every sample a dot, the geometric mean a line (or a bar),
  # its 95% interval, on a doubling scale from the reference group's mean,
  # whose own samples keep their spread around 1.
  by_group <- function(tab, s, render) {
    tab <- qpcr_table(tab)
    tab <- tab[is.finite(tab$relative_log2), , drop = FALSE]
    if (!nrow(tab)) fail("No sample has a relative expression to draw.")
    tab$group <- group_factor(tab$group, s)
    tab <- tab[!is.na(tab$group), , drop = FALSE]
    reference <- levels(tab$group)[1L]
    measure <- s$qpcr$measure
    fixed <- isTRUE(s$qpcr$fixed)
    if (!is.null(measure) && fixed && "block" %in% names(tab)) {
      # The fixed point: each blot divided by its reference lanes.
      key <- paste(tab$target, tab$block, sep = "\r")
      at <- tab$group == reference
      centres <- tapply(tab$relative_log2[at], key[at], mean)
      tab$y <- tab$relative_log2 - centres[key]
    } else {
      if (!is.null(measure) && "blot" %in% names(tab) && length(unique(tab$blot)) > 1L) {
        # Several blots: each divided by its own average, so the blots sit
        # on one scale and the reference keeps its spread (section 7).
        tab$relative_log2 <- tab$relative_log2 - stats::ave(tab$relative_log2, tab$target, tab$blot, FUN = mean)
      }
      centres <- tapply(tab$relative_log2[tab$group == reference], tab$target[tab$group == reference], mean)
      tab$y <- tab$relative_log2 - centres[tab$target]
    }
    tab <- tab[is.finite(tab$y), , drop = FALSE]
    targets <- unique(tab$target)
    tab$target <- factor(tab$target, levels = targets)
    means <- do.call(rbind, lapply(split(tab, list(tab$target, tab$group), drop = TRUE), function(r) {
      i <- interval(r$y)
      data.frame(target = r$target[1L], group = r$group[1L], mean = i[1L], low = i[2L], high = i[3L], n = nrow(r))
    }))
    bars <- isTRUE(as.logical(unlist(figure_value(s, "bars"))))
    y <- c(paste0(if (is.null(measure)) "Relative expression" else measure, ","), paste("fold of", reference))
    colours <- group_palette(factor(levels(tab$group), levels = levels(tab$group)), s)
    p <- ggplot2::ggplot(tab, ggplot2::aes(x = group, y = y)) +
      ggplot2::geom_hline(yintercept = 0, linetype = "dashed", colour = "grey60")
    if (bars) {
      p <- p + ggplot2::geom_col(data = means, ggplot2::aes(x = group, y = mean, fill = group),
                                 width = 0.6, alpha = 0.45, inherit.aes = FALSE)
    }
    p <- p + ggplot2::geom_errorbar(data = means[is.finite(means$low), , drop = FALSE],
                                    ggplot2::aes(x = group, ymin = low, ymax = high),
                                    width = 0.12, inherit.aes = FALSE)
    if (!bars) {
      p <- p + ggplot2::geom_errorbar(data = means, ggplot2::aes(x = group, ymin = mean, ymax = mean),
                                      width = 0.5, linewidth = 0.8, inherit.aes = FALSE)
    }
    p <- p + ggplot2::geom_point(ggplot2::aes(fill = group), shape = 21, size = 2.8, stroke = 0.4,
                                 position = ggplot2::position_jitter(width = 0.1, height = 0, seed = 469)) +
      ggplot2::scale_fill_manual(values = colours, guide = "none") +
      ggplot2::facet_wrap(~target, nrow = 1L, scales = "free_y") +
      ggplot2::scale_y_continuous(breaks = fold_breaks, labels = fold_labels,
                                  expand = ggplot2::expansion(mult = c(0.08, 0.18))) +
      ggplot2::labs(x = NULL)
    # The tests' p-values over each target (Holm's when adjusted).
    tests <- if (!is.null(s$qpcr$tests)) get0(s$qpcr$tests, envir = .GlobalEnv, inherits = FALSE)
    if (is.data.frame(tests) && nrow(tests)) {
      tests <- tests[tests$target %in% targets & is.finite(tests$p), , drop = FALSE]
      if (nrow(tests)) {
        adjusted <- "p_adjusted" %in% names(tests) && any(is.finite(tests$p_adjusted))
        top <- tapply(c(tab$y, means$high[is.finite(means$high)]),
                      c(as.character(tab$target), as.character(means$target[is.finite(means$high)])), max)
        span <- tapply(tab$y, as.character(tab$target), function(y) diff(range(y)))
        brackets <- do.call(rbind, lapply(split(tests, tests$target), function(r) {
          t <- r$target[1L]
          step <- max(span[[t]], 1) * 0.12
          at <- top[[t]] + step * seq_len(nrow(r))
          data.frame(target = factor(t, levels = targets),
                     x = match(r$reference, levels(tab$group)), xend = match(r$group, levels(tab$group)),
                     y = at, label = paste("p", vapply(if (adjusted) r$p_adjusted else r$p, function(p) {
                       text <- qpcr_p(p)
                       if (startsWith(text, "<")) text else paste("=", text)
                     }, character(1))))
        }))
        brackets <- brackets[is.finite(brackets$x) & is.finite(brackets$xend), , drop = FALSE]
        if (nrow(brackets)) {
          p <- p + ggplot2::geom_segment(data = brackets, ggplot2::aes(x = x, xend = xend, y = y, yend = y),
                                         inherit.aes = FALSE, linewidth = 0.3) +
            ggplot2::geom_text(data = brackets, ggplot2::aes(x = (x + xend) / 2, y = y, label = label),
                               inherit.aes = FALSE, vjust = -0.3, size = 3)
        }
      }
    }
    n <- unique(means$n)
    unit <- if (is.null(measure)) "samples" else "experiments"
    note <- c(paste0("Dots: ", if (length(n) == 1L && n > 1L) paste(n, unit) else paste("the", unit),
                     if (bars) ". Column" else ". Line", ": the geometric mean.",
                     if (any(is.finite(means$low))) " Whisker: its 95% interval."),
              if (fixed) paste("On each blot the geometric mean of", reference, "is fixed at 1."))
    p <- titled(p, s)
    width <- as.integer(max(1600L, min(3200L, 520L * length(targets) + 300L)))
    draw_by_group(p, levels(tab$group), length(targets), y, render, s, width, 1200L, note = c(note, s$efficiency_note))
    list(facts = list(targets = I(targets), bars = bars))
  }

  # Every fold change with its interval, one row each.
  fold_changes <- function(tab, s, render) {
    tab <- tab[is.finite(tab$doublings), , drop = FALSE]
    if (!nrow(tab)) skip_figure("No fold change to draw.")
    reference <- if (!is.null(s$qpcr$reference)) s$qpcr$reference else tab$reference[1L]
    # With every pair, the same group may be compared to several others.
    common <- all(tab$reference == reference)
    rows <- paste(tab$target, "·", tab$group)
    if (!common) rows <- paste(rows, "against", tab$reference)
    tab$row <- factor(rows, levels = rev(unique(rows)))
    groups <- qpcr_levels(unique(c(reference, tab$group)), s$group_levels, reference)
    colours <- group_palette(factor(groups, levels = groups), s)
    tab$group <- factor(tab$group, levels = groups)
    limits <- range(c(0, tab$doublings, tab$doublings_low, tab$doublings_high), na.rm = TRUE)
    p <- ggplot2::ggplot(tab, ggplot2::aes(x = doublings, y = row)) +
      ggplot2::geom_vline(xintercept = 0, linetype = "dashed", colour = "grey60") +
      ggplot2::geom_errorbar(ggplot2::aes(xmin = doublings_low, xmax = doublings_high), width = 0,
                             linewidth = 0.5, orientation = "y", na.rm = TRUE) +
      ggplot2::geom_point(ggplot2::aes(fill = group), shape = 21, size = 3, stroke = 0.4) +
      ggplot2::scale_fill_manual(values = colours, guide = "none") +
      ggplot2::scale_x_continuous(breaks = fold_breaks(limits), labels = fold_labels,
                                  limits = limits + c(-0.3, 0.3)) +
      ggplot2::labs(y = NULL)
    p <- titled(p, s)
    height <- as.integer(max(1200L, min(2400L, 110L * nrow(tab) + 300L)))
    # Long names keep to half the figure, and the axis's title to its panel.
    theme <- plot_theme(legend = "none", s = s)
    text <- ggplot2::calc_element("axis.text.y", theme)
    across <- figure_points(render, 1600L, height)[[1L]]
    rows <- fold_lines(levels(tab$row), text, across / 2)
    if (!identical(rows, levels(tab$row))) {
      p <- p + ggplot2::scale_y_discrete(labels = stats::setNames(rows, levels(tab$row)))
    }
    room <- across - max(name_widths(rows, text)) - text$size
    x <- axis_title(if (common) c("Fold change against", reference) else "Fold change", ggplot2::calc_element("axis.title.x", theme), room)
    if (!is.null(s$efficiency_note)) {
      font <- ggplot2::calc_element("plot.caption", theme)
      note <- axis_title(s$efficiency_note, font, across - 2 * font$size)
      p <- p + ggplot2::labs(caption = note)
      if (is.null(attr(render, "inches"))) {
        height <- as.integer(height + round(length(strsplit(note, "\n", fixed = TRUE)[[1L]]) * 1.2 * font$size * 200 / 72))
      }
    }
    render(p + ggplot2::labs(x = x) + theme, width = 1600L, height = height)
    list(facts = list(rows = nrow(tab)))
  }

  # Each reference gene's Cq in every sample, by group.
  reference_cq <- function(tab, s, render) {
    tab$mean_cq <- suppressWarnings(as.numeric(tab$mean_cq))
    tab <- tab[is.finite(tab$mean_cq), , drop = FALSE]
    if (!nrow(tab)) skip_figure("No reference gene has a Cq to draw.")
    tab$group <- group_factor(as.character(tab$group), s)
    tab <- tab[!is.na(tab$group), , drop = FALSE]
    genes <- unique(as.character(tab$gene))
    tab$gene <- factor(tab$gene, levels = genes)
    means <- stats::aggregate(mean_cq ~ gene + group, tab, mean)
    colours <- group_palette(factor(levels(tab$group), levels = levels(tab$group)), s)
    p <- ggplot2::ggplot(tab, ggplot2::aes(x = group, y = mean_cq)) +
      ggplot2::geom_errorbar(data = means, ggplot2::aes(ymin = mean_cq, ymax = mean_cq), width = 0.5,
                             linewidth = 0.8) +
      ggplot2::geom_point(ggplot2::aes(fill = group), shape = 21, size = 2.8, stroke = 0.4,
                          position = ggplot2::position_jitter(width = 0.1, height = 0, seed = 469)) +
      ggplot2::scale_fill_manual(values = colours, guide = "none") +
      ggplot2::facet_wrap(~gene, nrow = 1L, scales = "free_y") +
      ggplot2::labs(x = NULL)
    width <- as.integer(max(1600L, min(3200L, 480L * length(genes) + 300L)))
    draw_by_group(p, levels(tab$group), length(genes), "Cq of each sample (mean of its wells)", render, s, width, 1200L,
                  angled = length(levels(tab$group)) > 3L)
    list(facts = list(genes = I(genes)))
  }

  # geNorm's M of each reference gene, with the 0.5 line.
  stability <- function(tab, s, render) {
    tab$m <- suppressWarnings(as.numeric(tab$m))
    tab <- tab[is.finite(tab$m), , drop = FALSE]
    if (nrow(tab) < 3L) skip_figure("geNorm's stability needs three reference genes or more.")
    tab$gene <- factor(tab$gene, levels = tab$gene[order(-tab$m)])
    top <- max(0.6, max(tab$m) * 1.15)
    p <- ggplot2::ggplot(tab, ggplot2::aes(x = gene, y = m)) +
      ggplot2::geom_col(width = 0.6, fill = "#8A93B5") +
      ggplot2::geom_text(ggplot2::aes(label = formatC(m, digits = 2, format = "f")), vjust = -0.4, size = 3.2) +
      ggplot2::geom_hline(yintercept = 0.5, linetype = "dashed", colour = "grey45") +
      ggplot2::annotate("text", x = Inf, y = 0.5, label = "0.5: steady below this line", hjust = 1.05,
                        vjust = -0.5, size = 3, colour = "grey35") +
      ggplot2::scale_y_continuous(limits = c(0, top), expand = ggplot2::expansion(mult = c(0, 0.02))) +
      ggplot2::labs(x = NULL, y = "Stability (geNorm's M): lower is steadier")
    render(p + plot_theme(legend = "none", s = s), width = 1600L, height = 1200L)
    list(facts = list(genes = I(as.character(tab$gene))))
  }

  plots <- c("qpcr_reference_cq", "qpcr_stability", "qpcr_by_group", "qpcr_fold_changes")
  plot <- function(name, tab, s, render) {
    switch(name,
           qpcr_reference_cq = reference_cq(tab, s, render),
           qpcr_stability = stability(tab, s, render),
           qpcr_by_group = by_group(tab, s, render),
           qpcr_fold_changes = fold_changes(tab, s, render))
  }
  list(compare = compare, plots = plots, plot = plot)
}, envir = new.env(parent = env))
