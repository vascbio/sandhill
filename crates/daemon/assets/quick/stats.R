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

  compare_groups <- function(values, design) {
    alternative <- design$alternative %||% "two.sided"
    d <- data.frame(value = as.numeric(values$value), group = as.character(values$group),
                    stringsAsFactors = FALSE)
    if (!is.null(values$block) && identical(design$one_row_is, "experiment")) d$block <- as.character(values$block)
    if (!is.null(values$sample)) d$sample <- as.character(values$sample)
    warnings <- character()
    # Repeats of one sample count as one value: their mean.
    if (identical(design$one_row_is, "repeat") && !is.null(d$sample)) {
      d <- stats::aggregate(value ~ group + sample, data = d, FUN = mean)
    }
    d <- d[is.finite(d$value), , drop = FALSE]
    ratios <- identical(design$compare_as, "ratios")
    if (ratios) {
      if (any(d$value <= 0)) stop("Ratios need every value above zero.")
      d$value <- log2(d$value)
    }
    groups <- design$groups %||% unique(d$group)
    described <- do.call(rbind, lapply(groups, function(g) cbind(group = g, describe(d$value[d$group == g]))))
    k <- length(groups)
    compare <- design$compare %||% "control"
    overall <- overall_row("")[0L, ]
    comparisons <- row("", "")[0L, ]
    test <- design$test %||% "default"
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
        # The overall test only, for now; its pairs come with phase 1.
        m <- with(d, tapply(value, list(block, factor(group, levels = groups)), mean))
        fr <- stats::friedman.test(m)
        overall <- overall_row("Friedman", unname(fr$statistic), unname(fr$parameter), NA, fr$p.value)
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
    # The checks of section 3, on this table (proposals marked).
    n <- described$n
    if (any(n == 1L)) warnings <- c(warnings, "A group has one value: it cannot be tested.")
    if (any(n == 2L)) warnings <- c(warnings, "A group has two values: only a large difference can show.")
    sds <- described$sd[is.finite(described$sd) & described$sd > 0]
    if (length(sds) > 1L && max(sds) > 3 * min(sds))  # proposal: 3 times
      warnings <- c(warnings, "The groups do not vary alike: the largest SD is more than 3 times the smallest.")
    if (any(is.finite(described$sd) & described$sd == 0 & n > 1L))
      warnings <- c(warnings, "A group has no spread (every value the same).")
    list(overall = overall, comparisons = comparisons, groups = described, warnings = warnings,
         ratios = ratios, versions = c(R = as.character(getRversion())))
  }
  list(compare_groups = compare_groups, adjust = adjust, dunnett_p = dunnett_p,
       dunnett_q = dunnett_q)
})
