# Sandhill's statistics engine for groups (docs/design/stats-graphs-plan.md,
# section 3): phase 0's trial, checked against the known answers in
# tests/fixtures/stats-known-answers.json and against the image Guide's
# compare.R. Not loaded by quick.R yet; phase 1 does that.
#
# One input: a long table (value, group, and block when the rows are
# matched, sample when there are repeats) and a design. One output: the
# overall test, one row per comparison, and each group described.
#
# R's own tests, and short tests of Sandhill's own: Dunnett's (exact, from
# the groups' sizes), Games-Howell, Dunnett's T3 and Dunn's. Tukey's is
# R's own studentized range (Tukey-Kramer when the groups differ in size,
# as R's TukeyHSD). No random numbers: the same table always gives the
# same p, and the session's own random numbers are never touched.
# Two-sided always; `alternative` exists only for checks against published
# one-sided answers.

sandhill_stats <- local({
  # Dunnett's distribution for comparisons with one control. Their
  # correlations are lambda_i * lambda_j (one way, or complete blocks), so
  # the chance is an expectation over two shared variables: the control's
  # standardised mean W, at fixed Gauss-Hermite nodes, and the spread S,
  # by R's adaptive integrate. The p integrates the chance of any
  # comparison falling outside, so a small p keeps its digits.
  hermite <- local({
    cache <- list()
    function(n) {
      key <- as.character(n)
      if (is.null(cache[[key]])) {
        J <- matrix(0, n, n)
        i <- seq_len(n - 1L)
        J[cbind(i, i + 1L)] <- sqrt(i)
        J[cbind(i + 1L, i)] <- sqrt(i)
        e <- eigen(J, symmetric = TRUE)
        cache[[key]] <<- list(x = e$values, w = e$vectors[1L, ]^2)
      }
      cache[[key]]
    }
  })
  dunnett_inside <- function(c, lambda, df, two_sided = TRUE, complement = FALSE, tol = 1e-10) {
    h <- hermite(64L)
    r <- sqrt(1 - lambda^2)
    given_s <- function(s) {
      log_in <- matrix(0, length(s), length(h$x))
      for (i in seq_along(lambda)) {
        out <- stats::pnorm(outer(c * s, lambda[i] * h$x, "-") / r[i], lower.tail = FALSE)
        if (two_sided) out <- out + stats::pnorm(outer(-c * s, lambda[i] * h$x, "-") / r[i])
        log_in <- log_in + log1p(-pmin(out, 1))
      }
      drop((if (complement) -expm1(log_in) else exp(log_in)) %*% h$w)
    }
    if (!is.finite(df)) return(given_s(1))
    density <- function(s) 2 * df * s * stats::dchisq(df * s^2, df)
    stats::integrate(function(s) given_s(s) * density(s), 0, Inf, rel.tol = tol, abs.tol = 0,
                     subdivisions = 200L)$value
  }
  dunnett_p <- function(t, lambda, df, alternative) min(1, switch(alternative,
    two.sided = dunnett_inside(abs(t), lambda, df, TRUE, complement = TRUE),
    greater = dunnett_inside(t, lambda, df, FALSE, complement = TRUE),
    less = dunnett_inside(-t, lambda, df, FALSE, complement = TRUE)))
  dunnett_q <- function(lambda, df, two_sided = TRUE, level = 0.95)
    stats::uniroot(function(c) dunnett_inside(c, lambda, df, two_sided, tol = 1e-11) - level,
                   c(0.5, 50), tol = 1e-9)$root
  # lambda from the comparisons' correlations, when they have that form.
  product_lambda <- function(R) {
    m <- nrow(R)
    if (m == 1L) return(0)
    if (m == 2L) return(rep(sqrt(max(R[1L, 2L], 0)), 2L))
    lambda <- vapply(seq_len(m), function(i) {
      jk <- setdiff(seq_len(m), i)[1:2]
      sqrt(R[i, jk[1L]] * R[i, jk[2L]] / R[jk[1L], jk[2L]])
    }, numeric(1))
    fitted <- outer(lambda, lambda)
    diag(fitted) <- 1
    if (all(is.finite(lambda)) && max(abs(fitted - R)) < 1e-9) lambda else NULL
  }

  `%||%` <- function(a, b) if (is.null(a)) b else a

  label <- function(a, b) paste(a, "-", b)

  # Each group described; as ratios, on the doubling (log2) scale the test
  # sees, which phase 1 turns back for the screen.
  describe <- function(v) {
    v <- v[is.finite(v)]
    n <- length(v)
    m <- if (n) mean(v) else NA_real_
    s <- if (n > 1L) stats::sd(v) else NA_real_
    half <- if (n > 1L) stats::qt(0.975, n - 1L) * s / sqrt(n) else NA_real_
    q <- if (n) stats::quantile(v, c(0.25, 0.75), names = FALSE) else c(NA_real_, NA_real_)
    data.frame(n = n, mean = m, sd = s, sem = s / sqrt(n), ci_low = m - half, ci_high = m + half,
               median = if (n) stats::median(v) else NA_real_, q1 = q[1L], q3 = q[2L],
               min = if (n) min(v) else NA_real_, max = if (n) max(v) else NA_real_,
               geometric_mean = if (n && all(v > 0)) exp(mean(log(v))) else NA_real_)
  }

  row <- function(group, against, estimate = NA_real_, se = NA_real_, low = NA_real_, high = NA_real_,
                  statistic = NA_real_, df = NA_real_, p = NA_real_, adjusted = p, test = "", correction = "") {
    data.frame(comparison = label(group, against), group = group, against = against,
               estimate = estimate, se = se, ci_low = low, ci_high = high, statistic = statistic,
               df = df, p = p, p_adjusted = adjusted, test = test, correction = correction,
               stringsAsFactors = FALSE)
  }

  overall_row <- function(test, statistic = NA_real_, df1 = NA_real_, df2 = NA_real_, p = NA_real_) {
    data.frame(test = test, statistic = statistic, df1 = df1, df2 = df2, p = p, stringsAsFactors = FALSE)
  }

  # The pairs a design asks for, as c(group, against): each against the
  # control, every pair (the later group minus the earlier), or chosen pairs.
  pairs_of <- function(design, groups) {
    control <- design$control %||% groups[1L]
    switch(design$compare %||% "control",
      "control" = lapply(setdiff(groups, control), function(g) c(g, control)),
      "every pair" = {
        out <- list()
        for (j in seq_along(groups)) for (i in seq_len(j - 1L)) out[[length(out) + 1L]] <- groups[c(j, i)]
        out
      },
      "pairs" = lapply(design$pairs, function(p) unlist(p)[c(2L, 1L)]),
      list())
  }

  # Holm's, Bonferroni's, Šidák's (single-step) or Benjamini and Hochberg's.
  adjust <- function(p, method = "holm") {
    if (identical(method, "sidak")) return(pmin(1, 1 - (1 - p)^length(p)))
    stats::p.adjust(p, method = switch(method, benjamini_hochberg = "BH", method))
  }

  # Dunnett's, Tukey's or chosen pairs from a linear model on the group
  # means (additive with a block), with the pooled spread.
  model_comparisons <- function(d, groups, pairs, correction, alternative) {
    d$group <- factor(d$group, levels = groups)
    # Centred first: no difference or F changes, and values far from zero
    # with a small spread (NIST's silver) keep their digits.
    d$value <- d$value - mean(d$value)
    blocked <- !is.null(d$block)
    fit <- if (blocked) stats::lm(value ~ 0 + group + factor(block), data = d) else
      stats::lm(value ~ 0 + group, data = d)
    coefs <- names(stats::coef(fit))
    K <- matrix(0, length(pairs), length(coefs))
    for (i in seq_along(pairs)) {
      K[i, match(paste0("group", pairs[[i]][1L]), coefs)] <- 1
      K[i, match(paste0("group", pairs[[i]][2L]), coefs)] <- -1
    }
    est <- drop(K %*% stats::coef(fit))
    V <- K %*% stats::vcov(fit) %*% t(K)
    se <- sqrt(diag(V))
    df <- fit$df.residual
    t <- est / se
    p <- switch(alternative, two.sided = 2 * stats::pt(-abs(t), df), less = stats::pt(t, df),
                greater = stats::pt(t, df, lower.tail = FALSE))
    sides <- function(q) switch(alternative,
      two.sided = cbind(est - q * se, est + q * se), less = cbind(-Inf, est + q * se),
      greater = cbind(est - q * se, Inf))
    if (correction == "dunnett") {
      lambda <- product_lambda(stats::cov2cor(V))
      if (is.null(lambda)) stop("Dunnett's here needs one control and complete blocks.")
      adjusted <- vapply(t, dunnett_p, numeric(1), lambda = lambda, df = df, alternative = alternative)
      ci <- sides(dunnett_q(lambda, df, two_sided = alternative == "two.sided"))
    } else if (correction == "tukey") {
      adjusted <- stats::ptukey(abs(t) * sqrt(2), length(groups), df, lower.tail = FALSE)
      ci <- sides(stats::qtukey(0.95, length(groups), df) / sqrt(2))
    } else {
      adjusted <- adjust(p, correction)
      ci <- sides(stats::qt(if (alternative == "two.sided") 0.975 else 0.95, df))
    }
    out <- do.call(rbind, lapply(seq_along(pairs), function(i) row(
      pairs[[i]][1L], pairs[[i]][2L], estimate = est[i], se = se[i], low = ci[i, 1L], high = ci[i, 2L],
      statistic = t[i], df = df, p = p[i], adjusted = adjusted[i], test = "t", correction = correction)))
    a <- stats::anova(if (blocked) stats::lm(value ~ factor(block) + group, data = d) else
      stats::lm(value ~ group, data = d))
    at <- nrow(a) - 1L
    list(comparisons = out,
         overall = overall_row(if (blocked) "ANOVA with the block" else "One-way ANOVA",
                               a[at, "F value"], a[at, "Df"], a[nrow(a), "Df"], a[at, "Pr(>F)"]))
  }

  # Games-Howell (every pair) and Dunnett's T3 (any set): each pair with its
  # own spread and Welch's degrees of freedom. Games-Howell takes the
  # studentized range for k groups; T3 the studentized maximum modulus for
  # the m comparisons made (Dunnett 1980).
  smm_p <- function(t, m, df) {
    # P(max of m |T| > t), the T sharing one estimate of spread on df.
    f <- function(s) (2 * stats::pnorm(t * s) - 1)^m * 2 * df * s * stats::dchisq(df * s^2, df)
    1 - stats::integrate(f, 0, Inf, rel.tol = 1e-10)$value
  }
  smm_q <- function(m, df, level = 0.95)
    stats::uniroot(function(c) 1 - smm_p(c, m, df) - level, c(0, 50), tol = 1e-10)$root
  unequal_spreads <- function(d, groups, pairs, correction) {
    v <- split(d$value, factor(d$group, levels = groups))
    k <- length(groups)
    do.call(rbind, lapply(pairs, function(p) {
      a <- v[[p[1L]]]; b <- v[[p[2L]]]
      va <- stats::var(a) / length(a); vb <- stats::var(b) / length(b)
      se <- sqrt(va + vb)
      df <- (va + vb)^2 / (va^2 / (length(a) - 1L) + vb^2 / (length(b) - 1L))
      est <- mean(a) - mean(b)
      t <- est / se
      if (correction == "games_howell") {
        adjusted <- stats::ptukey(abs(t) * sqrt(2), k, df, lower.tail = FALSE)
        half <- stats::qtukey(0.95, k, df) / sqrt(2) * se
      } else {
        adjusted <- smm_p(abs(t), length(pairs), df)
        half <- smm_q(length(pairs), df) * se
      }
      row(p[1L], p[2L], estimate = est, se = se, low = est - half, high = est + half, statistic = t,
          df = df, p = 2 * stats::pt(-abs(t), df), adjusted = min(1, adjusted), test = "Welch's t",
          correction = correction)
    }))
  }

  # Dunn's test after Kruskal-Wallis: mean ranks of all values together,
  # with the correction for ties, then the pairs adjusted (Holm's unless
  # asked otherwise). The estimate is the difference in mean ranks.
  dunn <- function(d, groups, pairs, method) {
    r <- rank(d$value)
    n <- length(r)
    ties <- table(r)
    spread <- n * (n + 1) / 12 - sum(ties^3 - ties) / (12 * (n - 1))
    mean_rank <- tapply(r, factor(d$group, levels = groups), mean)
    size <- table(factor(d$group, levels = groups))
    z <- vapply(pairs, function(p) (mean_rank[[p[1L]]] - mean_rank[[p[2L]]]) /
      sqrt(spread * (1 / size[[p[1L]]] + 1 / size[[p[2L]]])), numeric(1))
    p <- 2 * stats::pnorm(-abs(z))
    adjusted <- adjust(p, method)
    do.call(rbind, lapply(seq_along(pairs), function(i) row(
      pairs[[i]][1L], pairs[[i]][2L], estimate = mean_rank[[pairs[[i]][1L]]] - mean_rank[[pairs[[i]][2L]]],
      statistic = z[i], p = p[i], adjusted = adjusted[i], test = "Dunn's z", correction = method)))
  }

  # The values of one group lined up with the control's by block. A block
  # without both is left out here; phase 1 says which (section 3).
  matched <- function(d, g, control) {
    a <- d[d$group == g, , drop = FALSE]
    b <- d[d$group == control, , drop = FALSE]
    keep <- intersect(a$block, b$block)
    list(x = a$value[match(keep, a$block)], y = b$value[match(keep, b$block)])
  }

  two_groups <- function(d, g, control, test, alternative) {
    x <- d$value[d$group == g]
    y <- d$value[d$group == control]
    if (!is.null(d$block)) {
      m <- matched(d, g, control)
      x <- m$x; y <- m$y
    }
    paired <- !is.null(d$block)
    if (test %in% c("mann_whitney", "wilcoxon")) {
      # With the Hodges-Lehmann estimate and its interval, as compare.R gives.
      w <- suppressWarnings(stats::wilcox.test(x, y, paired = paired, alternative = alternative,
                                               conf.int = TRUE))
      return(row(g, control, estimate = unname(w$estimate), low = w$conf.int[1L], high = w$conf.int[2L],
                 statistic = unname(w$statistic), p = w$p.value,
                 test = if (paired) "Wilcoxon signed-rank" else "Mann-Whitney"))
    }
    t <- stats::t.test(x, y, paired = paired, var.equal = identical(test, "student"),
                       alternative = alternative)
    row(g, control, estimate = if (paired) unname(t$estimate) else mean(x) - mean(y),
        se = unname(t$stderr), low = t$conf.int[1L], high = t$conf.int[2L],
        statistic = unname(t$statistic), df = unname(t$parameter), p = t$p.value,
        test = if (paired) "paired t" else if (identical(test, "student")) "Student's t" else "Welch's t")
  }

  # The limit for the warning that groups do not vary alike (Q1086): the
  # largest of the groups' variances over the smallest, at `level`, when
  # every group truly varies alike. Each variance is a chi-square on its
  # degrees of freedom; summing over which group has the smallest gives the
  # exact chance for any sizes (Hartley's maximum F ratio when they are
  # equal). No random numbers.
  spread_limit <- function(dfs, level = 0.95) {
    dfs <- dfs[dfs > 0]
    if (length(dfs) < 2L) return(NA_real_)
    below <- function(x) sum(vapply(seq_along(dfs), function(j) {
      others <- dfs[-j]
      stats::integrate(function(v) {
        out <- stats::dchisq(v * dfs[j], dfs[j]) * dfs[j]
        for (d in others) out <- out * pmax(stats::pchisq(x * v * d, d) - stats::pchisq(v * d, d), 0)
        out
      }, 0, Inf, rel.tol = 1e-8, abs.tol = 0, subdivisions = 1000L, stop.on.error = FALSE)$value
    }, numeric(1)))
    stats::uniroot(function(x) below(x) - level, c(1, 1e7), tol = 1e-8)$root
  }

  # After Friedman's test, each group with the control (or each pair) by the
  # rank sums within each experiment, adjusted (Holm's unless asked; Q1103).
  # The estimate is the difference in mean ranks.
  friedman_pairs <- function(d, groups, pairs, method) {
    m <- with(d, tapply(value, list(block, factor(group, levels = groups)), mean))
    r <- t(apply(m, 1L, rank))
    b <- nrow(r)
    k <- ncol(r)
    mean_rank <- colMeans(r)
    se <- sqrt(k * (k + 1) / (6 * b))
    z <- vapply(pairs, function(p) (mean_rank[[p[1L]]] - mean_rank[[p[2L]]]) / se, numeric(1))
    p <- 2 * stats::pnorm(-abs(z))
    adjusted <- adjust(p, method)
    do.call(rbind, lapply(seq_along(pairs), function(i) row(
      pairs[[i]][1L], pairs[[i]][2L], estimate = mean_rank[[pairs[[i]][1L]]] - mean_rank[[pairs[[i]][2L]]],
      statistic = z[i], p = p[i], adjusted = adjusted[i], test = "rank sums within experiments",
      correction = method)))
  }

  check <- function(kind, level, text) data.frame(kind = kind, level = level, text = text, stringsAsFactors = FALSE)

  compare_groups <- function(values, design) {
    alternative <- design$alternative %||% "two.sided"
    d <- data.frame(value = as.numeric(values$value), group = as.character(values$group),
                    stringsAsFactors = FALSE)
    matched_rows <- identical(design$one_row_is, "experiment") && !is.null(values$block)
    if (matched_rows) d$block <- as.character(values$block)
    if (!is.null(values$sample)) d$sample <- as.character(values$sample)
    checks <- check("", "", "")[0L, ]
    d <- d[is.finite(d$value), , drop = FALSE]
    groups <- design$groups %||% unique(d$group)
    d <- d[d$group %in% groups, , drop = FALSE]
    k <- length(groups)
    # Repeats of one sample count as one value: their mean. Without a
    # column naming the samples, each group is one sample.
    if (identical(design$one_row_is, "repeat")) {
      if (is.null(d$sample)) {
        reps <- table(factor(d$group, levels = groups))
        why <- sprintf("Each group is one sample: its %s are averaged into one value, and one value in a group cannot be tested.",
                       if (length(unique(reps)) == 1L) paste(reps[[1L]], "repeats") else "repeats")
        return(list(can_test = FALSE, why = why, overall = overall_row("")[0L, ], comparisons = row("", "")[0L, ],
                    groups = do.call(rbind, lapply(groups, function(g) cbind(group = g, describe(d$value[d$group == g])))),
                    checks = check("repeats", "warn", why), left_out_blocks = data.frame(block = character(), lacks = character()),
                    ratios = FALSE, spread = NULL))
      }
      d <- stats::aggregate(value ~ group + sample, data = d, FUN = mean)
    }
    # A matched table tests only the experiments with every group (Q1102).
    left_out_blocks <- data.frame(block = character(), lacks = character(), stringsAsFactors = FALSE)
    if (matched_rows) {
      has <- table(factor(d$block, levels = unique(d$block)), factor(d$group, levels = groups))
      gaps <- rownames(has)[apply(has == 0L, 1L, any)]
      for (b in gaps) left_out_blocks <- rbind(left_out_blocks, data.frame(
        block = b, lacks = paste(groups[has[b, ] == 0L], collapse = ", "), stringsAsFactors = FALSE))
      if (length(gaps)) {
        d <- d[!d$block %in% gaps, , drop = FALSE]
        checks <- rbind(checks, check("gap", "warn", sprintf(
          "%s: so %d %s tested, not %d. Type the value if it exists.",
          paste(sprintf("%s has no value for %s", left_out_blocks$block, left_out_blocks$lacks), collapse = "; "),
          length(unique(d$block)), if (length(unique(d$block)) == 1L) "experiment is" else "experiments are", nrow(has))))
      }
    }
    ratios <- identical(design$compare_as, "ratios")
    if (ratios) {
      if (any(d$value <= 0)) stop("Ratios need every value above zero.")
      d$value <- log2(d$value)
    }
    described <- do.call(rbind, lapply(groups, function(g) cbind(group = g, describe(d$value[d$group == g]))))
    n <- described$n
    compare <- design$compare %||% "control"
    overall <- overall_row("")[0L, ]
    comparisons <- row("", "")[0L, ]
    test <- design$test %||% "default"
    if (compare != "describe" && any(n < 2L)) {
      few <- groups[n < 2L]
      why <- sprintf("%s %s fewer than two values: a group needs two to be tested.", paste(few, collapse = ", "),
                     if (length(few) == 1L) "has" else "have")
      return(list(can_test = FALSE, why = why, overall = overall, comparisons = comparisons, groups = described,
                  checks = rbind(checks, check("few", "warn", why)), left_out_blocks = left_out_blocks,
                  ratios = ratios, spread = NULL))
    }
    if (compare == "describe") {
    } else if (compare == "number") {
      mu <- design$number %||% 0
      x <- d$value[d$group == groups[1L]]
      if (test == "wilcoxon") {
        w <- stats::wilcox.test(x, mu = mu, alternative = alternative)
        comparisons <- row(groups[1L], format(mu), statistic = unname(w$statistic), p = w$p.value,
                           test = "Wilcoxon signed-rank")
      } else {
        t <- stats::t.test(x, mu = mu, alternative = alternative)
        comparisons <- row(groups[1L], format(mu), estimate = mean(x) - mu, se = unname(t$stderr),
                           low = t$conf.int[1L], high = t$conf.int[2L], statistic = unname(t$statistic),
                           df = unname(t$parameter), p = t$p.value, test = "one-sample t")
      }
    } else {
      pairs <- pairs_of(design, groups)
      if (k == 2L && !test %in% c("anova", "welch_anova", "kruskal", "friedman")) {
        comparisons <- two_groups(d, pairs[[1L]][1L], pairs[[1L]][2L], test, alternative)
      } else if (test == "kruskal") {
        kw <- stats::kruskal.test(d$value, factor(d$group, levels = groups))
        overall <- overall_row("Kruskal-Wallis", unname(kw$statistic), unname(kw$parameter), NA, kw$p.value)
        comparisons <- dunn(d, groups, pairs, design$correction %||% "holm")
      } else if (test == "friedman") {
        if (is.null(d$block)) stop("Friedman's test needs one experiment in each row.")
        m <- with(d, tapply(value, list(block, factor(group, levels = groups)), mean))
        fr <- stats::friedman.test(m)
        overall <- overall_row("Friedman", unname(fr$statistic), unname(fr$parameter), NA, fr$p.value)
        comparisons <- friedman_pairs(d, groups, pairs, design$correction %||% "holm")
      } else if (test == "welch_anova") {
        w <- stats::oneway.test(value ~ group, data = d, var.equal = FALSE)
        overall <- overall_row("Welch's ANOVA", unname(w$statistic), unname(w$parameter[1L]),
                               unname(w$parameter[2L]), w$p.value)
        correction <- design$correction %||% if (compare == "every pair") "games_howell" else "dunnett_t3"
        if (k > 2L) comparisons <- unequal_spreads(d, groups, pairs, correction)
      } else {
        correction <- design$correction %||% switch(compare, "every pair" = "tukey", "pairs" = "holm", "dunnett")
        fitted <- model_comparisons(d, groups, pairs, correction, alternative)
        overall <- fitted$overall
        comparisons <- fitted$comparisons
      }
    }
    if (ratios && nrow(comparisons)) {
      for (col in c("estimate", "ci_low", "ci_high")) comparisons[[col]] <- 2^comparisons[[col]]
    }
    # The checks of section 3, on this table.
    if (any(n == 2L)) checks <- rbind(checks, check("two", "warn", sprintf(
      "%s %s only two values: only a large difference can show.", paste(groups[n == 2L], collapse = ", "),
      if (sum(n == 2L) == 1L) "has" else "have")))
    spread <- NULL
    v <- described$sd^2
    ok <- is.finite(v) & v > 0
    if (sum(ok) > 1L) {
      limit <- spread_limit(n[ok] - 1L)
      hi <- which(ok)[which.max(v[ok])]
      lo <- which(ok)[which.min(v[ok])]
      spread <- list(largest = groups[hi], smallest = groups[lo], sd_ratio = sqrt(v[hi] / v[lo]),
                     sd_limit = sqrt(limit), sds = stats::setNames(described$sd, groups), alike = v[hi] / v[lo] <= limit)
      if (!spread$alike) {
        sizes <- unique(n[ok])
        size_words <- if (length(sizes) == 1L) sprintf("%d groups of %d", sum(ok), sizes) else sprintf("%d groups of these sizes", sum(ok))
        sd_words <- function(x) format(signif(if (ratios) x else x, 2), trim = TRUE)
        checks <- rbind(checks, check("spread", "warn", sprintf(
          "The groups do not vary alike: %s's values spread %.1f times wider than %s's (SD %s against %s%s). %s that truly vary alike spread more than %.1f times apart only 1 time in 20, and this test assumes one spread for all.",
          groups[hi], spread$sd_ratio, groups[lo], sd_words(described$sd[hi]), sd_words(described$sd[lo]),
          if (ratios) " doublings" else "", size_words, spread$sd_limit)))
      }
    }
    if (any(is.finite(described$sd) & described$sd == 0 & n > 1L))
      checks <- rbind(checks, check("flat", "warn", sprintf(
        "%s has no spread: every value is the same. If each row was divided by its control, compare the ratios with 1 instead, or give the values before dividing.",
        paste(groups[is.finite(described$sd) & described$sd == 0 & n > 1L], collapse = ", "))))
    list(can_test = TRUE, why = "", overall = overall, comparisons = comparisons, groups = described, checks = checks,
         left_out_blocks = left_out_blocks, ratios = ratios, spread = spread,
         versions = c(R = as.character(getRversion())))
  }

  list(compare_groups = compare_groups, adjust = adjust, dunnett_p = dunnett_p,
       dunnett_q = dunnett_q, spread_limit = spread_limit)
})

# Compare Groups as one request (docs/design/stats-graphs-plan.md, phase 1):
# a table of measurements by group, read from its file, tested, drawn, and
# written as values.tsv and comparisons.tsv with a sentence and a methods
# paragraph. It needs only R and, for the figure, ggplot2; the scripts
# Sandhill writes call it outside Sandhill too (section 5).
sandhill_compare <- local({
  `%||%` <- function(a, b) if (is.null(a) || length(a) == 0L) b else a
  NPG <- c("#E64B35", "#4DBBD5", "#00A087", "#3C5488", "#F39B7F", "#8491B4", "#91D1C2", "#DC0000", "#7E6148", "#B09C85")

  # A number as the Guides write it: three significant digits.
  num <- function(x) if (!is.finite(x)) "NA" else
    sub("^-", "−", format(signif(x, 3), big.mark = ",", scientific = FALSE, trim = TRUE, drop0trailing = TRUE))
  # p: two decimals, more when small, "< 0.0001" below that.
  pval <- function(p) if (!is.finite(p)) "NA" else if (p < 1e-4) "< 0.0001" else
    if (p < 0.001) sprintf("%.4f", p) else if (p < 0.01) sprintf("%.3f", p) else sprintf("%.2f", p)
  pword <- function(p) if (is.finite(p) && p < 1e-4) "p < 0.0001" else paste("p =", pval(p))
  stars <- function(p) if (!is.finite(p)) "" else if (p < 1e-4) "****" else if (p < 1e-3) "***" else
    if (p < 0.01) "**" else if (p < 0.05) "*" else "ns"

  # The table as typed: one column for each group, the first column the
  # rows' names when `row_names`. Every cell must be a number or empty:
  # Sandhill never turns text into a number (Q1101).
  # The file's cells as text, its first row the columns' names.
  read_cells <- function(s) {
    ext <- tolower(tools::file_ext(sub("\\.gz$", "", s$table)))
    t <- if (ext %in% c("xlsx", "xls")) {
      as.data.frame(readxl::read_excel(s$table, sheet = s$sheet %||% 1L, col_types = "text", .name_repair = "minimal"),
                    check.names = FALSE, stringsAsFactors = FALSE)
    } else {
      utils::read.table(s$table, sep = if (ext == "csv") "," else "\t", header = TRUE, check.names = FALSE,
                        colClasses = "character", na.strings = character(), quote = if (ext == "csv") "\"" else "",
                        comment.char = "", strip.white = TRUE, fill = TRUE)
    }
    t[] <- lapply(t, function(x) ifelse(is.na(x), "", x))
    t
  }

  read_table <- function(s) {
    t <- read_cells(s)
    names_col <- if (isTRUE(s$row_names)) t[[1L]] else as.character(seq_len(nrow(t)))
    groups <- unlist(s$groups) %||% (if (isTRUE(s$row_names)) names(t)[-1L] else names(t))
    missing <- setdiff(groups, names(t))
    if (length(missing)) stop(sprintf("The table has no column %s.", paste(missing, collapse = ", ")))
    # A cell left out with a reason may hold text ("n.d."): it is kept,
    # marked unused, and never read as a number (Q1101).
    out_rows <- function(g) unlist(lapply(s$left_out, function(o) if (identical(o$group, g)) o$row))
    long <- do.call(rbind, lapply(groups, function(g) {
      cells <- trimws(t[[g]])
      keep <- nzchar(cells)
      value <- suppressWarnings(as.numeric(cells[keep]))
      bad <- which(!is.finite(value) & !(names_col[keep] %in% out_rows(g)))
      if (length(bad)) stop(sprintf("%s, %s: “%s” is not a number. Type a number, or leave it out with a reason.",
                                    names_col[keep][bad[1L]], g, cells[keep][bad[1L]]))
      data.frame(row = names_col[keep], group = rep(g, sum(keep)), value = value, stringsAsFactors = FALSE)
    }))
    long$used <- TRUE
    long$reason <- ""
    for (out in s$left_out) {
      at <- long$row == out$row & long$group == out$group
      long$used[at] <- FALSE
      long$reason[at] <- out$reason %||% ""
    }
    long
  }

  # A table of several measures (Q1129): a column naming the group, one
  # naming the experiment (or none) and a column for each measure, made
  # one row per value. A value left out is keyed by its line in the file
  # and its measure; a cell that isn't a number stops the test (Q1101).
  read_measures <- function(s) {
    t <- read_cells(s)
    gcol <- s$group_column
    bcol <- s$block_column
    measures <- unlist(s$measures)
    missing <- setdiff(c(gcol, bcol, measures), names(t))
    if (length(missing)) stop(sprintf("The table has no column %s.", paste(missing, collapse = ", ")))
    group <- trimws(t[[gcol]])
    block <- if (!is.null(bcol)) trimws(t[[bcol]]) else NULL
    line <- seq_len(nrow(t))
    out_key <- vapply(s$left_out, function(o) paste(o$row, o$measure %||% "", sep = "\r"), "")
    long <- do.call(rbind, lapply(measures, function(m) {
      cells <- trimws(t[[m]])
      keep <- nzchar(cells) & nzchar(group)
      value <- suppressWarnings(as.numeric(cells))
      key <- paste(line, m, sep = "\r")
      bad <- which(keep & !is.finite(value) & !(key %in% out_key))
      if (length(bad)) {
        i <- bad[1L]
        stop(sprintf("%s, %s, %s: “%s” is not a number. Type a number, or leave it out with a reason.",
                     if (!is.null(block)) block[i] else paste("Row", line[i]), group[i], m, cells[i]))
      }
      data.frame(line = line[keep], row = if (!is.null(block)) block[keep] else as.character(line[keep]),
                 group = group[keep], value = value[keep], measure = rep(m, sum(keep)), stringsAsFactors = FALSE)
    }))
    long$used <- is.finite(long$value)
    long$reason <- ""
    for (out in s$left_out) {
      at <- long$line == as.integer(out$row) & long$measure == (out$measure %||% "")
      long$used[at] <- FALSE
      long$reason[at] <- out$reason %||% ""
    }
    long
  }

  # Across several measures: Holm's, or Benjamini and Hochberg's from ten
  # measures (section 3, Q1130).
  across_method <- function(n) if (n >= 10L) "benjamini_hochberg" else "holm"
  across_words <- function(n) if (n >= 10L) "Benjamini and Hochberg's" else "Holm's"
  join_and <- function(x) if (length(x) <= 1L) paste(x) else paste(paste(x[-length(x)], collapse = ", "), "and", x[length(x)])

  the_test <- function(s, k) {
    test <- s$test %||% "default"
    matched <- identical(s$one_row_is, "experiment")
    compare <- s$compare %||% "control"
    switch(test,
      kruskal = "Kruskal-Wallis test, then Dunn's test with Holm's adjustment",
      friedman = "Friedman's test, then the rank sums within each experiment with Holm's adjustment",
      welch_anova = paste0("Welch's ANOVA, then ", if (compare == "every pair") "the Games-Howell test" else "Dunnett's T3 test"),
      mann_whitney = "Mann-Whitney test", wilcoxon = "Wilcoxon signed-rank test", student = "Student's t-test",
      if (k == 2L) (if (matched) "paired t-test" else "Welch's t-test") else paste0(
        if (matched) "ANOVA with the experiment as a block" else "one-way ANOVA", ", then ",
        switch(compare, "every pair" = "Tukey's test (Tukey-Kramer when the groups differ in size)",
               pairs = sprintf("the chosen pairs with %s adjustment", switch(s$correction %||% "holm",
                 bonferroni = "Bonferroni's", sidak = "Šidák's", "Holm's")), "Dunnett's test")))
  }

  # One sentence for each comparison, in plain words.
  sentences <- function(cmp, s, ratios) {
    unit <- if (nzchar(s$unit %||% "")) paste0(" ", s$unit) else ""
    vapply(seq_len(nrow(cmp)), function(i) {
      r <- cmp[i, ]
      p <- r$p_adjusted
      size <- if (!is.finite(r$estimate)) "" else if (ratios) sprintf(" is %s times %s", num(r$estimate), r$against) else
        if (r$test %in% c("Dunn's z", "rank sums within experiments")) sprintf(" differs from %s by %s in mean rank", r$against, num(r$estimate)) else
        sprintf(" is %s%s %s %s", num(abs(r$estimate)), unit, if (r$estimate >= 0) "above" else "below", r$against)
      interval <- if (is.finite(r$ci_low) && is.finite(r$ci_high)) sprintf("95%% interval %s to %s, ", num(r$ci_low), num(r$ci_high)) else ""
      words <- if (nzchar(size)) paste0(r$group, size) else paste(r$group, "against", r$against)
      tail <- if (is.finite(p) && p >= 0.05) sprintf(": by this test it cannot be told from %s", r$against) else ""
      sprintf("%s (%s%s)%s.", words, interval, pword(p), tail)
    }, character(1))
  }

  methods <- function(s, res, long, k, ratios, versions, counts = long, what = NULL) {
    rows <- if (identical(s$one_row_is, "experiment")) sprintf("in %d independent experiments, each with every group",
                                                              length(unique(counts$row[counts$used])))
      else if (identical(s$one_row_is, "repeat")) "as repeats of one sample in each group" else
      sprintf("in %s separate samples", paste(table(factor(counts$group[counts$used], levels = unique(counts$group))), collapse = ", "))
    what <- what %||% (if (is.null(s$values_name)) "The values were" else paste(s$values_name, "was"))
    left <- long[!long$used, , drop = FALSE]
    where <- if (nrow(left) && !is.null(left$measure)) sprintf("%s, %s, %s", left$row, left$group, left$measure) else
      sprintf("%s, %s", left$row, left$group)
    left_words <- if (nrow(left)) paste0(nrow(left), if (nrow(left) == 1L) " value was" else " values were", " left out: ",
                                         paste(sprintf("%s (%s)", where, left$reason), collapse = "; "), ".") else
      "No value was left out."
    gaps <- if (nrow(res$left_out_blocks)) paste0(" ", paste(sprintf("%s was left out of the test because it lacks %s; it shows in the figure.",
                                                                 res$left_out_blocks$block, res$left_out_blocks$lacks), collapse = " ")) else ""
    exact <- if (grepl("Dunnett's test$", the_test(s, k))) " (two-sided; its p-values and intervals worked out exactly, by numerical integration)" else " (two-sided)"
    control <- if ((s$compare %||% "control") == "control") paste(" with", s$control %||% unlist(s$groups)[1L]) else ""
    paste0(what, " measured ", rows, ". Values were compared ", if (ratios) "as ratios (log2)" else "as measured",
           ". Groups were compared", control, " by ", the_test(s, k), exact, ". Figures show every value, ",
           if (middle(s)$line == "median") "the median and the quartiles" else paste("the mean and its",
             switch(middle(s)$bar, sd = "SD", sem = "SEM", "95% confidence interval")), ". ", left_words, gaps, " ",
           paste(sprintf("%s %s", names(versions), versions), collapse = "; "), ".")
  }

  # The line across each group and its bar: the mean with its 95%
  # interval, SD or SEM, or the median with the quartiles. Unless the
  # options say, the median for a rank test (section 4) and the mean
  # otherwise.
  rank_tests <- c("kruskal", "friedman", "mann_whitney", "wilcoxon")
  middle <- function(s) {
    o <- s$options %||% list()
    line <- o$line_at %||% (if ((s$test %||% "") %in% rank_tests) "median" else "mean")
    if (identical(line, "median")) list(line = "median", bar = "quartiles") else list(line = "mean", bar = o$bar %||% "ci")
  }
  middle_words <- function(m) if (m$line == "median") c("the median", "the quartiles") else
    c("the mean", switch(m$bar, sd = "the SD", sem = "the SEM", "its 95% interval"))

  # The figure: every value, the line and the bar the options say, one
  # bracket for each comparison with its p (or stars), the project's
  # colours, plain text (no bold, 2026-12-07). The groups' order and names
  # change the figure only; the table, the test and the words keep the
  # table's own.
  figure <- function(long, res, s) {
    o <- s$options %||% list()
    groups <- unlist(s$groups) %||% unique(long$group)
    used <- long[long$used, , drop = FALSE]
    # Several measures (Q1130): a panel for each, on its own axis; the
    # marks carry the p adjusted across the measures.
    measures <- if (!is.null(used$measure)) unique(long$measure) else NA_character_
    several <- !anyNA(measures)
    ratios <- isTRUE(res$ratios)
    scale <- o$axis %||% (if (ratios) "doubling" else "even")
    tr <- switch(scale, doubling = log2, tenfold = log10, identity)
    back <- switch(scale, doubling = function(x) 2^x, tenfold = function(x) 10^x, identity)
    # Each group keeps its colour whatever the order.
    colours <- unlist(o$colours) %||% stats::setNames(NPG[(seq_along(groups) - 1L) %% length(NPG) + 1L], groups)
    # The order by the mean is the first measure's when there are several.
    first <- if (several) used[used$measure == measures[1L], , drop = FALSE] else used
    means <- vapply(groups, function(g) mean(tr(first$value[first$group == g])), numeric(1))
    groups <- switch(o$order %||% "table", mean_up = groups[order(means)], mean_down = groups[order(-means)], groups)
    names_shown <- unlist(o$names) %||% character()
    shown <- vapply(groups, function(g) if (nzchar(names_shown[g] %||% "") && !is.na(names_shown[g])) names_shown[[g]] else g, "")
    m <- middle(s)
    marks <- o$marks %||% "p"
    cmp_all <- res$comparisons
    p_mark <- if (several) "p_across" else "p_adjusted"
    hidden <- 0L
    panel <- function(mm) {
      u <- if (several) used[used$measure == mm, , drop = FALSE] else used
      u$x <- match(u$group, groups)
      u$x <- u$x + stats::ave(seq_along(u$x), u$group, FUN = function(i) (seq_along(i) - (length(i) + 1) / 2) * 0.05)
      stat <- do.call(rbind, lapply(seq_along(groups), function(i) {
        v <- tr(u$value[u$group == groups[i]])
        n <- length(v)
        if (m$line == "median") {
          q <- stats::quantile(v, c(0.25, 0.5, 0.75), names = FALSE)
          return(data.frame(x = i, mean = back(q[2L]), low = back(q[1L]), high = back(q[3L])))
        }
        mid <- mean(v)
        sdv <- if (n > 1L) stats::sd(v) else 0
        half <- switch(m$bar, sd = sdv, sem = sdv / sqrt(n), if (n > 1L) stats::qt(0.975, n - 1L) * sdv / sqrt(n) else 0)
        data.frame(x = i, mean = back(mid), low = back(mid - half), high = back(mid + half))
      }))
      cmp <- if (several && nrow(cmp_all)) cmp_all[cmp_all$measure == mm, , drop = FALSE] else cmp_all
      # Leave out those above 0.05: only the comparisons below it are
      # marked, and the line under the figure says so.
      if (isTRUE(o$significant_only) && nrow(cmp)) {
        below <- is.finite(cmp[[p_mark]]) & cmp[[p_mark]] < 0.05
        hidden <<- hidden + sum(!below)
        cmp <- cmp[below, , drop = FALSE]
      }
      br <- NULL
      blank <- NULL
      if (nrow(cmp) && marks != "none") {
        top <- tr(max(c(u$value, stat$high)))
        bottom <- tr(min(c(u$value, stat$low)))
        # Panels side by side are shorter: their brackets further apart.
        step <- max((if (several) 0.2 else 0.12) * (top - bottom), 1e-9)
        lab <- if (marks == "stars") vapply(cmp[[p_mark]], stars, "") else vapply(cmp[[p_mark]], pword, "")
        ends <- cbind(match(cmp$against, groups), match(cmp$group, groups))
        br <- data.frame(x = pmin(ends[, 1L], ends[, 2L]) + 0.04, xend = pmax(ends[, 1L], ends[, 2L]) - 0.04, label = lab)
        # The shorter brackets lower, so none crosses another's words; one
        # that overlaps no other on its level shares it.
        br <- br[order(br$xend - br$x, br$x), , drop = FALSE]
        level <- integer(nrow(br))
        for (i in seq_len(nrow(br))) {
          taken <- level[seq_len(i - 1L)][br$x[seq_len(i - 1L)] < br$xend[i] & br$xend[seq_len(i - 1L)] > br$x[i]]
          level[i] <- if (length(taken)) max(taken) + 1L else 1L
        }
        br$y <- back(top + step * level)
        br$tick <- back(top + step * level - step * 0.2)
        # Room above the highest words.
        blank <- data.frame(x = 1, y = back(top + step * (max(level) + 0.75)))
      }
      tag <- function(d) {
        if (several && !is.null(d) && nrow(d)) d$measure <- factor(mm, levels = measures)
        d
      }
      list(used = tag(u), stat = tag(stat), br = tag(br), blank = tag(blank))
    }
    panels <- lapply(if (several) measures else NA_character_, panel)
    gather <- function(what) do.call(rbind, lapply(panels, `[[`, what))
    used <- gather("used")
    stat <- gather("stat")
    br <- gather("br")
    blank <- gather("blank")
    p <- ggplot2::ggplot()
    if (identical(s$one_row_is, "experiment") && !isFALSE(o$join))
      p <- p + ggplot2::geom_line(data = used, ggplot2::aes(x = x, y = value, group = row), colour = "grey62", linewidth = 0.3)
    kind <- o$kind %||% "dots"
    if (kind == "bars")
      p <- p + ggplot2::geom_col(data = stat, ggplot2::aes(x = x, y = mean, fill = groups[x]), alpha = 0.45, width = 0.6, colour = "black", linewidth = 0.3)
    if (kind == "box")
      p <- p + ggplot2::geom_boxplot(data = used, ggplot2::aes(x = match(group, groups), y = value, group = group), width = 0.5, outlier.shape = NA, fill = NA)
    if (kind == "violin")
      p <- p + ggplot2::geom_violin(data = used, ggplot2::aes(x = match(group, groups), y = value, group = group), width = 0.7, fill = NA)
    p <- p +
      ggplot2::geom_errorbar(data = stat, ggplot2::aes(x = x, ymin = low, ymax = high), width = 0.1, linewidth = 0.4) +
      ggplot2::geom_errorbar(data = stat, ggplot2::aes(x = x, ymin = mean, ymax = mean), width = 0.36, linewidth = 0.7) +
      ggplot2::geom_point(data = used, ggplot2::aes(x = x, y = value, fill = group), shape = 21,
                          size = switch(o$dot_size %||% "medium", small = 1.8, large = 3.6, 2.6), stroke = 0.4) +
      ggplot2::scale_fill_manual(values = colours, guide = "none")
    if (!is.null(br) && nrow(br)) {
      p <- p + ggplot2::geom_blank(data = blank, ggplot2::aes(x = x, y = y)) +
        ggplot2::geom_segment(data = br, ggplot2::aes(x = x, xend = xend, y = y, yend = y), linewidth = 0.3) +
        ggplot2::geom_segment(data = br, ggplot2::aes(x = x, xend = x, y = y, yend = tick), linewidth = 0.3) +
        ggplot2::geom_segment(data = br, ggplot2::aes(x = xend, xend = xend, y = y, yend = tick), linewidth = 0.3) +
        ggplot2::geom_text(data = br, ggplot2::aes(x = (x + xend) / 2, y = y, label = label), vjust = -0.4,
                           size = (o$text_size %||% 13) * 0.8 / ggplot2::.pt)
    }
    each <- if (identical(s$one_row_is, "experiment")) "experiment" else "value"
    said <- middle_words(m)
    caption <- sprintf("Dots: every %s%s. Line: %s. Bar: %s.%s%s", each,
                       if (identical(s$one_row_is, "experiment") && !isFALSE(o$join)) ", joined" else "",
                       said[1L], said[2L],
                       if (several && marks != "none") sprintf(" p: adjusted across the %d measures with %s.", length(measures),
                                                               across_words(length(measures))) else "",
                       if (hidden > 0L && marks != "none") " Marked: the comparisons below p = 0.05." else "")
    # Wrapped to the figure's width, so no word runs past its edges.
    per_line <- floor((s$figure$width %||% 5) * 72 / ((o$text_size %||% 13) * 0.75 * 0.55))
    caption <- paste(strwrap(caption, width = max(per_line, 30L)), collapse = "\n")
    p <- p + ggplot2::scale_x_continuous(breaks = seq_along(groups), labels = shown, expand = ggplot2::expansion(add = 0.5)) +
      ggplot2::labs(x = NULL, y = o$axis_name %||% paste0(s$values_name %||% "Value", if (nzchar(s$unit %||% "")) paste0(" (", s$unit, ")") else ""),
                    title = o$title, caption = if (isFALSE(o$caption)) NULL else caption) +
      ggplot2::theme_classic(base_size = o$text_size %||% 13) +
      ggplot2::theme(text = ggplot2::element_text(face = "plain"), plot.title = ggplot2::element_text(face = "plain"),
                     plot.caption = ggplot2::element_text(hjust = 0.5, size = ggplot2::rel(0.75)),
                     strip.background = ggplot2::element_blank(), strip.text = ggplot2::element_text(face = "plain"))
    if (several) p <- p + ggplot2::facet_wrap(ggplot2::vars(measure), scales = "free_y", nrow = 1L)
    if (scale != "even") p <- p + ggplot2::scale_y_continuous(transform = if (scale == "doubling") "log2" else "log10")
    # The axis's ends crop the view and never drop a value from what is
    # drawn (coord_cartesian, not the scale's limits); either may stay
    # automatic. Several measures each keep their own axis.
    ends <- c(o$axis_from %||% NA_real_, o$axis_to %||% NA_real_)
    if (scale != "even") ends[!is.na(ends) & ends <= 0] <- NA_real_
    if (!several && any(!is.na(ends))) p <- p + ggplot2::coord_cartesian(ylim = ends)
    p
  }

  draw <- function(p, f) {
    dir.create(dirname(f$file), recursive = TRUE, showWarnings = FALSE)
    width <- f$width %||% 5
    height <- f$height %||% 4
    dpi <- f$dpi %||% 200
    seed <- get0(".Random.seed", envir = .GlobalEnv, inherits = FALSE)
    on.exit(if (!is.null(seed)) assign(".Random.seed", seed, envir = .GlobalEnv))
    switch(f$format %||% "png",
      # Cairo's PDF writes any letter (the β of IL-1β); R's own PDF
      # device only those of its one-byte encoding.
      pdf = if (capabilities("cairo")) grDevices::cairo_pdf(f$file, width = width, height = height)
            else grDevices::pdf(f$file, width = width, height = height),
      svg = grDevices::svg(f$file, width = width, height = height),
      tiff = {
        if (!capabilities("tiff")) stop("This R cannot write TIFF: save as PDF or PNG.")
        grDevices::tiff(f$file, width = round(width * dpi), height = round(height * dpi), res = dpi, compression = "lzw",
                        type = if (capabilities("cairo")) "cairo" else getOption("bitmapType"))
      },
      grDevices::png(f$file, width = round(width * dpi), height = round(height * dpi), res = dpi,
                     type = if (capabilities("cairo")) "cairo" else getOption("bitmapType")))
    device <- grDevices::dev.cur()
    tryCatch(print(p), finally = grDevices::dev.off(device))
    invisible(f$file)
  }

  # Several measures in one table (Q1129, Q1130): each measure tested as
  # one table would be, the same test for all; the comparisons put
  # together with a Measure column and each p adjusted across them
  # (p_across); one figure with a panel for each.
  run_measures <- function(s) {
    long <- read_measures(s)
    measures <- unlist(s$measures)
    groups <- unlist(s$groups) %||% unique(long$group)
    k <- length(groups)
    design <- list(groups = groups, compare = s$compare %||% "control", control = s$control %||% groups[1L],
                   pairs = s$pairs, one_row_is = s$one_row_is %||% "sample", compare_as = s$compare_as %||% "differences",
                   test = s$test, correction = s$correction)
    per <- lapply(measures, function(m) {
      used <- long[long$used & long$measure == m, , drop = FALSE]
      sandhill_stats$compare_groups(list(value = used$value, group = used$group, block = used$row), design)
    })
    names(per) <- measures
    ratios <- isTRUE(per[[1L]]$ratios)
    across <- across_method(length(measures))
    tag <- function(d, m) if (!is.null(d) && nrow(d)) cbind(measure = m, d, stringsAsFactors = FALSE) else NULL
    cmp <- do.call(rbind, lapply(measures, function(m) tag(per[[m]]$comparisons, m)))
    if (is.null(cmp)) cmp <- data.frame()
    if (nrow(cmp)) {
      cmp$p_across <- NA_real_
      ok <- is.finite(cmp$p_adjusted)
      cmp$p_across[ok] <- sandhill_stats$adjust(cmp$p_adjusted[ok], across)
    }
    versions <- c(R = as.character(getRversion()))
    if (requireNamespace("ggplot2", quietly = TRUE)) versions <- c(versions, ggplot2 = as.character(utils::packageVersion("ggplot2")))
    if (!is.null(s$sandhill)) versions <- c(versions, Sandhill = s$sandhill)
    # The sentences carry the p across the measures, as the figure does.
    if (nrow(cmp)) {
      said <- cmp
      said$p_adjusted <- said$p_across
      cmp$sentence <- sentences(said, s, ratios)
    }
    out <- s$output
    if (!is.null(out)) {
      dir.create(out, recursive = TRUE, showWarnings = FALSE)
      utils::write.table(long[, c("measure", "line", "row", "group", "value", "used", "reason")], file.path(out, "values.tsv"),
                         sep = "\t", row.names = FALSE, quote = FALSE)
      utils::write.table(cmp, file.path(out, "comparisons.tsv"), sep = "\t", row.names = FALSE, quote = FALSE)
    }
    can <- vapply(per, function(r) isTRUE(r$can_test), logical(1))
    why <- if (all(can)) "" else paste(sprintf("%s: %s", measures[!can], vapply(per[!can], function(r) r$why %||% "", "")), collapse = " ")
    figures <- list()
    if (all(can) && !is.null(s$figure) && requireNamespace("ggplot2", quietly = TRUE)) {
      draw(figure(long, list(ratios = ratios, comparisons = cmp), s), s$figure)
      figures <- list(list(file = s$figure$relative %||% s$figure$file,
                           label = s$figure$label %||% paste(s$values_name %||% join_and(measures), "by group")))
    }
    sentence <- if (!all(can)) why else paste(vapply(measures, function(m) {
      paste0(m, ": ", paste(cmp$sentence[cmp$measure == m], collapse = " "))
    }, ""), collapse = " ")
    overall <- {
      parts <- vapply(measures, function(m) {
        o <- per[[m]]$overall
        if (!nrow(o)) return("")
        stat_name <- if (o$test == "Kruskal-Wallis") "Kruskal-Wallis chi-square" else if (o$test == "Friedman") "Friedman chi-square" else "F"
        sprintf("%s %s%s = %s, %s", m, stat_name, if (is.finite(o$df2)) sprintf("(%s, %s)", num(o$df1), num(o$df2)) else sprintf("(%s)", num(o$df1)),
                num(o$statistic), pword(o$p))
      }, "")
      parts <- parts[nzchar(parts)]
      if (length(parts)) sprintf("Among the %d groups: %s.", k, paste(parts, collapse = "; ")) else ""
    }
    # Empty lists stay lists (never null) for the app.
    gather <- function(what) do.call(rbind, lapply(measures, function(m) tag(per[[m]][[what]], m))) %||% data.frame()
    checks <- do.call(rbind, lapply(measures, function(m) {
      ck <- per[[m]]$checks
      if (is.null(ck) || !nrow(ck)) return(NULL)
      ck$text <- paste0(m, ": ", ck$text)
      ck
    })) %||% data.frame()
    first <- long[long$measure == measures[1L], , drop = FALSE]
    what <- paste(join_and(measures), if (nzchar(s$values_name %||% "")) paste0("(", s$values_name, ")") else "", "were")
    what <- gsub("  +", " ", what)
    methods_text <- paste0(methods(s, per[[1L]], long, k, ratios, versions, counts = first, what = what),
                           sprintf(" Each of the %d measures was compared alike, and the p-values of all %d comparisons were adjusted across the measures with %s method.",
                                   length(measures), nrow(cmp), across_words(length(measures))))
    list(can_test = all(can), why = why,
         test = paste0("For each measure, ", the_test(s, k), "; ", across_words(length(measures)), " across the measures"),
         sentence = sentence, overall = overall, comparisons = cmp, groups = gather("groups"), checks = checks,
         spread = NULL, left_out_blocks = gather("left_out_blocks"), left_out = long[!long$used, c("measure", "line", "row", "group", "reason")],
         methods = methods_text, figures = figures, versions = as.list(versions), measures = measures, across = across)
  }

  run <- function(s) {
    if (length(unlist(s$measures))) return(run_measures(s))
    long <- read_table(s)
    groups <- unlist(s$groups) %||% unique(long$group)
    used <- long[long$used, , drop = FALSE]
    design <- list(groups = groups, compare = s$compare %||% "control", control = s$control %||% groups[1L],
                   pairs = s$pairs, one_row_is = s$one_row_is %||% "sample", compare_as = s$compare_as %||% "differences",
                   test = s$test, correction = s$correction)
    values <- list(value = used$value, group = used$group, block = used$row)
    res <- sandhill_stats$compare_groups(values, design)
    k <- length(groups)
    ratios <- isTRUE(res$ratios)
    cmp <- res$comparisons
    versions <- c(R = as.character(getRversion()))
    if (requireNamespace("ggplot2", quietly = TRUE)) versions <- c(versions, ggplot2 = as.character(utils::packageVersion("ggplot2")))
    if (!is.null(s$sandhill)) versions <- c(versions, Sandhill = s$sandhill)
    if (nrow(cmp)) cmp$sentence <- sentences(cmp, s, ratios)
    out <- s$output
    if (!is.null(out)) {
      dir.create(out, recursive = TRUE, showWarnings = FALSE)
      utils::write.table(long[, c("row", "group", "value", "used", "reason")], file.path(out, "values.tsv"), sep = "\t",
                         row.names = FALSE, quote = FALSE)
      utils::write.table(cmp, file.path(out, "comparisons.tsv"), sep = "\t", row.names = FALSE, quote = FALSE)
    }
    figures <- list()
    if (res$can_test && !is.null(s$figure) && requireNamespace("ggplot2", quietly = TRUE)) {
      draw(figure(long, res, s), s$figure)
      figures <- list(list(file = s$figure$relative %||% s$figure$file, label = s$figure$label %||% paste(s$values_name %||% "Values", "by group")))
    }
    sentence <- if (!res$can_test) res$why else paste(cmp$sentence, collapse = " ")
    overall <- if (nrow(res$overall)) sprintf("Among the %d groups: %s%s, %s.", k,
      if (res$overall$test == "Kruskal-Wallis") "Kruskal-Wallis chi-square" else if (res$overall$test == "Friedman") "Friedman chi-square" else "F",
      if (is.finite(res$overall$df2)) sprintf("(%s, %s) = %s", num(res$overall$df1), num(res$overall$df2), num(res$overall$statistic)) else
        sprintf("(%s) = %s", num(res$overall$df1), num(res$overall$statistic)), pword(res$overall$p)) else ""
    list(can_test = res$can_test, why = res$why, test = the_test(s, k), sentence = sentence, overall = overall,
         comparisons = cmp, groups = res$groups, checks = res$checks, spread = res$spread,
         left_out_blocks = res$left_out_blocks, left_out = long[!long$used, c("row", "group", "reason")],
         methods = methods(s, res, long, k, ratios, versions), figures = figures, versions = as.list(versions))
  }

  list(run = run, figure = figure, draw = draw, pval = pval)
})

# For scripts: Compare Groups with named arguments, as Script and
# Methods… writes them (section 5). It writes into results/redrawn/ unless
# told otherwise, never over what Sandhill saved.
compare_groups <- function(table, groups = NULL, one_row_is = "sample", compare_with = NULL, compare_as = "differences",
                           test = NULL, comparisons = NULL, left_out = NULL, row_names = TRUE, values_name = NULL, unit = NULL,
                           kind = "dots", bar = "95% interval", marks = "p", colours = NULL, text_size = 13, axis = "even",
                           axis_name = NULL, title = NULL, caption = TRUE, join = TRUE, dot_size = "medium",
                           line_at = NULL, marks_below_0.05_only = FALSE, axis_from = NULL, axis_to = NULL,
                           order = "table", names = NULL, measures = NULL, group_column = NULL, block_column = NULL,
                           output = "results/redrawn",
                           file = NULL, width_mm = 89, height_mm = 70, dpi = 600) {
  every <- identical(compare_with, "every pair")
  s <- list(table = table, groups = groups, row_names = row_names, one_row_is = one_row_is,
            compare = if (every) "every pair" else if (is.list(compare_with)) "pairs" else "control",
            control = if (is.character(compare_with) && !every) compare_with else NULL,
            pairs = if (is.list(compare_with)) compare_with else NULL, compare_as = compare_as,
            test = if (identical(test, "default")) NULL else test, correction = comparisons, left_out = left_out,
            values_name = values_name, unit = unit, output = output, measures = measures, group_column = group_column,
            block_column = block_column,
            options = list(kind = kind, bar = switch(bar, "SD" = "sd", "SEM" = "sem", "ci"), marks = marks, colours = colours,
                           text_size = text_size, axis = axis, axis_name = axis_name, title = title, caption = caption, join = join,
                           dot_size = dot_size, line_at = line_at, significant_only = marks_below_0.05_only,
                           axis_from = axis_from, axis_to = axis_to, order = order, names = names))
  if (!is.null(file)) s$figure <- list(file = file, format = tolower(tools::file_ext(file)), width = width_mm / 25.4,
                                       height = height_mm / 25.4, dpi = dpi)
  result <- sandhill_compare$run(s)
  if (!result$can_test) message(result$why) else message(result$sentence)
  invisible(result)
}
