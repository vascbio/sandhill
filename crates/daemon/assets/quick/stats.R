# Sandhill's statistics engine for groups, checked against known answers.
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

  # Dunnett's for correlations without that form (a mixed model, a blot
  # with several samples of a group): the multivariate t from mvtnorm (the
  # Statistics kit) with a fixed seed, the session's random numbers put
  # back, so the same table gives the same p. NULL when
  # mvtnorm is missing.
  with_seed <- function(expr) {
    had <- exists(".Random.seed", envir = .GlobalEnv, inherits = FALSE)
    old <- if (had) get(".Random.seed", envir = .GlobalEnv, inherits = FALSE)
    on.exit(if (had) assign(".Random.seed", old, envir = .GlobalEnv) else
      if (exists(".Random.seed", envir = .GlobalEnv, inherits = FALSE)) rm(".Random.seed", envir = .GlobalEnv))
    set.seed(20261209L, kind = "Mersenne-Twister", normal.kind = "Inversion", sample.kind = "Rejection")
    force(expr)
  }
  dunnett_any <- function(t, R, df) {
    lambda <- product_lambda(R)
    if (!is.null(lambda)) return(list(p = vapply(t, dunnett_p, numeric(1), lambda = lambda, df = df, alternative = "two.sided"),
                                      q = dunnett_q(lambda, df), exact = TRUE))
    if (!requireNamespace("mvtnorm", quietly = TRUE)) return(NULL)
    m <- length(t)
    with_seed(list(
      p = vapply(t, function(x) min(1, max(0, 1 - mvtnorm::pmvt(lower = rep(-abs(x), m), upper = rep(abs(x), m), corr = R,
                                                                     df = as.integer(round(df)), abseps = 1e-6)[1L])), numeric(1)),
      q = mvtnorm::qmvt(0.95, tail = "both.tails", corr = R, df = as.integer(round(df)), abseps = 1e-6)$quantile,
      exact = FALSE))
  }

  # ---- What can't be worked out ---------------------------------------------
  # A model or a test that R can't finish: said in
  # plain words, what happened first, then that nothing was calculated or
  # put in its place, then what one can do; R's own words go beside them in
  # `r_words`. Nothing here tries another test.
  no_answer <- function(why, r_words, needs = NULL) stop(structure(class = c(needs, "sandhill_no_answer", "error", "condition"),
    list(message = why, call = NULL, r_words = gsub("\\s*\n\\s*", " ", trimws(r_words)))))
  NOTHING <- "No p-value or interval was calculated, and no other test was used instead."
  AS_MEASURED <- "Look whether some values were copied or worked out from others, and enter them as they were measured, with all their decimals."
  # R's own test or model in `expr`; `why`: the words when it stops.
  tried <- function(expr, why) tryCatch(expr, sandhill_no_answer = function(e) stop(e), error = function(e) no_answer(why(), conditionMessage(e)))
  # Whether `rhs` gives every value exactly though it could have missed, so
  # nothing is left to measure a difference against.
  exact_fit <- function(d, rhs) {
    d$value <- d$value - mean(d$value)
    fit <- stats::lm(stats::as.formula(paste("value ~", rhs)), data = d)
    stats::df.residual(fit) > 0 && sum(stats::resid(fit)^2) <= 1e-20 * sum(d$value^2)
  }
  # A test's words. `same`: what is the same everywhere, when that is why.
  no_test <- function(test, same) paste(test, "can't be worked out for these values.",
    if (nzchar(same)) paste0(same, ", so there is no scatter to hold a difference against.") else "R stopped before it reached an answer.",
    NOTHING, if (nzchar(same)) AS_MEASURED else "Look for a value typed in the wrong place.")
  same_values <- function(d) if (length(unique(d$value)) == 1L) "Every value is the same" else
    if (!is.null(d$block) && exact_fit(d, "group + block")) "Every experiment changes in exactly the same way" else
    if (is.null(d$block) && exact_fit(d, "group")) "The values of each group are all the same" else ""
  # A model that leaves no scatter: R fits it all the same, or its mixed
  # model stops or not by the last digit, and the p-value is made of the
  # numbers' rounding. R's t-test stops here by itself.
  need_scatter <- function(test, same, d, rhs) if (exact_fit(d, rhs)) no_answer(no_test(test, same), fit_said(d, rhs))
  # What R itself says of such a fit: its scatter, and its warning if any.
  fit_said <- function(d, rhs) {
    form <- paste("value ~", rhs)
    warned <- character()
    s <- withCallingHandlers(summary(stats::lm(stats::as.formula(form), data = d)),
                             warning = function(w) { warned <<- c(warned, conditionMessage(w)); invokeRestart("muffleWarning") })
    scatter <- grep("^Residual standard error", utils::capture.output(print(s)), value = TRUE)
    paste(c(sprintf("lm(%s): %s", form, trimws(scatter)), warned), collapse = "; ")
  }
  # The words of a mixed model that R can't finish. `own`: what has its own
  # level in it; `next_step`: what one can do on the page.
  no_model <- function(own, next_step) paste("The mixed model could not be fitted to these values.",
    sprintf("R found no answer for how much the %s differ from each other.", own), NOTHING, next_step)
  need_mvtnorm <- function() no_answer(paste("Dunnett's test here needs the Statistics kit: get it in R and Python.", NOTHING,
    "Every pair with every other needs only R."), tryCatch({ loadNamespace("mvtnorm"); "" }, error = conditionMessage), "sandhill_needs_mvtnorm")

  # Contrasts of groups from a model's coefficients in treatment coding
  # (`prefix` then the level; the first level is the baseline), with the
  # comparisons' correction. `k_tukey`: how many means Tukey's ranges over.
  contrasts_of <- function(beta, V, levels, pairs, prefix, df, correction, k_tukey = length(levels)) {
    coefs <- names(beta)
    K <- matrix(0, length(pairs), length(coefs))
    at <- function(g) if (identical(g, levels[1L])) NA_integer_ else match(paste0(prefix, g), coefs)
    for (i in seq_along(pairs)) {
      a <- at(pairs[[i]][1L]); b <- at(pairs[[i]][2L])
      if (!is.na(a)) K[i, a] <- K[i, a] + 1
      if (!is.na(b)) K[i, b] <- K[i, b] - 1
    }
    est <- drop(K %*% beta)
    Vc <- K %*% V %*% t(K)
    se <- sqrt(diag(Vc))
    t <- est / se
    p <- 2 * stats::pt(-abs(t), df)
    exact <- TRUE
    if (correction == "dunnett") {
      d <- dunnett_any(t, stats::cov2cor(Vc), df)
      if (is.null(d)) need_mvtnorm()
      adjusted <- d$p
      half <- d$q * se
      exact <- d$exact
    } else if (correction == "tukey") {
      adjusted <- stats::ptukey(abs(t) * sqrt(2), k_tukey, df, lower.tail = FALSE)
      half <- stats::qtukey(0.95, k_tukey, df) / sqrt(2) * se
    } else {
      adjusted <- adjust(p, correction)
      half <- stats::qt(0.975, df) * se
    }
    out <- do.call(rbind, lapply(seq_along(pairs), function(i) row(
      pairs[[i]][1L], pairs[[i]][2L], estimate = est[i], se = se[i], low = est[i] - half[i], high = est[i] + half[i],
      statistic = t[i], df = df, p = p[i], adjusted = adjusted[i], test = "t", correction = correction)))
    attr(out, "exact") <- exact
    out
  }

  # The mixed model: nlme's, by REML, its degrees of freedom
  # nlme's own for small samples. `random`: "block" (each experiment's own
  # level: a matched table with a gap), "sample" (each sample's own level:
  # the image Guide's fields), or "nested" (each experiment's culture
  # inside its experiment: wells, repeats inside samples).
  mixed_comparisons <- function(d, groups, pairs, correction, random) {
    d$group <- factor(d$group, levels = groups)
    d$value <- d$value - mean(d$value)
    d$block <- factor(d$block %||% d$sample)
    if (random == "nested") d$cell <- factor(paste(d$block, d$group, sep = "\r"))
    form <- switch(random, nested = list(block = ~1, cell = ~1), ~ 1 | block)
    need_scatter("The mixed model",
      if (random == "sample") "The values of each group are all the same" else "Every experiment changes in exactly the same way",
      d, if (random == "sample") "group" else "group + block")
    fit <- tried(nlme::lme(value ~ group, random = form, data = d, method = "REML", na.action = stats::na.omit), function() {
      if (random == "nested") return(no_model("experiments and their cultures",
        "The suggested test in Change… averages each experiment's wells first, and needs no such model."))
      if (random == "sample") return(no_model("samples",
        "Comparing one mean for each sample, in Change…, needs no such model."))
      # A table with an experiment in each row: with a gap, or picked.
      has <- table(d$block, d$group)
      gaps <- rownames(has)[apply(has == 0L, 1L, any)]
      no_model("experiments",
        if (!length(gaps)) "The suggested test in Change… needs no such model." else
          if (nrow(has) - length(gaps) < 2L) "Type the missing values if they exist, or add experiments that have every group." else sprintf(
            "Type the missing value if it exists, or leave out the rest of %s: the experiments that have every group are then compared without this model.",
            paste(gaps, collapse = ", ")))
    })
    a <- nlme::anova.lme(fit)
    df <- a["group", "denDF"]
    cmp <- contrasts_of(nlme::fixef(fit), stats::vcov(fit), groups, pairs, "group", df, correction)
    list(comparisons = cmp, overall = overall_row("Mixed model", a["group", "F-value"], a["group", "numDF"], df,
                                                   a["group", "p-value"]),
         exact = attr(cmp, "exact"))
  }

  label <- function(a, b) paste(a, "-", b)

  # Each group described; as ratios, on the doubling (log2) scale the test
  # sees, which is turned back for the screen.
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
    switch(design[["compare"]] %||% "control",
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
    need_scatter("The ANOVA", same_values(d), d, if (blocked) "group + block" else "group")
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
      if (!is.null(lambda)) {
        adjusted <- vapply(t, dunnett_p, numeric(1), lambda = lambda, df = df, alternative = alternative)
        ci <- sides(dunnett_q(lambda, df, two_sided = alternative == "two.sided"))
      } else {
        # Blocks that hold some groups more than once (a blot): the
        # comparisons' correlations have no simple form.
        general <- if (alternative == "two.sided") dunnett_any(t, stats::cov2cor(V), df)
        if (is.null(general)) need_mvtnorm()
        adjusted <- general$p
        ci <- sides(general$q)
      }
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
  # without both is left out here; the result says which.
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

  # The limit for the warning that groups do not vary alike: the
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
  # rank sums within each experiment, adjusted (Holm's unless asked).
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
    matched_rows <- (design$one_row_is %||% "sample") %in% c("experiment", "well") && !is.null(values$block)
    if (matched_rows) d$block <- as.character(values$block)
    if (!is.null(values$sample)) d$sample <- as.character(values$sample)
    checks <- check("", "", "")[0L, ]
    d <- d[is.finite(d$value), , drop = FALSE]
    groups <- design$groups %||% unique(d$group)
    d <- d[d$group %in% groups, , drop = FALSE]
    k <- length(groups)
    test <- design$test %||% "default"
    mixed <- NULL
    # Wells inside experiments: averaged into their experiment
    # first, so the experiments are what the test counts; every well with
    # each experiment's culture as a grouping is the mixed model, asked for.
    wells <- identical(design$one_row_is, "well")
    if (wells && test != "mixed") {
      d <- stats::aggregate(value ~ group + block, data = d, FUN = mean)
    } else if (wells) {
      mixed <- "nested"
    }
    if (test == "mixed" && is.null(mixed)) mixed <- if (!is.null(d$sample)) "sample" else if (matched_rows) "block" else NULL
    if (test == "mixed" && is.null(mixed)) stop("The mixed model needs the samples or experiments named.")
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
    mixed_correction <- function(compare) design$correction %||% switch(compare, "every pair" = "tukey", "pairs" = "holm", "dunnett")
    # A matched table with a gap: with the Statistics kit in R, the mixed
    # model keeps every value; without it, only the experiments
    # with every group are tested, and the kit is offered. Picked by hand,
    # the model says the same of a gap.
    left_out_blocks <- data.frame(block = character(), lacks = character(), stringsAsFactors = FALSE)
    gap_mixed <- FALSE
    if (matched_rows && (is.null(mixed) || mixed == "block")) {
      picked <- !is.null(mixed)
      has <- table(factor(d$block, levels = unique(d$block)), factor(d$group, levels = groups))
      gaps <- rownames(has)[apply(has == 0L, 1L, any)]
      lacks <- vapply(gaps, function(b) paste(groups[has[b, ] == 0L], collapse = ", "), "")
      said <- paste(sprintf("%s has no value for %s", gaps, lacks), collapse = "; ")
      complete <- nrow(has) - length(gaps)
      # The kit's nlme; and its mvtnorm where these gaps make Dunnett's need
      # it, which the model itself tells.
      needs_mvtnorm <- function() {
        if (identical(design$compare_as, "ratios")) d$value <- suppressWarnings(log2(d$value))
        tryCatch({ mixed_comparisons(d, groups, pairs_of(design, groups), mixed_correction(design[["compare"]] %||% "control"), "block"); FALSE },
                 sandhill_needs_mvtnorm = function(e) TRUE, error = function(e) FALSE)
      }
      kit <- picked || requireNamespace("nlme", quietly = TRUE) &&
        (!length(gaps) || requireNamespace("mvtnorm", quietly = TRUE) || !needs_mvtnorm())
      if (length(gaps) && (picked || test == "default" && complete >= 1L && kit)) {
        mixed <- "block"
        gap_mixed <- TRUE
        checks <- rbind(checks, check("gap_mixed", "ok", sprintf(
          "%s. The mixed model uses every value there is, so %s other values still count: %d values from %d experiments.",
          said, if (length(gaps) == 1L) paste0(gaps, "'s") else "their", nrow(d), nrow(has))))
      } else if (length(gaps)) {
        for (b in gaps) left_out_blocks <- rbind(left_out_blocks, data.frame(block = b, lacks = lacks[[b]], stringsAsFactors = FALSE))
        d <- d[!d$block %in% gaps, , drop = FALSE]
        checks <- rbind(checks, check("gap", "warn", sprintf(
          "%s: so %d %s tested, not %d. Type the value if it exists%s.",
          said, length(unique(d$block)), if (length(unique(d$block)) == 1L) "experiment is" else "experiments are", nrow(has),
          if (kit) "" else ", or get the Statistics kit in R and Python: its mixed model keeps every value")))
      }
    }
    ratios <- identical(design$compare_as, "ratios")
    if (ratios) {
      if (any(d$value <= 0)) stop("Ratios need every value above zero.")
      d$value <- log2(d$value)
    }
    described <- do.call(rbind, lapply(groups, function(g) cbind(group = g, describe(d$value[d$group == g]))))
    n <- described$n
    compare <- design[["compare"]] %||% "control"
    overall <- overall_row("")[0L, ]
    comparisons <- row("", "")[0L, ]
    exact <- TRUE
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
        w <- tried(stats::wilcox.test(x, mu = mu, alternative = alternative), function() no_test("Wilcoxon's signed-rank test", same_values(d)))
        comparisons <- row(groups[1L], format(mu), statistic = unname(w$statistic), p = w$p.value,
                           test = "Wilcoxon signed-rank")
      } else {
        t <- tried(stats::t.test(x, mu = mu, alternative = alternative), function() no_test("The one-sample t-test", same_values(d)))
        comparisons <- row(groups[1L], format(mu), estimate = mean(x) - mu, se = unname(t$stderr),
                           low = t$conf.int[1L], high = t$conf.int[2L], statistic = unname(t$statistic),
                           df = unname(t$parameter), p = t$p.value, test = "one-sample t")
      }
    } else {
      pairs <- pairs_of(design, groups)
      two_name <- switch(test, mann_whitney = "The Mann-Whitney test", wilcoxon = "Wilcoxon's signed-rank test", student = "Student's t-test",
                         if (is.null(d$block)) "Welch's t-test" else "The paired t-test")
      if (!is.null(mixed)) {
        if (!requireNamespace("nlme", quietly = TRUE)) stop("The mixed model needs nlme: get the Statistics kit in R and Python.")
        correction <- mixed_correction(compare)
        fitted <- mixed_comparisons(d, groups, pairs, correction, mixed)
        overall <- fitted$overall
        comparisons <- fitted$comparisons
        exact <- fitted$exact
      } else if (k == 2L && !test %in% c("anova", "welch_anova", "kruskal", "friedman")) {
        comparisons <- tried(two_groups(d, pairs[[1L]][1L], pairs[[1L]][2L], test, alternative), function() no_test(two_name, same_values(d)))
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
        # A group without any spread has no place in Welch's formula.
        flat <- groups[vapply(groups, function(g) length(unique(d$value[d$group == g])) == 1L, logical(1))]
        why <- function() no_test("Welch's ANOVA", if (length(flat)) sprintf("Every value of %s is the same", paste(flat, collapse = " and of ")) else "")
        w <- tried(stats::oneway.test(value ~ group, data = d, var.equal = FALSE), why)
        if (!is.finite(w$p.value)) no_answer(why(), sprintf("p-value = %s", format(w$p.value)))
        overall <- overall_row("Welch's ANOVA", unname(w$statistic), unname(w$parameter[1L]),
                               unname(w$parameter[2L]), w$p.value)
        correction <- design$correction %||% if (compare == "every pair") "games_howell" else "dunnett_t3"
        if (k > 2L) comparisons <- tried(unequal_spreads(d, groups, pairs, correction), why)
      } else {
        correction <- design$correction %||% switch(compare, "every pair" = "tukey", "pairs" = "holm", "dunnett")
        fitted <- model_comparisons(d, groups, pairs, correction, alternative)
        overall <- fitted$overall
        comparisons <- fitted$comparisons
      }
    }
    # A rank test of values that are all the same ends without a p-value.
    if (nrow(comparisons) && !any(is.finite(comparisons$p))) no_answer(no_test(switch(test, kruskal = "The Kruskal-Wallis test",
      friedman = "Friedman's test", if (k == 2L) two_name else "The test"), same_values(d)), sprintf("p-value = %s", format(comparisons$p[1L])))
    if (ratios && nrow(comparisons)) {
      for (col in c("estimate", "ci_low", "ci_high")) comparisons[[col]] <- 2^comparisons[[col]]
    }
    # What the test assumes, checked on this table.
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
    versions <- c(R = as.character(getRversion()))
    if (!is.null(mixed)) versions <- c(versions, nlme = utils::packageDescription("nlme")$Version)
    if (!exact) versions <- c(versions, mvtnorm = utils::packageDescription("mvtnorm")$Version)
    list(can_test = TRUE, why = "", overall = overall, comparisons = comparisons, groups = described, checks = checks,
         left_out_blocks = left_out_blocks, ratios = ratios, spread = spread, mixed = mixed %||% "",
         gap_mixed = gap_mixed, exact = exact, versions = versions)
  }

  # Two things varied: the rows are one thing (a), the columns
  # the other (b), with repeats side by side. What each repeat is:
  # "sample" (its own culture), "experiment" (an experiment holding every
  # place: a block), "subject" (one subject followed down the rows of its
  # column: a mixed model with the subject as a grouping, nlme's REML),
  # or "repeat" (repeats of one culture: nothing to test). What is
  # compared: "rows" (inside each row each column with the control,
  # Dunnett's, then Holm's across the rows; or every pair inside a row,
  # Tukey's), "cells" (every place with every other, Tukey's), or "main"
  # (the columns over every row, without the interplay).
  two_way <- function(values, design) {
    d <- data.frame(value = as.numeric(values$value), a = as.character(values$row), b = as.character(values$group),
                    rep = as.character(values$rep), stringsAsFactors = FALSE)
    d <- d[is.finite(d$value), , drop = FALSE]
    rows <- design$rows %||% unique(d$a)
    cols <- design$groups %||% unique(d$b)
    d <- d[d$a %in% rows & d$b %in% cols, , drop = FALSE]
    control <- design$control %||% cols[1L]
    repeat_is <- design$repeat_is %||% "sample"
    inside <- design$inside %||% "rows"
    compare <- design[["compare"]] %||% "control"
    checks <- check("", "", "")[0L, ]
    cells <- as.vector(t(outer(rows, cols, paste, sep = " · ")))
    nothing <- function(why) list(can_test = FALSE, why = why, overall = data.frame(), comparisons = row("", "")[0L, ],
                                  groups = data.frame(), checks = check("two_way", "warn", why), ratios = FALSE)
    if (repeat_is == "repeat")
      return(nothing("Each place is one culture measured several times: its repeats are averaged into one value, and one value in a place cannot be tested. More experiments are needed, not another test."))
    ratios <- identical(design$compare_as, "ratios")
    if (ratios) {
      if (any(d$value <= 0)) stop("Ratios need every value above zero.")
      d$value <- log2(d$value)
    }
    d$a <- factor(d$a, levels = rows)
    d$b <- factor(d$b, levels = cols)
    d$cell <- factor(paste(d$a, d$b, sep = " · "), levels = cells)
    described <- do.call(rbind, lapply(seq_along(cells), function(i) {
      cbind(row = rows[(i - 1L) %/% length(cols) + 1L], group = cols[(i - 1L) %% length(cols) + 1L],
            describe(d$value[d$cell == cells[i]]))
    }))
    few <- cells[described$n < if (repeat_is == "sample") 2L else 1L]
    if (length(few)) return(nothing(sprintf("%s %s too few values: each place needs %s.", paste(few, collapse = ", "),
                                            if (length(few) == 1L) "has" else "have",
                                            if (repeat_is == "sample") "two" else "one")))
    d$value <- d$value - mean(d$value)
    blocked <- repeat_is == "experiment"
    subject <- repeat_is == "subject"
    if (blocked) d$block <- factor(d$rep)
    if (blocked && nlevels(d$block) < 2L)
      return(nothing("Every value is of one experiment. Name the experiment each repeat is from; if it is one, more experiments are needed, not another test."))
    if (subject && !any(tapply(d$rep, d$b, function(v) length(unique(v))) > 1L))
      return(nothing("Each group has one subject. Name the subject each repeat is from; if it is one, more subjects are needed, not another test."))
    if (subject) {
      if (!requireNamespace("nlme", quietly = TRUE)) stop("Following one subject down a column needs nlme: get the Statistics kit in R and Python.")
      d$subject <- factor(paste(d$b, d$rep, sep = "\r"))
    }
    lhs <- if (blocked) "value ~ block + " else "value ~ "
    fit_lm <- function(rhs) stats::lm(stats::as.formula(paste0(lhs, rhs)), data = d)
    term <- function(tab, name, label) data.frame(term = label, statistic = tab[name, "F value"], df1 = tab[name, "Df"],
                                                  df2 = tab["Residuals", "Df"], p = tab[name, "Pr(>F)"], stringsAsFactors = FALSE)
    marginal <- inside == "marginal"
    main_only <- inside == "main"
    # The model with each subject's own level.
    fit_lme <- function(form) tried(nlme::lme(form, random = ~ 1 | subject, data = d, method = "REML"), function() no_model(
      "subjects", "Look for a value typed in the wrong row or twice; with more subjects the model may find its answer."))
    need_scatter(if (subject) "The mixed model" else "The two-way ANOVA",
      if (blocked) "Every experiment changes in exactly the same way" else
        if (subject) "Every subject changes in exactly the same way" else "The values of each place are all the same",
      d, paste0(if (blocked) "block + " else if (subject) "subject + " else "", if (main_only) "a + b" else "cell"))
    if (subject) {
      fit <- fit_lme(if (main_only) value ~ a + b else value ~ a * b)
      an <- nlme::anova.lme(fit)
      lme_term <- function(name, label) data.frame(term = label, statistic = an[name, "F-value"], df1 = an[name, "numDF"],
                                                   df2 = an[name, "denDF"], p = an[name, "p-value"], stringsAsFactors = FALSE)
      overall <- rbind(if (!main_only) lme_term("a:b", "interplay"), lme_term("b", "columns"), lme_term("a", "rows"))
    } else {
      # The rows' and the columns' tests each after the other thing (the
      # same as R's sequential table when every place holds as many).
      tab_a <- stats::anova(fit_lm(if (main_only) "b + a" else "b + a + a:b"))
      tab_b <- stats::anova(fit_lm(if (main_only) "a + b" else "a + b + a:b"))
      # The image Guide's two-way (as compare.R ran it): the columns first
      # in R's sequential table.
      if (marginal) tab_b <- tab_a
      overall <- rbind(if (!main_only) term(tab_b, "a:b", "interplay"), term(tab_b, "b", "columns"), term(tab_a, "a", "rows"),
                       if (blocked) term(tab_b, "block", "block"))
    }
    exact <- TRUE
    if (marginal) {
      # Each column level's mean over every row, equally weighted, from
      # the model with the interplay (emmeans' marginal means).
      fit <- fit_lm("cell")
      beta <- stats::coef(fit)
      coefs <- names(beta)
      pairs <- pairs_of(list(compare = compare, control = control, pairs = design$pairs), cols)
      K <- matrix(0, length(pairs), length(coefs))
      for (i in seq_along(pairs)) for (r in rows) {
        for (side in 1:2) {
          at <- if (identical(paste(r, pairs[[i]][side], sep = " · "), cells[1L])) NA_integer_ else
            match(paste0("cell", paste(r, pairs[[i]][side], sep = " · ")), coefs)
          if (!is.na(at)) K[i, at] <- K[i, at] + (if (side == 1L) 1 else -1) / length(rows)
        }
      }
      est <- drop(K %*% beta)
      Vc <- K %*% stats::vcov(fit) %*% t(K)
      se <- sqrt(diag(Vc))
      tt <- est / se
      df <- fit$df.residual
      correction <- design$correction %||% switch(compare, "every pair" = "tukey", "pairs" = "holm", "dunnett")
      if (correction == "tukey") {
        adj <- stats::ptukey(abs(tt) * sqrt(2), length(cols), df, lower.tail = FALSE)
        half <- stats::qtukey(0.95, length(cols), df) / sqrt(2) * se
      } else if (correction == "dunnett") {
        dd <- dunnett_any(tt, stats::cov2cor(Vc), df)
        adj <- dd$p
        half <- dd$q * se
        exact <- isTRUE(dd$exact)
      } else {
        adj <- adjust(2 * stats::pt(-abs(tt), df), correction)
        half <- stats::qt(0.975, df) * se
      }
      cmp <- do.call(rbind, lapply(seq_along(pairs), function(i) row(
        pairs[[i]][1L], pairs[[i]][2L], estimate = est[i], se = se[i], low = est[i] - half[i], high = est[i] + half[i],
        statistic = tt[i], df = df, p = 2 * stats::pt(-abs(tt[i]), df), adjusted = adj[i], test = "t", correction = correction)))
      cmp <- cbind(row = "", cmp, stringsAsFactors = FALSE)
    } else if (main_only) {
      pairs <- pairs_of(list(compare = compare, control = control, pairs = design$pairs), cols)
      correction <- design$correction %||% switch(compare, "every pair" = "tukey", "pairs" = "holm", "dunnett")
      if (subject) {
        fit <- fit_lme(value ~ a + b)
        cmp <- contrasts_of(nlme::fixef(fit), stats::vcov(fit), cols, pairs, "b", nlme::anova.lme(fit)["b", "denDF"], correction)
      } else {
        fit <- fit_lm("a + b")
        cmp <- contrasts_of(stats::coef(fit), stats::vcov(fit), cols, pairs, "b", fit$df.residual, correction)
      }
      exact <- attr(cmp, "exact")
      cmp <- cbind(row = "", cmp, stringsAsFactors = FALSE)
    } else {
      if (subject) {
        fit <- fit_lme(value ~ cell)
        beta <- nlme::fixef(fit)
        V <- stats::vcov(fit)
        # Places in one row and different columns are different subjects:
        # the degrees of freedom between subjects.
        df <- nlevels(d$subject) - length(cols)
      } else {
        fit <- fit_lm("cell")
        beta <- stats::coef(fit)
        V <- stats::vcov(fit)
        df <- fit$df.residual
      }
      if (inside == "cells") {
        pairs <- list()
        for (j in seq_along(cells)) for (i in seq_len(j - 1L)) pairs[[length(pairs) + 1L]] <- cells[c(j, i)]
        cmp <- contrasts_of(beta, V, cells, pairs, "cell", df, design$correction %||% "tukey")
        cmp <- cbind(row = "", cmp, stringsAsFactors = FALSE)
      } else {
        correction <- design$correction %||% switch(compare, "every pair" = "tukey", "pairs" = "holm", "dunnett")
        cmp <- do.call(rbind, lapply(rows, function(r) {
          inner <- pairs_of(list(compare = compare, control = control, pairs = design$pairs), cols)
          pairs <- lapply(inner, function(p) paste(r, p, sep = " · "))
          out <- contrasts_of(beta, V, cells, pairs, "cell", df, correction, k_tukey = length(cols))
          if (!isTRUE(attr(out, "exact"))) exact <<- FALSE
          out$group <- vapply(inner, `[`, "", 1L)
          out$against <- vapply(inner, `[`, "", 2L)
          out$comparison <- paste(out$group, "-", out$against)
          cbind(row = r, out, stringsAsFactors = FALSE)
        }))
        # Holm's across the rows, as across several measures.
        cmp$p_across <- adjust(cmp$p_adjusted, "holm")
      }
    }
    if (ratios && nrow(cmp)) for (col in c("estimate", "ci_low", "ci_high")) cmp[[col]] <- 2^cmp[[col]]
    if (!main_only && nrow(overall) && overall$term[1L] == "interplay" && is.finite(overall$p[1L]))
      checks <- rbind(checks, check("interplay", "ok", if (overall$p[1L] < 0.05) paste0(
        "The interplay first. It asks whether the columns differ alike in every row; here they do not",
        if (inside == "cells") "." else ", so each row is compared on its own.") else
        "The interplay first. It asks whether the columns differ alike in every row; by this test they do, so the columns over every row (Change…) answer too."))
    versions <- c(R = as.character(getRversion()))
    if (subject) versions <- c(versions, nlme = utils::packageDescription("nlme")$Version)
    if (!exact) versions <- c(versions, mvtnorm = utils::packageDescription("mvtnorm")$Version)
    list(can_test = TRUE, why = "", overall = overall, comparisons = cmp, groups = described, checks = checks,
         ratios = ratios, exact = exact, versions = versions, left_out_blocks = data.frame(block = character(), lacks = character()))
  }

  list(compare_groups = compare_groups, two_way = two_way, adjust = adjust, dunnett_p = dunnett_p,
       dunnett_q = dunnett_q, spread_limit = spread_limit, contrasts_of = contrasts_of, dunnett_any = dunnett_any,
       no_answer = no_answer, fit_said = fit_said, no_test = no_test, tried = tried, NOTHING = NOTHING, AS_MEASURED = AS_MEASURED)
})

# The font of a figure's letters. R draws every word of a figure in one font
# and, built without Pango as on most Macs, looks no further: a letter that
# the font lacks is an empty box. Helvetica has no Chinese, Japanese or Korean
# letter. So a figure with such a letter is drawn in one of the computer's own
# fonts that has them all, and any other as it always was. What a font has is
# found by drawing the letters: R gives no word of one that it can't find.
sandhill_font <- local({
  # The device's own font first: with Pango it borrows what it lacks. Then
  # those of macOS and of Linux, the ones with the most letters before others.
  families <- c("", "Arial Unicode MS", "Hiragino Sans GB", "Heiti SC", "Hiragino Sans", "Apple SD Gothic Neo",
                "Noto Sans CJK SC", "Noto Sans CJK JP", "Noto Sans CJK KR", "Noto Sans SC", "Source Han Sans SC", "Source Han Sans CN",
                "WenQuanYi Micro Hei", "WenQuanYi Zen Hei", "Droid Sans Fallback", "AR PL UMing CN", "IPAGothic", "NanumGothic", "Unifont")
  # The device's own, by name: a computer without Helvetica then takes the
  # font made as wide as it where it has one (Liberation Sans on Linux), and
  # the same one for a picture as for a PDF.
  USUAL <- "Helvetica"
  plain <- list(family = "", lacks = character())
  now <- plain
  seen <- FALSE
  making <- FALSE
  heard <- character()
  known <- new.env(parent = emptyenv())

  # The letters of `words` that a font may lack: none of plain English, and
  # none that shows nothing (a space, a joiner, a mark for a picture's look).
  letters_of <- function(words) {
    words <- enc2utf8(as.character(words))
    all <- unique(unlist(strsplit(words[validUTF8(words)], "")))
    all <- all[!is.na(all) & nzchar(all)]
    code <- vapply(all, utf8ToInt, 1L, USE.NAMES = FALSE)
    all[code > 0xa0 & code != 0xad & !(code >= 0x2000 & code <= 0x200f) & !(code >= 0x2028 & code <= 0x202f) &
          !(code >= 0x205f & code <= 0x206f) & code != 0x3000 & !(code >= 0xfe00 & code <= 0xfe0f) & code != 0xfeff]
  }

  # R keeps the height of the letter it measured last, and takes it for the
  # same letter of another page of Cairo's, however fine its dots. A letter of
  # one point, which no figure has, puts it out of its mind.
  forget <- function() grid::convertHeight(grid::grobHeight(grid::textGrob("M", gp = grid::gpar(fontsize = 1))), "bigpts")

  # Each of `letters` drawn in `family`, large and in black, as the dots of a
  # picture of its own: TRUE where there is ink.
  drawn_letters <- function(letters, family) {
    n <- 48L
    k <- length(letters)
    file <- tempfile(fileext = ".bmp")
    was <- grDevices::dev.cur()
    on.exit({
      unlink(file)
      if (was > 1L) grDevices::dev.set(was)
    })
    grDevices::bmp(file, width = n * k, height = n, res = 72, type = "cairo", antialias = "none", family = if (nzchar(family)) family else USUAL)
    mine <- grDevices::dev.cur()
    tryCatch(suppressWarnings(grid::grid.draw(grid::textGrob(letters, x = (seq_len(k) - 0.5) / k, gp = grid::gpar(fontsize = 28)))),
             finally = {
               forget()
               grDevices::dev.off(mine)
             })
    bytes <- readBin(file, "raw", file.size(file))
    number <- function(at, size) readBin(bytes[at + seq_len(size)], "integer", size = size, endian = "little")
    each <- number(28L, 2L) / 8
    dots <- matrix(bytes[number(10L, 4L) + seq_len(ceiling(n * k * each / 4) * 4 * n)], ncol = n)[seq(1, by = each, length.out = n * k), , drop = FALSE]
    lapply(seq_len(k), function(i) dots[(i - 1L) * n + seq_len(n), , drop = FALSE] != dots[1L])
  }
  # Pango draws a letter that no font has as a box around its number. Those of
  # a few real letters come near one, whose lines run on past the corners.
  boxed <- function(ink) {
    across <- which(rowSums(ink) > 0)
    up <- which(colSums(ink) > 0)
    if (length(across) < 8L || length(up) < 8L) return(FALSE)
    all(ink[range(across), min(up):max(up)]) && all(ink[min(across):max(across), range(up)])
  }
  # Which of `letters` the font `family` shows.
  shows <- function(letters, family) {
    key <- paste(family, letters, sep = "\r")
    new <- !vapply(key, exists, NA, envir = known, inherits = FALSE)
    if (any(new)) {
      # No font has U+10FFFE, which is no letter. A device draws at most so
      # wide a picture.
      for (some in split(which(new), (seq_len(sum(new)) - 1L) %/% 200L)) {
        ink <- drawn_letters(c(intToUtf8(0x10fffe), letters[some]), family)
        has <- vapply(ink[-1L], function(x) !identical(x, ink[[1L]]) && !boxed(x), NA)
        for (i in seq_along(some)) assign(key[some[i]], has[i], envir = known)
      }
    }
    vapply(key, get, NA, envir = known, USE.NAMES = FALSE)
  }
  # The first font that shows all of `words`, else the one that shows the most
  # of them, with the letters that it `lacks`.
  font_for <- function(words) {
    letters <- letters_of(words)
    if (!length(letters)) return(plain)
    # Without Cairo there is no telling, and no other font in a PDF.
    if (!capabilities("cairo")) return(plain)
    best <- NULL
    for (family in families) {
      lacks <- letters[!shows(letters, family)]
      if (is.null(best) || length(lacks) < length(best$lacks)) best <- list(family = family, lacks = lacks)
      if (!length(lacks)) break
    }
    # Pango borrows Chinese, Japanese and Korean letters from another font: their
    # widths are none that R's PDF device knows.
    if (!nzchar(best$family) && any(nchar(letters, "width") > 1L)) best$borrows <- TRUE
    best
  }

  # Every word in the figure `p`, a plot or what one is made of.
  words_in <- function(p) {
    found <- list()
    look <- function(x) {
      if (is.character(x) || is.factor(x)) found[[length(found) + 1L]] <<- unique(as.character(x))
      else if (is.expression(x) || is.call(x)) found[[length(found) + 1L]] <<- paste(deparse(x), collapse = " ")
      else if (is.list(x) && !inherits(x, c("unit", "gpar"))) for (y in unclass(x)) look(y)
    }
    if (inherits(p, "ggplot")) {
      was <- grDevices::dev.cur()
      grDevices::pdf(NULL)
      mine <- grDevices::dev.cur()
      p <- tryCatch(suppressWarnings(ggplot2::ggplotGrob(p)), finally = {
        grDevices::dev.off(mine)
        if (was > 1L) grDevices::dev.set(was)
      })
    }
    look(p)
    unique(unlist(found))
  }

  # The font for a Guide's figure `p`, made without `lettered`. To build one of
  # thousands of genes takes a while, so its parts are looked through first.
  font_of <- function(p) {
    found <- character()
    hear <- function(x) if (is.character(x) || is.factor(x)) found <<- c(found, if (is.factor(x)) levels(x) else unique(x))
    look <- function(p) {
      if (inherits(p, "patchwork")) for (one in p$patches$plots) look(one)
      if (!inherits(p, "ggplot")) return(hear(words_in(p)))
      for (x in unclass(p$labels)) if (is.character(x)) hear(x)
      for (d in c(list(p$data), lapply(p$layers, function(l) l$data))) if (is.data.frame(d)) for (x in d) hear(x)
      for (l in p$layers) for (x in l$aes_params) hear(x)
      for (sc in p$scales$scales) for (x in list(sc$name, sc$limits, sc$labels, names(sc$labels))) hear(x)
    }
    look(p)
    if (identical(font_for(found), plain)) return(plain)
    font_for(words_in(p))
  }

  # A figure's request and its table are `read`: with plain English alone in
  # them there is nothing to look for in the figure.
  read <- function(...) {
    x <- unlist(list(...))
    seen <<- (making && seen) || any(grepl("[\\x80-\\xff]", c(x, names(x)), perl = TRUE, useBytes = TRUE))
  }

  # The figure that `make` draws, in a font that shows all of its words. Where
  # that is another than the device's own it is made again, as its words are
  # measured in it. The panels of a figure page are lettered inside the page,
  # which has one font for all.
  lettered <- function(make) {
    if (making) {
      p <- make()
      if (seen && identical(now, plain)) heard <<- c(heard, words_in(p))
      return(p)
    }
    making <<- TRUE
    on.exit({
      making <<- seen <<- FALSE
      now <<- plain
      heard <<- character()
    })
    p <- make()
    if (!seen) return(p)
    one <- inherits(p, c("ggplot", "gtable"))
    found <- font_for(if (one) words_in(p) else heard)
    if (identical(found, plain)) return(p)
    now <<- found
    p <- make()
    if (one) attr(p, "sandhill_font") <- found$family
    p
  }

  # The letters of the figure `p` that its font lacks.
  lacks <- function(p) if (length(now$lacks)) intersect(letters_of(words_in(p)), now$lacks)
  # Of a figure whose font lacks `letters`, the first five by name.
  missing <- function(letters) {
    named <- c(utils::head(letters, 5L), if (length(letters) > 5L) sprintf("%d other letters", length(letters) - 5L))
    n <- length(named)
    sprintf("R finds no font for %s on this computer: the figure has an empty box for each.",
            if (n < 2L) named else paste(paste(named[-n], collapse = ", "), "and", named[n]))
  }
  # For the reader of a figure with letters that no font shows, if it has any.
  said <- function(lacks = now$lacks) if (length(lacks)) "Each empty box is a letter that R finds no font for on this computer."

  # The font in which a figure's words are measured, none for one as wide as
  # Helvetica, whose widths R's own PDF device knows. A computer with no such
  # font draws a figure of plain English in a wider one (DejaVu Sans on Linux).
  # The boxes of letters that no font has are as wide as Cairo makes them.
  wider <- NULL
  measured_in <- function() {
    if (nzchar(now$family)) return(now$family)
    if (length(now$lacks) || isTRUE(now$borrows)) return(USUAL)
    if (is.null(wider)) {
      was <- grDevices::dev.cur()
      page <- tempfile(fileext = ".pdf")
      width <- function(open) {
        open()
        on.exit({
          forget()
          grDevices::dev.off()
        })
        grid::convertWidth(grid::grobWidth(grid::textGrob("Handgloves, vehicle 0123456789", gp = grid::gpar(fontsize = 1000))), "bigpts", valueOnly = TRUE)
      }
      wider <<- capabilities("cairo") && isTRUE(width(function() grDevices::cairo_pdf(page, family = USUAL)) > 1.02 * width(function() grDevices::pdf(NULL)))
      unlink(page)
      if (was > 1L) grDevices::dev.set(was)
    }
    if (wider) USUAL else ""
  }

  list(lettered = lettered, read = read, said = said, missing = missing, forget = forget, measured_in = measured_in, USUAL = USUAL, family = function() now$family, lacks = lacks,
       font_for = font_for, font_of = font_of, shows = shows, boxed = boxed, words_in = words_in)
})

# Compare Groups as one request: a table of measurements by group, read
# from its file, tested, drawn, and written as values.tsv and
# comparisons.tsv with a sentence and a methods paragraph. It needs only R
# and, for the figure, ggplot2; the scripts Sandhill writes call it
# outside Sandhill too.
sandhill_compare <- local({
  `%||%` <- function(a, b) if (is.null(a) || length(a) == 0L) b else a
  NPG <- c("#E64B35", "#4DBBD5", "#00A087", "#3C5488", "#F39B7F", "#8491B4", "#91D1C2", "#DC0000", "#7E6148", "#B09C85")

  # How a number is written in the sentences, on the figures and in Methods.
  # Sandhill's tables write the same numbers the same way: both round what R
  # hands over, a number's 15 digits, and one halfway between two goes where
  # R's own signif and round put it.
  handed <- function(x) as.numeric(sprintf("%.15g", x))
  # As the Guides write it: three significant digits.
  num <- function(x, d = 3L) if (!is.finite(x)) "NA" else
    sub("^-", "−", format(signif(handed(x), d), big.mark = ",", scientific = FALSE, trim = TRUE, drop0trailing = TRUE))
  # Two significant digits, keeping a last 0 (0.70).
  sig2 <- function(x) {
    if (!is.finite(x)) return("NA")
    v <- signif(handed(x), 2L)
    out <- if (abs(v) >= 10) format(round(v), big.mark = ",", trim = TRUE, scientific = FALSE) else
      sub("\\.$", "", formatC(v, digits = 2L, format = "fg", flag = "#"))
    sub("^-", "−", out)
  }
  # To so many decimals: a correlation, an absorbance.
  fixed <- function(x, d) sprintf("%.*f", as.integer(d), handed(x))
  # A share in whole per cents, and a difference of two in whole points.
  per_cent <- function(x) round(100 * handed(x))
  pct <- function(x) sprintf("%d%%", as.integer(per_cent(x)))
  # p: two decimals, more when small, "< 0.0001" below that.
  pval <- function(p) {
    p <- if (is.finite(p)) handed(p) else return("NA")
    if (p < 1e-4) "< 0.0001" else if (p < 0.001) sprintf("%.4f", p) else if (p < 0.01) sprintf("%.3f", p) else sprintf("%.2f", p)
  }
  pword <- function(p) vapply(p, function(p) if (is.finite(p) && p < 1e-4) "p < 0.0001" else paste("p =", pval(p)), "", USE.NAMES = FALSE)
  stars <- function(p) if (!is.finite(p)) "" else if (p < 1e-4) "****" else if (p < 1e-3) "***" else
    if (p < 0.01) "**" else if (p < 0.05) "*" else "ns"
  # The value axis in doublings or tens: ggplot2 before 3.5.0 knows only `trans`.
  # Its numbers end where the values do, not over the brackets, which may
  # take the axis to thousands of times the highest: `shown`, for each panel,
  # the `low` and the `high` of what it draws, the `top` of its brackets and
  # its height in points (`axis`; NA for one without brackets, whose numbers
  # are ggplot2's own), `ends`, those typed, and `size`, the numbers'.
  stretched_axis <- function(scale, shown, ends, size) {
    base <- if (scale == "doubling") 2 else 10
    breaks <- if (all(is.na(shown$axis))) ggplot2::waiver() else function(limits) {
      # ggplot2 says a panel's limits, a twentieth past what it draws, but not
      # whose they are.
      past <- 0.05 * log(shown$top / shown$low)
      panel <- shown[which.min(abs(log(limits[1L] / shown$low) + past) + abs(log(limits[2L] / shown$top) - past)), ]
      at <- function(range) { b <- scales::log_breaks(base = base)(range); b[b >= limits[1L] & b <= limits[2L]] }
      if (is.na(panel$axis)) return(at(limits))
      b <- at(ifelse(is.na(ends), c(panel$low, panel$high), ends))
      while (length(b) > 2L && min(diff(log(b))) / diff(log(limits)) * panel$axis < 1.3 * size) b <- b[seq(1L, length(b), by = 2L)]
      # Values within one step of the axis: round numbers between them.
      if (length(b) > 1L) return(b)
      b <- pretty(c(panel$low, panel$high), 3L)
      b[b >= limits[1L] & b <= limits[2L]]
    }
    to <- paste0("log", base)
    if (utils::packageVersion("ggplot2") >= "3.5.0") ggplot2::scale_y_continuous(transform = to, breaks = breaks)
    else ggplot2::scale_y_continuous(trans = to, breaks = breaks)
  }

  # The table as typed: one column for each group, the first column the
  # rows' names when `row_names`. Every cell must be a number or empty:
  # Sandhill never turns text into a number.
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
    sandhill_font$read(s, t)
    t
  }

  # Each row's line in the file: of the lines that hold anything, from 1
  # after the header (none for one that doesn't).
  lines_of <- function(t) {
    filled <- Reduce(`|`, lapply(t, function(x) nzchar(trimws(x))), logical(nrow(t)))
    ifelse(filled, cumsum(filled), NA_integer_)
  }

  # The rows' names, a row without one going by its number.
  row_names_of <- function(names_col) {
    names_col <- trimws(names_col)
    ifelse(nzchar(names_col), names_col, as.character(seq_along(names_col)))
  }

  # Marks the values left out, then drops the empty cells (a person's
  # `whole_row` goes by its line alone, and stays). `long` holds every cell
  # read, with its place in the file (`.line`, `.column` from 0) and its
  # text (`.text`). A value goes by its place when the request gives one
  # (`at`), since names may repeat; an older request's goes by its names
  # (`named`). One that is not where the request has it stops the test: it
  # is never counted without a word.
  leave_out <- function(long, s, named, whole_row = FALSE) {
    long$used <- TRUE
    long$reason <- ""
    # The text beside a place is as Sandhill's page writes it: "4.2" for a
    # file's "4,2" or "4.2%", which R reads as no number.
    number <- function(x) suppressWarnings(as.numeric(x))
    digits <- function(x) gsub("[^0-9]", "", x)
    same <- function(a, b) a == b | (number(a) == number(b)) %in% TRUE |
      (is.na(number(a)) & nzchar(digits(b)) & digits(a) == digits(b))
    for (o in s$left_out) {
      place <- o$at
      hit <- if (is.null(place)) named(long, o) else long$.line == as.integer(place$line)
      if (!is.null(place) && !whole_row) hit <- hit & long$.column == as.integer(place$column) & nzchar(long$.text)
      hit <- hit %in% TRUE
      text <- trimws(place$text %||% "")
      gone <- !any(hit) || (nzchar(text) && !all(same(long$.text[hit], text)))
      if (gone) stop(sprintf(paste("%s was left out, and the table has changed since: that value is not where it was.",
                                   "Leave it out again in the table as it is now."),
                             paste(Filter(nzchar, c(o$row %||% "", o$group %||% "", o$measure %||% "")), collapse = ", ")))
      long$used[hit] <- FALSE
      long$reason[hit] <- o$reason %||% ""
    }
    if (!whole_row) long <- long[nzchar(long$.text), , drop = FALSE]
    rownames(long) <- NULL
    long
  }
  read_cells_done <- function(long) long[, setdiff(names(long), c(".line", ".column", ".text")), drop = FALSE]

  # The methods' sentence on what was left out: each value by the names it
  # has in the table, and why; `none` when nothing was.
  left_out_words <- function(long, none = "No value was left out.", one = "value", many = "values") {
    left <- long[!long$used, , drop = FALSE]
    if (!nrow(left)) return(none)
    parts <- list(left$row, if (is.null(left$rep)) left$group else paste(left$series %||% left$group, left$rep, sep = " · "), left$measure)
    if (one != "value") parts <- parts[1L]
    where <- vapply(seq_len(nrow(left)), function(i) paste(Filter(nzchar, unlist(lapply(parts, `[`, i))), collapse = ", "), "")
    paste0(nrow(left), " ", if (nrow(left) == 1L) paste(one, "was") else paste(many, "were"), " left out: ",
           paste(sprintf("%s (%s)", where, left$reason), collapse = "; "), ".")
  }

  # A figure's colours, each by its name: the one picked in Options…, else
  # the palette's at its place. A group that came after they were picked has
  # one too, and one that is gone takes no part.
  colours_of <- function(o, of, palette = NPG) {
    out <- stats::setNames(palette[(seq_along(of) - 1L) %% length(palette) + 1L], of)
    picked <- unlist(o$colours)
    at <- match(of, names(picked))
    out[!is.na(at)] <- picked[at[!is.na(at)]]
    out
  }
  # The names that a figure shows for its groups: the table's, or those
  # typed in Options….
  shown_names <- function(o, groups) {
    typed <- unlist(o$names) %||% character()
    vapply(groups, function(g) if (nzchar(typed[g] %||% "") && !is.na(typed[g])) typed[[g]] else g, "")
  }

  read_table <- function(s) {
    t <- read_cells(s)
    lines <- lines_of(t)
    as <- s$as_groups
    # Time to an event picked as groups: one time a row, by its
    # group's column.
    if (is.list(as) && !is.null(as$times)) return(read_times(t, s, as$times))
    # X and Y picked as groups: each row a group named by its
    # first cell, each other column a sample named by its heading.
    if (identical(as, "rows")) {
      # X is the first column holding every group asked for: the rows'
      # names, or the column after them when the table was typed with X in
      # a column of its own (Sandhill then writes the rows' numbers as
      # their names). The samples are the columns after it.
      cells <- lapply(t, trimws)
      want <- unlist(s$groups)
      xi <- if (length(want)) Position(function(v) all(want %in% v), cells) else NA_integer_
      if (is.na(xi)) xi <- if (ncol(t) > 2L && !any(nzchar(cells[[1L]]))) 2L else 1L
      first <- cells[[xi]]
      keep <- nzchar(first)
      body <- t[keep, -seq_len(xi), drop = FALSE]
      turned <- as.data.frame(lapply(seq_len(nrow(body)), function(i) as.character(unlist(body[i, ], use.names = FALSE))),
                              stringsAsFactors = FALSE, col.names = first[keep], check.names = FALSE)
      t <- cbind(data.frame(name = names(body), stringsAsFactors = FALSE), turned)
      s$row_names <- TRUE
      # A group is a line of the file, a sample one of its columns.
      group_lines <- lines[keep]
      line_at <- function(j) group_lines[j - 1L]
      column_at <- function(j) xi - 1L + seq_along(body)
    } else {
      line_at <- function(j) lines
      column_at <- function(j) j - 1L
    }
    names_col <- if (isTRUE(s$row_names)) row_names_of(t[[1L]]) else as.character(seq_len(nrow(t)))
    groups <- unlist(s$groups) %||% (if (isTRUE(s$row_names)) names(t)[-1L] else names(t))
    missing <- setdiff(groups, names(t))
    if (length(missing)) stop(sprintf("The table has no column %s.", paste(missing, collapse = ", ")))
    # A cell left out with a reason may hold text ("n.d."): it is kept,
    # marked unused, and never read as a number.
    long <- do.call(rbind, lapply(groups, function(g) {
      cells <- trimws(t[[g]])
      j <- match(g, names(t))
      data.frame(row = names_col, line = seq_along(cells), group = rep(g, length(cells)), value = suppressWarnings(as.numeric(cells)),
                 .line = line_at(j), .column = column_at(j), .text = cells, stringsAsFactors = FALSE)
    }))
    s$left_out <- Filter(function(o) (o$group %||% "") %in% groups, s$left_out)
    long <- leave_out(long, s, function(long, o) long$row == o$row & long$group == o$group)
    bad <- which(long$used & !is.finite(long$value))
    if (length(bad)) stop(sprintf("%s, %s: “%s” is not a number. Type a number, or leave it out with a reason.",
                                  long$row[bad[1L]], long$group[bad[1L]], long$.text[bad[1L]]))
    read_cells_done(long)
  }

  read_times <- function(t, s, tm) {
    missing <- setdiff(c(tm$value, tm$group), names(t))
    if (length(missing)) stop(sprintf("The table has no column %s.", paste(missing, collapse = ", ")))
    cells <- trimws(t[[tm$value]])
    long <- data.frame(row = if (isTRUE(s$row_names)) row_names_of(t[[1L]]) else as.character(seq_len(nrow(t))),
                       line = seq_len(nrow(t)), group = trimws(t[[tm$group]]), value = suppressWarnings(as.numeric(cells)),
                       event = if (!is.null(tm$event) && tm$event %in% names(t)) trimws(t[[tm$event]]) else rep(NA_character_, nrow(t)),
                       .line = lines_of(t), .column = match(tm$value, names(t)) - 1L, .text = cells, stringsAsFactors = FALSE)
    # A person is left out whole: their row.
    long <- leave_out(long, s, function(long, o) long$row == o$row, whole_row = TRUE)
    long <- long[nzchar(long$.text) & nzchar(long$group), , drop = FALSE]
    bad <- which(long$used & !is.finite(long$value))
    if (length(bad)) stop(sprintf("%s, %s: “%s” is not a number. Type a number, or leave it out with a reason.",
                                  long$row[bad[1L]], tm$value, long$.text[bad[1L]]))
    # Who was still followed when last seen: the event column's other values.
    followed <- sum(long$used & long$event != (tm$event_value %||% "1"), na.rm = TRUE)
    long <- read_cells_done(long)
    long$event <- NULL
    attr(long, "followed") <- followed
    long
  }

  # A table of several measures: a column naming the group, one
  # naming the experiment (or none) and a column for each measure, made
  # one row per value. A value left out goes by its place, or an older
  # request's by its line in the file and its measure; a cell that isn't a
  # number stops the test.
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
    lines <- lines_of(t)
    long <- do.call(rbind, lapply(measures, function(m) {
      cells <- trimws(t[[m]])
      data.frame(line = line, row = if (!is.null(block)) block else as.character(line), group = group,
                 value = suppressWarnings(as.numeric(cells)), measure = rep(m, nrow(t)),
                 .line = lines, .column = match(m, names(t)) - 1L, .text = cells, stringsAsFactors = FALSE)
    }))
    long <- leave_out(long, s, function(long, o) long$line == suppressWarnings(as.integer(o$row)) & long$measure == (o$measure %||% ""))
    long <- long[nzchar(long$group), , drop = FALSE]
    bad <- which(long$used & !is.finite(long$value))
    if (length(bad)) {
      b <- long[bad[1L], ]
      stop(sprintf("%s, %s, %s: “%s” is not a number. Type a number, or leave it out with a reason.",
                   if (!is.null(block)) b$row else paste("Row", b$line), b$group, b$measure, b$.text))
    }
    rownames(long) <- NULL
    read_cells_done(long)
  }

  # An experiment (or a subject) with several values in one group or place:
  # they are averaged first, so that it counts once.
  # The last of `by` names it: of values without a name nobody
  # knows whether they are of one. NULL where each has one value.
  averaged <- function(used, by, one = "experiment") {
    again <- duplicated(used[by])
    if (!any(again)) return(NULL)
    unnamed <- which(again & !nzchar(used[[by[length(by)]]]))
    if (length(unnamed)) stop(sprintf("%s: two values have no name. Name the %s each is from.",
                                      paste(unlist(used[unnamed[1L], by[-length(by)]]), collapse = ", "), one))
    out <- stats::aggregate(used["value"], used[by], mean)
    key <- function(d) do.call(paste, c(d[by], sep = "\r"))
    out <- out[order(match(key(out), key(used))), , drop = FALSE]
    out$used <- TRUE
    out
  }
  averaged_check <- function(one, place) data.frame(kind = "averaged", level = "ok", text = sprintf(
    "The values of one %s in a %s are averaged first, so each %s counts once, not each value.", one, place, one), stringsAsFactors = FALSE)

  # ---- Samples typed more than once -----------------------------------------
  # The largest step that all the readings are written in, by how far they lie
  # apart: 0.01 of 0.12, 0.35 and 1.4, also with a blank of 0.055 taken off.
  reading_step <- function(readings) {
    readings <- unique(readings)
    for (places in 0:15) {
      whole <- readings * 10^places
      if (all(abs(whole - round(whole)) <= 1e-9 * abs(whole)) || max(abs(whole)) > 1e12) break
    }
    shared <- function(a, b) { while (b > 0.5) { left <- a %% b; a <- b; b <- left }; a }
    Reduce(shared, abs(diff(round(whole))), 0) / 10^places
  }
  # The step that each of a measure's values was read in: its last digit, what
  # they all lie apart by, or a step that they are all whole numbers of. The
  # last is there once a unit was changed or all were divided by one control,
  # and the digits hide it: creatinine of 0.81, 0.82 and 0.92 mg/dL is 71.6,
  # 72.49 and 81.33 µmol/L.
  steps_of <- function(values) {
    v <- unique(abs(values[values != 0]))
    if (!length(v)) return(rep(1, length(values)))
    size <- function(x) floor(log10(x) + 1e-12)
    places <- rep(15, length(v))
    # 110 beside 98 is written to its tens.
    for (p in 14:-12) places[abs(v * 10^p - round(v * 10^p)) <= 1e-9 * v * 10^p] <- p
    digits <- min(max(size(v) + places + 1), 13)
    last <- function(x) pmax(10^-max(places), 10^(size(x) - digits + 1))
    v <- utils::head(v[order(last(v) / v)], 50L)
    off <- last(v)
    parts <- 2000L
    step <- v[1L] / seq_len(parts)
    whole <- rep(TRUE, parts)
    by_chance <- rep(parts, parts)
    for (i in seq_along(v)[-1L]) {
      room <- (off[i] + off[1L] * v[i] / v[1L]) / 2
      whole <- whole & abs(v[i] / step - round(v[i] / step)) * step <= 1.01 * room
      by_chance <- by_chance * pmin(1, 2 * room / step)
    }
    hidden <- step[whole & by_chance < 0.01]
    step <- rep(max(reading_step(values), hidden[1L], na.rm = TRUE), length(values))
    step[values != 0] <- pmax(step[values != 0], last(abs(values[values != 0])))
    step
  }
  # The samples that read exactly the same, where so many can't be by chance:
  # copies, each counted as a sample. For each group in `blocks`, a matrix with a
  # row for each sample (its name) and a column for each of its values; `measure`
  # tells which columns are of one measure. Gives the names of each such set,
  # by group, or NULL.
  #
  # Real samples agree too, the more the coarser their steps are beside how far
  # the group lies apart. A step may be hidden from `steps_of` (each
  # experiment divided by its own control), so values with decimals are taken to
  # agree one time in 100 at least, and as often as those of other samples in the
  # table do. A value that goes with the one before it tells only what it adds.
  # 0, 1 and 100 are controls and tell nothing. Nor do the measure's lowest and
  # highest, which may be the reader's limits, unless the whole group is there
  # twice, or two more values agree and no other sample has the same limit.
  AGREE <- 0.01
  # The ways to put `n` samples in so many heaps (Stirling's, of the second
  # kind), on the log scale; for many samples a number above it.
  heaps <- function(n, k) {
    if (n > 100L) return(lchoose(n, k) + (n - k) * log(k) - log(2))
    ways <- 1
    for (i in seq_len(n)[-1L]) ways <- c(ways, 0) * seq_len(i) + c(0, ways)
    log(ways[k])
  }
  typed_again <- function(blocks, measure = rep(1L, ncol(blocks[[1L]])), below = 0.001) {
    blocks <- lapply(blocks, function(b) b[rowSums(is.finite(b)) > 0L, , drop = FALSE] + 0)
    blocks <- blocks[vapply(blocks, nrow, 1L) > 0L]
    same <- lapply(blocks, function(b) match(data.frame(t(b)), data.frame(t(b))))
    if (!any(vapply(same, anyDuplicated, 1L) > 0L)) return(NULL)
    table <- do.call(rbind, blocks)
    block <- rep(seq_along(blocks), vapply(blocks, nrow, 1L))
    first <- !unlist(lapply(same, duplicated))
    step <- table
    least <- limit <- array(FALSE, dim(table))
    for (m in unique(measure)) {
      v <- table[, measure == m]
      known <- is.finite(v)
      step[, measure == m][known] <- steps_of(v[known])
      least[, measure == m] <- if (all(v[known] == round(v[known]))) 0 else AGREE
      limit[, measure == m] <- v %in% range(v[known])
    }
    apart <- function(v) {
      v <- v[is.finite(v)]
      if (length(unique(v)) < 2L) return(NA_real_)
      if (all(v > 0)) min(stats::sd(v), stats::sd(log(v)) * stats::median(v)) else stats::sd(v)
    }
    level <- function(v) abs(stats::median(v, na.rm = TRUE))
    relative <- unlist(lapply(blocks, function(b) apply(b[!duplicated(b), , drop = FALSE], 2L, function(v) apart(v) / level(v))))
    relative <- stats::median(c(relative[is.finite(relative) & relative > 0], if (!any(is.finite(relative) & relative > 0)) 0.03))
    # How often values agree that are no copies: those of other samples.
    others <- function(b, j) {
      sets <- if (ncol(table) == 1L) split(table[block != b, 1L], block[block != b]) else split(table[first, j], block[first])
      n <- vapply(sets, function(v) { v <- v[is.finite(v) & !(v %in% c(0, 1, 100))]; c(sum(choose(table(v), 2L)), choose(length(v), 2L)) }, c(0, 0))
      if (length(n) && sum(n[2L, ])) sum(n[1L, ]) / sum(n[2L, ]) else 0
    }
    chance <- vapply(seq_along(blocks), function(b) {
      set <- same[[b]]
      if (!anyDuplicated(set)) return(1)
      own <- block == b
      n <- sum(own)
      values <- table[own, , drop = FALSE]
      one <- values[!duplicated(set), , drop = FALSE]
      times <- tabulate(match(set, unique(set)))
      twice <- length(times) > 1L && min(times) > 1L && max(times) == min(times)
      agree <- vapply(seq_len(ncol(values)), function(j) {
        scatter <- apart(one[, j])
        if (!is.finite(scatter) || scatter == 0) scatter <- relative * level(values[, j])
        with <- vapply(seq_len(j - 1L), function(i) {
          both <- is.finite(one[, i]) & is.finite(one[, j])
          if (sum(both) > 2L) 1 - (1 - suppressWarnings(stats::cor(one[both, i], one[both, j]))^2) * (sum(both) - 1) / (sum(both) - 2) else 0
        }, 0)
        scatter <- scatter * sqrt(1 - max(0, with, na.rm = TRUE))
        pmin(1, pmax(least[own, j], others(b, j), step[own, j] / (2 * sqrt(pi) * scatter), na.rm = TRUE))
      }, numeric(n))
      ends <- limit[own, , drop = FALSE] & !twice
      tells <- is.finite(values) & values != 0 & values != 1 & values != 100
      others_too <- vapply(seq_len(ncol(values)), function(j) vapply(seq_len(n), function(i) any(values[set != set[i], ] == values[i, j], na.rm = TRUE), NA), logical(n))
      tells <- tells & (!ends | (!others_too & rowSums(tells & !ends) > 1L))
      alike <- apply(matrix(ifelse(tells, agree, 1), n), 1L, prod)
      copies <- duplicated(set) & alike < 1
      t <- sum(copies)
      if (t) min(1, exp(heaps(n, n - t) + sum(log(alike[copies])))) else 1
    }, 1)
    told <- chance < 0.01
    if (!any(told) || choose(length(blocks), sum(told)) * prod(chance[told]) >= below) return(NULL)
    lapply(stats::setNames(which(told), names(blocks)[told]), function(b) {
      sets <- split(rownames(blocks[[b]]), same[[b]])
      unname(sets[lengths(sets) > 1L])
    })
  }
  # The values of each `unit` side by side, a column for each of the `places`.
  side_by_side <- function(unit, place, value, places = unique(place)) {
    rows <- unique(unit)
    m <- matrix(NA_real_, length(rows), length(places), dimnames = list(rows, places))
    m[cbind(match(unit, rows), match(place, places))] <- value
    m
  }
  # Which of the values in one place each is: by size, so that wells typed in
  # another order are the same, or as they stand.
  nth <- function(..., by = NULL) stats::ave(by %||% seq_along(..1), ..., FUN = function(v) rank(v, ties.method = "first"))
  # Rows 1 and 4, 2 and 5, and 3 and 6: names that are no numbers stand alone.
  sets_words <- function(sets, noun = "rows") {
    said <- vapply(sets, join_and, "")
    more <- length(said) - 4L
    if (more > 1L) said <- c(said[1:4], sprintf("%d more such sets", more))
    mark <- if (any(lengths(sets) > 2L)) ";" else ","
    said <- if (length(said) == 1L) said else paste0(paste(said[-length(said)], collapse = paste0(mark, " ")), mark, " and ", said[length(said)])
    if (all(grepl("^[0-9]+$", unlist(sets)))) paste(noun, said) else said
  }
  # In WT, rows 1 and 4; in KO, rows 2 and 5: groups with the same ones together.
  by_group <- function(sets, noun = "rows") {
    said <- vapply(sets, sets_words, "", noun)
    paste(vapply(unique(said), function(w) sprintf("in %s, %s", join_and(names(sets)[said == w]), w), ""), collapse = "; ")
  }
  # The warning: `who` read the same `where`, and `so` says what each does as a
  # separate `one`.
  copies_check <- function(who, where, one, so) data.frame(kind = "copies", level = "warn", text = sprintf(
    "%s%s read exactly the same%s, as when one %s is typed more than once. Each counts as a separate %s, so %s. If they are copies, type each %s once%s.",
    toupper(substr(who, 1L, 1L)), substr(who, 2L, nchar(who)), where, one, one, so, one,
    if (one == "sample") ": a sample measured again is still one sample" else ""), stringsAsFactors = FALSE)
  copies_do <- function(cmp, single = "the p-value can come out too small") {
    n <- if (is.null(cmp$p)) 0L else sum(is.finite(cmp$p))
    if (!n) "there seem to be more of them than there are" else if (n > 1L) "the p-values can come out too small" else single
  }
  # A row's own name, or its number in the table where names are there twice, as
  # when rows are pasted with them.
  row_said <- function(used) if (anyDuplicated(unique(used[c("line", "row")])$row)) as.character(used$line) else
    sub("^Row ([0-9]+)$", "\\1", used$row)
  # The samples of a table of groups that look typed more than once, or the
  # experiments of a matched one. Nothing where repeats are averaged first.
  copies_of_groups <- function(used, s, cmp) {
    groups <- unlist(s$groups) %||% unique(used$group)
    used <- used[used$group %in% groups, , drop = FALSE]
    one <- s$one_row_is %||% "sample"
    if (one == "repeat" || nrow(used) < 2L) return(NULL)
    measure <- used$measure %||% rep("", nrow(used))
    several <- !is.null(used$measure)
    everywhere <- function(n, what) if (n > 2L) paste(" in every", what) else if (n == 2L) sprintf(" in both %ss", what) else ""
    if (one != "sample") {
      place <- paste(measure, used$group, nth(measure, used$group, used$row, by = used$value), sep = "\r")
      m <- side_by_side(used$row, place, used$value)
      sets <- typed_again(list(m), match(sub("\r.*", "", colnames(m)), unique(measure)))
      if (length(sets)) return(copies_check(sets_words(sets[[1L]], "experiments"), everywhere(length(groups), "group"), "experiment", copies_do(cmp)))
      return(NULL)
    }
    if (several) {
      name <- row_said(used)
      each <- Filter(length, split(seq_len(nrow(used)), factor(used$group, groups)))
      sets <- typed_again(lapply(each, function(at) side_by_side(name[at], measure[at], used$value[at], unique(measure))),
                          seq_along(unique(measure)))
      if (!length(sets)) return(NULL)
      return(copies_check(by_group(sets), if (length(unique(measure)) > 1L) " in every measure" else "", "sample", copies_do(cmp)))
    }
    m <- side_by_side(row_said(used), used$group, used$value)
    # Looked at twice, by the row and by the group, so each half as easily.
    sets <- if (length(groups) > 1L) typed_again(list(m), below = 0.0005)
    if (length(sets)) return(copies_check(sets_words(sets[[1L]]), everywhere(length(groups), "group"), "sample", copies_do(cmp)))
    sets <- typed_again(lapply(stats::setNames(groups, groups), function(g) m[, colnames(m) == g, drop = FALSE]),
                        below = if (length(groups) > 1L) 0.0005 else 0.001)
    if (length(sets)) copies_check(by_group(sets), "", "sample", copies_do(cmp))
  }
  # The same for two things varied: a sample is a column of its group, an
  # experiment the columns of its name in every group.
  copies_of_places <- function(used, s, cmp) {
    one <- s$repeat_is %||% "sample"
    if (one == "repeat" || nrow(used) < 2L) return(NULL)
    # A sample whose name is there twice, or that has none, goes by its place.
    name <- if (one != "sample" || all(nzchar(used$rep)) && !anyDuplicated(used[c("row", "group", "rep")])) used$rep else as.character(nth(used$row, used$group))
    place <- paste(used$row, nth(used$row, used$group, name, by = used$value), sep = "\r")
    if (one == "experiment") {
      sets <- typed_again(list(side_by_side(name, paste(place, used$group), used$value)))
      if (length(sets)) return(copies_check(sets_words(sets[[1L]], "experiments"), " in every place", one, copies_do(cmp)))
      return(NULL)
    }
    at <- split(seq_len(nrow(used)), factor(used$group, unique(used$group)))
    sets <- typed_again(lapply(at, function(i) side_by_side(name[i], place[i], used$value[i], unique(place))))
    if (length(sets)) copies_check(by_group(sets, paste0(one, "s")), " in every row", one, copies_do(cmp))
  }
  # The same for people followed until an event: those with one time who all had
  # it, or none did. `label` says a group's name.
  copies_of_people <- function(used, groups, one, label) {
    used <- used[used$group %in% groups, , drop = FALSE]
    each <- split(seq_len(nrow(used)), factor(used$group, groups))
    sets <- typed_again(lapply(Filter(length, each), function(at) matrix(c(used$time[at], used$event[at]), ncol = 2L, dimnames = list(row_said(used)[at], NULL))), 1:2)
    if (!length(sets)) return(NULL)
    names(sets) <- vapply(names(sets), label, "")
    copies_check(if (length(groups) > 1L) by_group(sets) else sets_words(sets[[1L]]), " in time and event", one,
                 copies_do(data.frame(p = rep(0, choose(length(groups), 2L)))))
  }

  # Across several measures: Holm's, or Benjamini and Hochberg's from ten
  # measures.
  across_method <- function(n) if (n >= 10L) "benjamini_hochberg" else "holm"
  across_words <- function(n) if (n >= 10L) "Benjamini and Hochberg's" else "Holm's"
  join_and <- function(x) if (length(x) <= 1L) paste(x) else paste(paste(x[-length(x)], collapse = ", "), "and", x[length(x)])

  # The chosen pairs' test in a test's name. One pair has nothing to
  # adjust; Tukey's (a Guide's) counts every pair, however few are chosen.
  adjusted_by <- function(s) switch(s$correction %||% "holm", bonferroni = "Bonferroni's", sidak = "Šidák's", "Holm's")
  chosen_words <- function(s) {
    pairs <- if (length(s$pairs) == 1L) "the chosen pair" else "the chosen pairs"
    if (identical(s$correction, "tukey")) paste("Tukey's test of", pairs) else
      if (length(s$pairs) == 1L) pairs else sprintf("%s with %s adjustment", pairs, adjusted_by(s))
  }

  the_test <- function(s, k, mixed = "") {
    test <- s$test %||% "default"
    matched <- (s$one_row_is %||% "sample") %in% c("experiment", "well")
    compare <- s[["compare"]] %||% "control"
    then <- switch(compare, "every pair" = "Tukey's test (Tukey-Kramer when the groups differ in size)",
                   pairs = chosen_words(s), "Dunnett's test")
    # The rank sums of several comparisons are adjusted; one's are not.
    several <- switch(compare, "every pair" = k > 2L, pairs = length(s$pairs) > 1L, k > 2L)
    ranks <- function(words) if (several) sprintf("%s with %s adjustment", words, adjusted_by(s)) else words
    # Of two groups the model itself gives the one comparison.
    if (nzchar(mixed)) return(paste0(switch(mixed,
      nested = "every well, with each experiment's culture as a grouping (a mixed model)",
      sample = "every value, with each sample as a grouping (a mixed model)",
      paste0(if (identical(s$one_row_is, "well")) "the wells averaged, then ", "a mixed model with each experiment's own level")),
      if (k > 2L) paste0(", then ", then)))
    if (identical(s$one_row_is, "well") && test == "default") return(paste0(
      "the wells averaged, then ", if (k == 2L) "the paired t-test" else paste0("ANOVA with the experiment as a block, then ", then)))
    switch(test,
      kruskal = ranks("Kruskal-Wallis test, then Dunn's test"),
      friedman = ranks("Friedman's test, then the rank sums within each experiment"),
      welch_anova = paste0("Welch's ANOVA, then ", if (compare == "every pair") "the Games-Howell test" else "Dunnett's T3 test"),
      mann_whitney = "Mann-Whitney test", wilcoxon = "Wilcoxon signed-rank test", student = "Student's t-test",
      if (k == 2L) (if (matched) "paired t-test" else "Welch's t-test") else paste0(
        if (matched) "ANOVA with the experiment as a block" else "one-way ANOVA", ", then ", then))
  }

  # Of two groups there is one comparison, which no test made for several
  # and no adjustment changed: none is named beside its p.
  one_comparison <- function(res, k) {
    if (k == 2L && nzchar(res$mixed %||% "") && nrow(res$comparisons)) res$comparisons$correction <- ""
    res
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

  # The methods in a paper's words. `per`: the results by measure, or the one
  # result of a table without: how many were measured and the test are said
  # for each measure, together where they are the same. `p`: the figure.
  methods <- function(s, per, long, k, ratios, versions, p = NULL) {
    together <- function(words, one) {
      said <- split(names(per), factor(words, levels = unique(words)))
      paste(vapply(names(said), function(w) paste0(one(said[[w]]), w), ""), collapse = "; ")
    }
    rows <- vapply(seq_along(per), function(i) {
      used <- long[long$used, , drop = FALSE]
      if (length(per) > 1L) used <- used[used$measure == names(per)[i], , drop = FALSE]
      gap <- isTRUE(per[[i]]$gap_mixed) || nrow(per[[i]]$left_out_blocks) > 0L
      if (identical(s$one_row_is, "well")) sprintf("in %d independent experiments, %d wells in all, each experiment's wells averaged",
                                                   length(unique(used$row)), nrow(used))
      else if (identical(s$one_row_is, "experiment"))
        sprintf("in %d independent experiments%s", length(unique(used$row)), if (gap) "" else ", each with every group")
      else if (identical(s$one_row_is, "repeat")) "as repeats of one sample in each group" else
      sprintf("in %s separate samples", paste(table(factor(used$group, levels = unique(long$group))), collapse = ", "))
    }, "")
    tests <- vapply(per, function(res) {
      test <- the_test(s, k, res$mixed %||% "")
      paste0(test, if (!grepl("Dunnett's test$", test)) " (two-sided)" else if (isFALSE(res$exact))
        " (two-sided; its p-values and intervals from the multivariate t, mvtnorm, with a fixed seed)" else
        " (two-sided; its p-values and intervals worked out exactly, by numerical integration)")
    }, "")
    what <- if (length(per) == 1L) paste(if (is.null(s$values_name)) "The values were" else paste(s$values_name, "was"), "measured", rows) else {
      values <- if (nzchar(s$values_name %||% "")) sprintf(" (%s)", s$values_name) else ""
      together(rows, function(m) paste0(join_and(m), values, if (length(m) > 1L) " were" else " was", " measured "))
    }
    by <- if (length(unique(tests)) == 1L) paste0(" by ", tests[[1L]]) else paste0(": ", together(tests, function(m) paste(join_and(m), "by ")))
    gaps <- unlist(lapply(names(per) %||% 1L, function(m) {
      b <- per[[m]]$left_out_blocks
      if (nrow(b)) sprintf(" %s%s was left out of the test because it lacks %s; it shows in the figure.", b$block,
                           if (length(per) > 1L) sprintf(" (%s)", m) else "", b$lacks)
    }))
    model <- if (any(vapply(per, function(res) nzchar(res$mixed %||% ""), NA)))
      " The mixed model was fitted by REML with nlme, its degrees of freedom nlme's own." else ""
    # Whose value was missing: the check's own words before its first stop.
    missing <- unlist(lapply(names(per) %||% 1L, function(m) {
      said <- per[[m]]$checks$text[per[[m]]$checks$kind == "gap_mixed"]
      if (length(said)) paste0(if (length(per) > 1L) paste0(m, ": "), sub("\\. The mixed model uses every value there is.*$", "", said))
    }))
    if (length(missing)) model <- paste0(model, " ", paste(missing, collapse = ". "), "; the mixed model used every other value.")
    control <- if ((s[["compare"]] %||% "control") == "control") paste(" with", s$control %||% unlist(s$groups)[1L] %||%
      as.character(per[[1L]]$groups$group[1L])) else ""
    paste0(what, ". Values were compared ", if (ratios) "as ratios (log2)" else "as measured",
           ". Groups were compared", control, by, ".", model, figures_show(s, ratios, p), left_out_words(long), paste(gaps, collapse = ""), " ",
           paste(sprintf("%s %s", names(versions), versions), collapse = "; "), ".")
  }

  # The line across each group and its bar: the mean with its 95%
  # interval, SD or SEM, or the median with the quartiles. Unless the
  # options say, the median for a rank test and the mean
  # otherwise.
  rank_tests <- c("kruskal", "friedman", "mann_whitney", "wilcoxon")
  middle <- function(s) {
    o <- s$options %||% list()
    line <- o$line_at %||% (if ((s$test %||% "") %in% rank_tests) "median" else "mean")
    if (identical(line, "median")) list(line = "median", bar = "quartiles") else list(line = "mean", bar = o$bar %||% "ci")
  }
  # The figure's axis: `even`, `doubling` or `tenfold`, the one of ratios
  # unless the options say. (Not s$options$axis, which would match axis_name.)
  axis_of <- function(s, ratios) s$options[["axis"]] %||% (if (isTRUE(ratios)) "doubling" else "even")
  # What the line and its bar are, in words. On an axis of doublings or tens
  # both are worked out on that scale: a geometric mean, its bar as far up
  # as down.
  middle_words <- function(m, scale) {
    logs <- scale != "even"
    if (m$line == "median") c("the median", "the quartiles") else
      c(if (logs) "the geometric mean" else "the mean",
        switch(m$bar, sd = paste0("the SD", if (logs) " on the log scale"), sem = paste0("the SEM", if (logs) " on the log scale"), "its 95% interval"))
  }
  # What stands behind the dots, in words.
  kind_words <- function(kind) switch(kind,
    box = " Box: the quartiles and the median of the dots, its whiskers to the last dot within 1.5 times its height.",
    violin = " Violin: how the dots spread.", "")
  # The figure in the methods' words.
  # `p`: the figure as it was drawn, which may not show every value.
  figures_show <- function(s, ratios, p = NULL) {
    m <- middle(s)
    said <- middle_words(m, axis_of(s, ratios))
    unseen <- missing_words(p)
    paste0(" Figures show ", if (any(grepl("(^| )[0-9,]+ (dot|value)s?\\b", unseen))) "the values, " else "every value, ", said[1L], " and ", if (m$line == "mean" && m$bar %in% c("sd", "sem")) sub("^the ", "its ", said[2L]) else
             sub("95% interval", "95% confidence interval", said[2L], fixed = TRUE),
           switch(s$options$kind %||% "dots", box = ", over a box of the quartiles and the median", violin = ", over a violin of their spread", ""), ". ",
           if (length(unseen)) paste0(sub(", where the axis", ", where the figure's axis", sub("^This axis", "The figure's axis", unseen)), " ", collapse = ""))
  }

  # A caption's words, wrapped to the figure's width, so none runs past its
  # edges; `width`: the figure's own, in inches; `margin`: names_under's. What
  # is read together stays on one line: "p = 0.05", "95% interval", "10 nM".
  caption_lines <- function(caption, s, width, margin = 0) {
    per_line <- floor(((s$figure$width %||% width) * 72 - margin) / ((s$options$text_size %||% 13) * 0.75 * 0.55))
    # A mark that is no space stands between them while the lines are made. None
    # of them is as long as the shortest line.
    kept <- gsub("(?<![^ (])([^ ]{1,10}) ([=<>≤≥≈]) (?=[−+-]?[0-9.][^ ]{0,13}(?: |$))", "\\1\ue000\\2\ue000", caption, perl = TRUE)
    kept <- gsub("(?<![^ (])([−+-]?[0-9](?:[0-9.,]{0,7}[0-9])?%?) (?=[\\p{L}°%][^ ]{0,14}(?: |$))", "\\1\ue000", kept, perl = TRUE)
    gsub("\ue000", " ", strwrap(kept, width = max(per_line, 30L)), fixed = TRUE)
  }

  # `value`, measured on a page that is never kept; the session's own plot
  # stays the current one. What is measured inside it shares the page.
  measuring <- FALSE
  measured <- function(value) {
    if (measuring) return(value)
    was <- grDevices::dev.cur()
    font <- sandhill_font$measured_in()
    page <- if (nzchar(font)) tempfile(fileext = ".pdf")
    if (is.null(page)) grDevices::pdf(NULL) else grDevices::cairo_pdf(page, family = font)
    mine <- grDevices::dev.cur()
    if (!is.null(page)) sandhill_font$forget()
    measuring <<- TRUE
    on.exit({
      measuring <<- FALSE
      if (!is.null(page)) sandhill_font$forget()
      grDevices::dev.off(mine)
      unlink(page)
      if (was > 1L) grDevices::dev.set(was)
    })
    force(value)
  }
  # The widths of `labels` in points at `size`, a little over what they take:
  # another device's letters may be wider.
  widths_of <- function(labels, size) {
    labels <- as.character(labels)
    of <- function(labels, size) {
      font <- grid::gpar(fontsize = size, fontfamily = sandhill_font$family())
      suppressWarnings(measured(vapply(labels, function(l)
        grid::convertWidth(grid::grobWidth(grid::textGrob(l, gp = font)), "bigpts", valueOnly = TRUE), numeric(1), USE.NAMES = FALSE)))
    }
    if (!exactly) return(1.05 * of(labels, size))
    key <- paste(sandhill_font$measured_in(), labels, sep = "\r")
    new <- !duplicated(key) & !key %in% names(unit_widths)
    unit_widths <<- c(unit_widths, stats::setNames(of(labels[new], 1000) / 1000, key[new]))
    1.05 * size * unname(unit_widths[match(key, names(unit_widths))])
  }
  # That page rounds a size to whole points, which is much for small words.
  # In panels whose width is known, where words may fill all of it, they are
  # measured large instead, each once.
  exactly <- FALSE
  unit_widths <- numeric()
  # The least size at which a figure's words can be read: 5 points, and more
  # in a picture of few dots, where Cairo leaves out letters of under 7.6 dots.
  readable <- function(s) {
    f <- s$figure
    if ((f$format %||% "png") %in% c("png", "tiff")) max(5, 7.7 * 72 / (f$dpi %||% 200)) else 5
  }
  # The parts of `word` that a line may end after. Chinese, Japanese and Korean
  # put no spaces between words: a line ends after any of their letters, but
  # none begins with what closes (a comma, a bracket, a small kana) or ends with
  # what opens. Any other word is one part.
  parts_of <- function(word) {
    code <- utf8ToInt(enc2utf8(word))
    own <- (code >= 0x1100 & code <= 0x11ff) | (code >= 0x2e80 & code <= 0x9fff) | (code >= 0xac00 & code <= 0xd7ff) |
      (code >= 0xf900 & code <= 0xfaff) | (code >= 0xff00 & code <= 0xffef) | code >= 0x20000
    if (!isTRUE(any(own))) return(word)
    letter <- strsplit(word, "")[[1L]]
    closes <- strsplit(")]},.;:!?% _/、。，．・：；？！％）］｝〕〉》」』】〗’”…—～ーぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ々゛゜ヽヾゝゞ°℃", "")[[1L]]
    opens <- strsplit("([{（［｛〔〈《「『【〖‘“", "")[[1L]]
    # A mark over the letter before it, and the later parts of a Korean one.
    joins <- (code >= 0x300 & code <= 0x36f) | (code >= 0x1160 & code <= 0x11ff) | code %in% c(0x3099, 0x309a) | (code >= 0xfe00 & code <= 0xfe0f)
    n <- length(letter)
    ends <- (own[-n] | own[-1L]) & !letter[-1L] %in% closes & !joins[-1L] & !letter[-n] %in% opens
    vapply(split(letter, c(0L, cumsum(ends))), paste, "", collapse = "", USE.NAMES = FALSE)
  }
  # `labels` with those wider than `room` points on lines that fit it, broken
  # after a space, _ or /, and a word wider than a line between its parts.
  # Nothing is left out, and no part is ever broken.
  folded <- function(labels, room, size) {
    labels <- as.character(labels)
    # A short unit, as (ng/ml), stays on one line where that is wide enough.
    pieces <- regmatches(labels, gregexpr("^[ _/]+|(?<= )\\([^ _()]{1,12}\\)[ _/]*|[^ _/]+[ _/]*", labels, perl = TRUE))
    wide <- utils::relist(widths_of(unlist(pieces), size), pieces)
    if (any(unlist(wide) > room & grepl("^\\(.*/", unlist(pieces)))) {
      pieces <- regmatches(labels, gregexpr("^[ _/]+|[^ _/]+[ _/]*", labels))
      wide <- utils::relist(widths_of(unlist(pieces), size), pieces)
    }
    parts <- lapply(seq_along(pieces), function(i) unlist(lapply(seq_along(pieces[[i]]), function(j) if (wide[[i]][j] > room) parts_of(pieces[[i]][j]) else pieces[[i]][j])))
    if (!identical(lengths(parts), lengths(pieces))) {
      pieces <- lapply(parts, as.character)
      wide <- utils::relist(widths_of(unlist(pieces), size), pieces)
    }
    vapply(seq_along(labels), function(i) {
      said <- ""
      line <- 0
      for (j in seq_along(pieces[[i]])) {
        # A space at a line's end takes no room.
        w <- wide[[i]][j]
        if (line > 0 && line + w - (if (endsWith(pieces[[i]][j], " ")) 0.29 * size else 0) > room) {
          said <- paste0(sub(" +$", "", said), "\n")
          line <- 0
        }
        said <- paste0(said, pieces[[i]][j])
        line <- line + w
      }
      if (nzchar(said)) said else labels[i]
    }, character(1))
  }
  lines_in <- function(labels) max(1L, lengths(strsplit(labels, "\n", fixed = TRUE)))
  # `labels` folded to `room`, and smaller than `size` only where a word is
  # wider than it or they take more than `most` lines, down to `least` points.
  # `wide`: the longest line, in points.
  fitted <- function(labels, room, size, most = Inf, least = 5) {
    repeat {
      on <- folded(labels, room, size)
      wide <- max(0, widths_of(unlist(strsplit(on, "\n", fixed = TRUE)), size))
      if (size <= least || (wide <= room && lines_in(on) <= most)) return(list(labels = on, size = size, wide = wide / 1.05))
      size <- max(least, 0.95 * size)
    }
  }
  # The names' and the numbers' size in a figure, in points.
  small_text <- function(s) s$figure$one_size %||% (0.8 * (s$options$text_size %||% 13))
  # Along a figure's x axis, in points: `left`, what stands before the first
  # panel (the axis's name and its numbers, the highest `high`), and `place`,
  # from one place to the next. `places`: the groups or rows along it, which
  # shows `beyond` more; `panels`: those side by side, each with its numbers;
  # `width`: the figure's own, in inches. On a figure page a panel's width is
  # known once the page is put together, and elsewhere what stands beside the
  # panels once a figure of several measures was drawn (sides_of). `wider`,
  # with the figure: what the axis's name takes on more lines than one.
  along_x <- function(s, high, places, beyond, panels, width) {
    size <- s$options$text_size %||% 13
    sides <- s$figure$sides
    if (!is.null(sides)) return(list(left = -size * sides[["before"]],
      place = max(1, ((s$figure$width %||% width) * 72 - size * sides[["beside"]]) / panels) / (places + beyond)))
    number <- nchar(format(signif(high, 2L), scientific = FALSE))
    numbers <- 1.2 + 0.45 * max(number, 2L)
    wider <- s$figure$wider %||% 0
    list(left = size * (1.5 + numbers) + wider,
         place = (s$figure$panel[1L] %||% max(((s$figure$width %||% width) * 72 - size * (1.5 + numbers * panels) - wider) / panels, 3 * size)) / (places + beyond))
  }
  # The names under a figure, none over another or out of the figure: side by
  # side where they fit, else on lines of their own, else at an angle, and
  # smaller only where they would take more than `part` of its height. A
  # figure page has one size: there they stand upright where they would lie
  # over one another at an angle, and are `over` where they do even so. So they
  # do beside panels of a known width that are too narrow to read them.
  # And where one would lean more than `own` points out of its panel, into the
  # one beside the place under it.
  # `at`: along_x's. Gives the labels, the theme that draws them so, the
  # lines of text that they take more than one line does, the points that
  # they add at the figure's left (`margin`), `free`, how far under the axis
  # they leave its name's place free where they lean into it, and how far to
  # the left each `leans`.
  names_under <- function(names, s, at, beyond, panels, part = 0.4, own = Inf) {
    base <- s$options$text_size %||% 13
    size <- small_text(s)
    n <- length(names)
    first <- (1 + beyond) / 2
    beside <- function(labels) {
      w <- widths_of(labels, size)
      all((w[-n] + w[-1L]) / 2 + 0.4 * size <= at$place) && w[1L] / 2 <= at$left + first * at$place && w[n] / 2 <= first * at$place + 0.4 * size &&
        (panels == 1L || (w[1L] + w[n]) / 2 + 0.4 * size <= 2 * first * at$place + at$left - 1.5 * base)
    }
    if (beside(names)) return(list(labels = names, theme = NULL, lines = 0, margin = 0))
    lower <- folded(names, at$place - 0.4 * size, size)
    if (lines_in(lower) <= 3L && beside(lower))
      return(list(labels = lower, theme = NULL, lines = (lines_in(lower) - 1) * 0.9 * size / base, margin = 0))
    one_size <- !is.null(s$figure$one_size)
    # A panel's width on a page is what the names' own margin has left of it.
    known <- !is.null(s$figure$panel)
    slant <- sqrt(0.5)
    # Letters that go below the line reach the next name sooner.
    tall <- if (one_size) 1 else if (all(grepl("^[A-Za-fh-ik-oq-xz0-9 .+*%<>=:'-]*$", names, perl = TRUE))) 0.74 else 0.93
    upright <- function(size) list(
      labels = names, theme = ggplot2::theme(axis.text.x = ggplot2::element_text(angle = 90, hjust = 1, vjust = 0.5, size = size)),
      lines = (max(widths_of(names, size)) - 0.8 * base) / base, margin = 0, over = at$place < tall * size)
    if (one_size && at$place * slant < 1.05 * size) return(upright(size))
    least <- if (is.null(s$figure$sides)) 0 else readable(s)
    margin <- 0
    repeat {
      # Longer names lean further out at the left, which leaves less between.
      for (i in 1:3) {
        place <- at$place - (if (known) 0 else margin / (n * panels))
        most <- max(1, floor(place * slant / (1.05 * size)))
        whole <- widths_of(names, size)
        room <- max(whole) / most
        labels <- names
        while (most > 1 && room < max(whole)) {
          labels <- folded(names, room, size)
          if (lines_in(labels) <= most) break
          room <- room * 1.1
          labels <- names
        }
        high <- lines_in(labels) * 0.95 * size
        wide <- widths_of(labels, size)
        margin <- max(margin, wide * slant + high * slant - at$left - (first + seq_len(n) - 1) * place)
      }
      reach <- (max(wide) + high) * slant
      if (one_size || size < 5 || size <= least || (reach <= part * 72 * (s$figure$height %||% 4) && place * slant >= 1.05 * size)) break
      size <- max(least, 0.93 * size)
    }
    if ((least && place * slant < 1.05 * size) || any((wide + high) * slant > own + (first + seq_len(n) - 1) * place))
      return(upright(max(least, min(small_text(s), at$place / 1.05))))
    theme <- ggplot2::theme(axis.text.x = ggplot2::element_text(angle = 45, hjust = 1, vjust = 1, size = size))
    # The line under the figure stands in what is left of its width.
    if (margin > 0) theme <- theme + ggplot2::theme(plot.margin = ggplot2::margin(base / 2, base / 2, base / 2, base / 2 + margin),
                                                    plot.caption.position = "plot")
    leans <- (wide + high) * slant
    free <- at$left + (first + seq_len(n) - 1) * place - 1.7 * base
    list(labels = labels, theme = theme, lines = (reach - 0.8 * base) / base, margin = margin, free = min(Inf, free[leans > free]), leans = leans)
  }
  # The measures' names, each over its panel: on more lines where one is wider
  # than its panel, `room` points, and smaller where a word is, but on a figure
  # page, which has one size; a word that is wider even so is `cut` (one as
  # wide as the panel, `full`, shows whole, as no strip clips it). As they
  # are while the panels' width is only guessed at. Gives the labels, their
  # size, how `wide` they are and the lines of text that they take more than
  # one line does.
  names_above <- function(names, s, room) {
    size <- small_text(s)
    known <- !is.null(s$figure$one_size) || !is.null(s$figure$sides)
    on <- fitted(names, if (known) room else Inf, size, least = s$figure$one_size %||% readable(s))
    list(labels = stats::setNames(on$labels, names), size = on$size, wide = on$wide, cut = on$wide / 1.05 > 1.02 * room, full = on$wide > 0.98 * room,
         lines = ((lines_in(on$labels) - 1) * 0.9 * on$size - (size - on$size)) / (s$options$text_size %||% 13))
  }
  # The names of the colours over a figure, on as many rows as keep them all
  # inside it: ggplot2 stands them over the middle of the panel, on one row
  # that goes out of the figure at both ends. Smaller only where a word is
  # wider than it, or their rows would take more than a fifth of its height. `left`: along_x's; `margin`:
  # names_under's, which moves them. Gives the labels, the guide and the
  # theme (none: one row, as ggplot2 has it) and the lines of text that they
  # take more than one row does.
  # `all`: the caller puts them over the whole figure with any ggplot2.
  names_over <- function(names, s, left, width, margin = 0, all = FALSE) {
    base <- s$options$text_size %||% 13
    size <- small_text(s)
    whole <- (s$figure$width %||% width) * 72 - margin
    # Over the whole figure where ggplot2 can: over its panel before 3.5.0.
    new <- utils::packageVersion("ggplot2") >= "3.5.0"
    room <- whole - left - base / 2
    # Each name's key, and the gaps on its two sides.
    key <- 18 + 1.1 * base
    n <- length(names)
    fits <- function(labels, across) {
      w <- widths_of(labels, size) + key
      sum(vapply(seq_len(across), function(k) max(w[seq(k, n, by = across)]), numeric(1))) + 0.5 * base <= room
    }
    if (fits(names, n)) return(list(labels = names, guide = NULL, theme = NULL, lines = 0))
    if (new || all) room <- whole - base
    repeat {
      rows <- Find(function(r) fits(names, ceiling(n / r)), seq_len(n))
      labels <- names
      if (is.null(rows)) {
        rows <- n
        labels <- folded(names, room - key - 0.5 * base, size)
      }
      tall <- rows * max(min(18, 1.3 * size), lines_in(labels) * 1.2 * size)
      # A word longer than the room is never broken: it is smaller too.
      inside <- fits(labels, ceiling(n / rows))
      if (!is.null(s$figure$one_size) || size <= 6 || (inside && (rows == 1L || tall <= 0.2 * 72 * (s$figure$height %||% 4)))) break
      size <- 0.95 * size
    }
    # Its rows stand close, so that the panel under them keeps its height.
    close <- grid::unit(0, "pt")
    theme <- ggplot2::theme(legend.text = ggplot2::element_text(size = size), legend.key.height = grid::unit(min(17.3, 1.25 * size), "pt"), legend.margin = ggplot2::margin(), legend.box.spacing = grid::unit(base / 2, "pt")) +
      if (new) ggplot2::theme(legend.key.spacing.y = close, legend.location = "plot") else ggplot2::theme(legend.spacing.y = close)
    list(labels = labels, guide = ggplot2::guide_legend(ncol = ceiling(n / rows), byrow = TRUE), theme = theme,
         lines = (tall - 18) / base - 1.5)
  }

  # The title and the axes' names, `words` (title, y and x, those that there
  # are): each as it is where it is no longer than the first of its `room`, in
  # points, else on lines no longer than the second, and smaller only where a
  # word is or they are more than three. Gives the labels and the size of
  # each, `cut`, those that are longer even so, and what they take more than
  # one line each does: `lines` of text over and under the axis, and how much
  # `wider`, in points, the name beside it is.
  long_words <- function(words, s, room) {
    size <- s$options$text_size %||% 13
    one <- s$figure$one_size
    on <- lapply(stats::setNames(nm = names(words)), function(what) {
      large <- one %||% (if (what == "title") 1.2 * size else size)
      if (widths_of(words[[what]], large) <= room[[what]][1L]) return(list(labels = words[[what]], size = large, wide = 0))
      fitted(words[[what]], room[[what]][2L], large, 3L, one %||% readable(s))
    })
    more <- function(what) if (is.null(on[[what]])) 0 else (lines_in(on[[what]]$labels) - 1) * 0.9 * on[[what]]$size
    c(on, list(cut = as.character(names(on)[vapply(names(on), function(what) on[[what]]$wide > max(room[[what]]), NA)]),
               lines = (more("title") + more("x")) / size, wider = more("y")))
  }
  # The same in a figure of one measure, `words` as they are asked for. The room
  # that they have shows only once it is drawn: `s$figure$around`,
  # whole_words's, without which each is as it is. `free`: names_under's.
  # `s$figure$frame`: what a page's frame takes of the figure, in points.
  names_around <- function(words, s, free = Inf) {
    words <- Filter(Negate(is.null), words)
    known <- s$figure$around
    if (is.null(known)) return(c(lapply(words, function(x) list(labels = x)), list(cut = character(), lines = 0, wider = 0, asked = words, free = free)))
    size <- s$options$text_size %||% 13
    all <- 72 * c(s$figure$width %||% 5, s$figure$height %||% 4) - (s$figure$frame %||% 0)
    on <- list(lines = 0, wider = 0)
    # More lines of one leave another less room.
    for (i in 1:3) {
      panels <- if (is.null(s$figure$panel)) all - size * known[c("beside", "around")] - c(on$wider, size * on$lines) else
        s$figure$panel * known[c("panels", "rows")] + c(0, size * known[["between"]])
      panels <- pmax(4 * size, panels)
      after <- size * (known[["beside"]] - known[["left"]])
      over <- size * known[["above"]]
      on <- long_words(words, s, list(title = panels[1L] + after - c(0, size / 2), x = panels[1L] + c(2 * min(size * known[["left"]], after), 0),
                                      y = panels[2L] + c(2 * min(over, size * (known[["around"]] - known[["above"]]), free), 0)))
    }
    c(on, list(asked = words, free = free))
  }
  # Their sizes, where they aren't the theme's own.
  sized_names <- function(on) {
    sizes <- list(plot.title = on$title$size, axis.title.y = on$y$size, axis.title.x = on$x$size)
    do.call(ggplot2::theme, lapply(Filter(Negate(is.null), sizes), function(size) ggplot2::element_text(size = size)))
  }
  # What a figure is too small for, in words that follow "too small for its".
  too_small <- function(cut) if (length(cut)) {
    axes <- setdiff(cut, "title")
    paste0(paste(c(if ("title" %in% cut) "title", if (length(axes)) if (length(axes) > 1L) "axes' names" else "axis's name"), collapse = " and its "),
           if (length(cut) > 1L) ", which are cut" else ", which is cut")
  }
  said_small <- function(cut) if (length(cut)) paste0("This figure is too small for its ", too_small(cut), ".")
  # The rows and the columns of a drawn figure's table `g`, in points: `tall`
  # and `across`, 0 for those of its panels, which stand in `rows` and `columns`.
  table_sizes <- function(g) {
    at <- g$layout[grepl("^panel", g$layout$name), , drop = FALSE]
    points <- function(x, panels, to) {
      got <- numeric(length(x))
      got[-panels] <- to(x[-panels], "bigpts", valueOnly = TRUE)
      got
    }
    columns <- sort(unique(at$l))
    rows <- sort(unique(at$t))
    list(across = points(g$widths, columns, grid::convertWidth), tall = points(g$heights, rows, grid::convertHeight), rows = rows, columns = columns)
  }
  # How far over the panel the axis's name may stand in the table `g`: up to
  # the figure's top, or to the names of the colours where they reach over it
  # from the middle over the panel, or over all. `across`, `tall`: its columns
  # and rows, the panel's too.
  over_panel <- function(g, across, tall) {
    at <- g$layout
    panel <- min(at$t[grepl("^panel", at$name)])
    rows <- seq_along(tall)
    keys <- which(grepl("^guide-box", at$name) & at$t < panel & vapply(g$grobs, inherits, NA, "gtable"))
    if (length(keys)) {
      k <- at[keys[1L], ]
      box <- sum(grid::convertWidth(g$grobs[[keys[1L]]]$widths, "bigpts", valueOnly = TRUE))
      left <- sum(across[seq_len(k$l - 1L)]) + (sum(across[k$l:k$r]) - box) / 2
      if (left < sum(across[seq_len(max(at$r[grepl("^ylab-l", at$name)]))])) return(sum(tall[rows > k$b & rows < panel]))
    }
    sum(tall[rows < panel])
  }
  # Whether `label` at `size` points is inside `room`, in the PDF and in the
  # picture on the screen, whose dots may make a word up to 4 % wider.
  inside_room <- function(label, size, room) {
    lines <- strsplit(label, "\n", fixed = TRUE)[[1L]]
    wide <- max(0, widths_of(lines, size)) / 1.05
    if (wide > room || 1.05 * wide <= room) return(wide <= room)
    if (!capabilities("cairo")) return(1.02 * wide <= room)
    was <- grDevices::dev.cur()
    page <- tempfile(fileext = ".png")
    font <- sandhill_font$measured_in()
    grDevices::png(page, 200, 200, res = 200, type = "cairo", family = if (nzchar(font)) font else sandhill_font$USUAL)
    mine <- grDevices::dev.cur()
    sandhill_font$forget()
    on.exit({
      sandhill_font$forget()
      grDevices::dev.off(mine)
      unlink(page)
      if (was > 1L) grDevices::dev.set(was)
    })
    all(vapply(lines, function(l) grid::convertWidth(grid::grobWidth(grid::textGrob(l, gp = grid::gpar(fontsize = size, fontfamily = sandhill_font$family()))),
                                                     "bigpts", valueOnly = TRUE), 1) <= room)
  }
  # The figure of one measure that `once` draws, with its title and its axes'
  # names whole. Where one runs out of it, it is drawn again with them on more
  # lines: names_around, for what stands around its panels, in lines of its
  # text, which its other words may change once more. A figure whose words
  # are all inside it stays as it was drawn first.
  whole_words <- function(s, once) {
    p <- once(s)
    before <- exactly
    on.exit(exactly <<- before)
    exactly <<- TRUE
    for (try in 1:5) {
      on <- attr(p, "sandhill_words")
      if (is.null(on$asked)) break
      size <- attr(p, "sandhill_drawn")$size
      all <- 72 * c(s$figure$width %||% 5, s$figure$height %||% 4) - (s$figure$frame %||% 0)
      at <- suppressWarnings(measured({
        g <- if (inherits(p, "gtable")) p else {
          one <- s$figure$one_size
          ggplot2::ggplotGrob(if (is.null(one)) p else sandhill_one_size(p + ggplot2::labs(caption = NULL), one))
        }
        z <- table_sizes(g)
        panel <- s$figure$panel %||% c((all[1L] - sum(z$across)) / length(z$columns), (all[2L] - sum(z$tall)) / length(z$rows))
        z$across[z$columns] <- panel[1L]
        z$tall[z$rows] <- panel[2L]
        # Several rows of panels share the axis's name.
        by_it <- z$rows[1L]:max(z$rows)
        c(left = sum(z$across[seq_len(z$columns[1L] - 1L)]), beside = sum(z$across[-z$columns]), above = over_panel(g, z$across, z$tall),
          around = sum(z$tall[-by_it]), between = sum(z$tall[setdiff(by_it, z$rows)]), panels = length(z$columns), rows = length(z$rows), wide = panel[1L] * length(z$columns), high = sum(z$tall[by_it]), top = sum(z$tall[seq_len(z$rows[1L] - 1L)]))
      }))
      after <- at[["beside"]] - at[["left"]]
      room <- list(title = at[["wide"]] + after, x = at[["wide"]] + 2 * min(at[["left"]], after),
                   y = at[["high"]] + 2 * min(at[["above"]], at[["around"]] - at[["top"]], on$free))
      whole <- all(vapply(setdiff(names(on$asked), on$cut), function(what)
        inside_room(on[[what]]$labels, on[[what]]$size %||% s$figure$one_size %||% (if (what == "title") 1.2 * size else size), room[[what]]), NA))
      if (whole && on$wider < (s$figure$wider %||% on$wider) + 0.5) break
      sides <- (at[c("left", "beside", "above", "around", "between")] - c(on$wider, on$wider, 0, size * on$lines, 0)) / size
      known <- s$figure$around
      s$figure$around <- c(if (is.null(known)) sides else pmax(sides, known[names(sides)]), at[c("panels", "rows")])
      s$figure$wider <- if (whole) on$wider else names_around(on$asked, s, on$free)$wider
      p <- once(s)
    }
    p
  }

  # `s` with all words smaller, down to `least` points, where those around the
  # panel would take more than `part` of the figure's height, or one is not
  # whole (`fits`); `lines`: how many lines of text they take in it. A figure
  # page writes at one size, whatever it leaves.
  leave_room <- function(s, lines, part = 0.5, fits = function(s) TRUE, least = 9) {
    repeat {
      size <- s$options$text_size %||% 13
      if (!is.null(s$figure$one_size) || size <= least || (size * lines(s) <= part * 72 * (s$figure$height %||% 4) && fits(s))) return(s)
      s$options$text_size <- 0.95 * size
    }
  }
  # The size of the words of the brackets `drawn` where the figure's height has
  # them too small to read: NULL where none are, or by less than `slack`.
  low_words <- function(s, drawn, slack = 0) {
    low <- unlist(lapply(drawn, function(br) if (isTRUE(attr(br, "low"))) br$words[1L]))
    if (length(low) && min(low) < readable(s) - slack) min(low)
  }
  # `s` with all words a little smaller, for the brackets `drawn` in it, each
  # what `brackets` gives, whose words the figure's height has too small to
  # read: the others take less of it then. None where they can be read, or
  # the smallest of the others, those of the line under the figure, could not.
  for_low <- function(s, drawn) {
    size <- s$options$text_size %||% 13
    if (!is.null(s$figure$one_size) || 0.95 * size * 0.75 < readable(s) || is.null(low_words(s, drawn))) return(NULL)
    s$options$text_size <- 0.95 * size
    s
  }

  # The figure's axis: `to` it and `back`. One in steps has no place for 0 or
  # less, which stand under all of it there (-Inf); `on` it they are NA.
  axis_fns <- function(scale) {
    if (scale == "even") return(list(to = identity, back = identity, on = identity))
    steps <- if (scale == "doubling") log2 else log10
    list(to = function(x) steps(pmax(x, 0)), back = if (scale == "doubling") function(x) 2^x else function(x) 10^x,
         on = function(x) ifelse(x > 0, x, NA_real_))
  }
  # The lowest and the highest of `x` that the axis `ax` shows, on it.
  ends_on <- function(x, ax) {
    x <- ax$to(x)
    x <- x[is.finite(x)]
    if (length(x)) range(x) else c(0, 1)
  }
  # The axis's ends as typed in Options…; none is at 0 or below on an axis in
  # steps, and none cuts a column off its foot at 0, or the columns' heights
  # would not compare.
  typed_ends <- function(o, scale) {
    ends <- c(o$axis_from %||% NA_real_, o$axis_to %||% NA_real_)
    if (scale != "even") ends[!is.na(ends) & ends <= 0] <- NA_real_
    else if (identical(o$kind, "bars")) {
      if (!anyNA(ends)) ends <- sort(ends)
      ends[c(isTRUE(ends[1L] > 0), isTRUE(ends[2L] < 0))] <- NA_real_
    }
    ends
  }
  # The middle of the values `v` and the ends of its bar, as `m` says, worked
  # out on the axis `ax`. NA where it has no place for them: no mean goes over
  # a value that it has none for, but a median may lie over it.
  middle_at <- function(v, m, ax) {
    v <- ax$to(v)
    n <- length(v)
    at <- if (m$line == "median") stats::quantile(v, c(0.5, 0.25, 0.75), names = FALSE) else {
      sdv <- if (n > 1L) stats::sd(v) else 0
      half <- switch(m$bar, sd = sdv, sem = sdv / sqrt(n), if (n > 1L) stats::qt(0.975, n - 1L) * sdv / sqrt(n) else 0)
      mean(v) + c(0, -1, 1) * half
    }
    if (!is.finite(at[1L])) at[] <- NA_real_
    if (!all(is.finite(at[2:3]))) at[2:3] <- NA_real_
    data.frame(mean = ax$back(at[1L]), low = ax$back(at[2L]), high = ax$back(at[3L]))
  }
  # `n` things of each of `what`, those there are, in words.
  counted_words <- function(n, what) {
    many <- c(box = "boxes", stats::setNames(paste0(what, "s"), what))
    join_and(sprintf("%s %s", format(n, big.mark = ",", trim = TRUE), ifelse(n == 1L, what, many[what]))[n > 0L])
  }
  # What an axis in steps has no place for, in words: `values`, those of the
  # table that the dots show, and what `stat` has no middle or bar for;
  # `shapes`, how many boxes or violins would hold such a value.
  no_place <- function(values, stat, kind, shapes) {
    n <- c(value = sum(values <= 0), if (kind == "bars") c(column = sum(is.na(stat$mean))), line = sum(is.na(stat$mean)), bar = sum(is.na(stat$low)),
           if (kind %in% c("box", "violin")) stats::setNames(shapes, kind))
    if (sum(n)) sprintf("This axis has no place for 0 or less: %s %s not drawn.", counted_words(n, names(n)), if (sum(n) == 1L) "is" else "are")
  }
  # The words under a figure, on their lines: none without words.
  lines_under <- function(words, s, ...) if (length(words <- c(words, if (is.null(s$figure$one_size)) sandhill_font$said()))) caption_lines(paste(words, collapse = " "), s, ...)

  # The brackets over a figure, `br` with a row for each (x, xend, label):
  # how high each stands (y; tick, its ends; room, the top of its words) and
  # how large all their words are (words, in points). `ends`: the lowest and
  # the highest of what is drawn, on the axis that `back` leads back from;
  # `places`: the groups or rows along the x axis, which shows `beyond` more;
  # `panels`: those side by side in the figure; `least`: the least step, as a
  # part of `ends`; `caption`: how many lines are under it; `around`: the other lines of words
  # over and under the axis; `width`: the figure's own, in inches; `view`: the
  # axis's typed ends, as `ends` (NA: automatic). Also `at`, where along the
  # x axis its words stand: over its middle, and in a panel of a known width
  # further in where it would cut them. Its attributes, for a figure page: `least`,
  # the height of the panel, in points, that leaves the words at their size
  # clear, and `narrow`, whether the panel is narrower than they are; for any
  # other figure `low`, whether its height has them smaller than can be read.
  brackets <- function(br, s, ends, back, places, beyond, panels, least, caption, around, width, view) {
    o <- s$options %||% list()
    size <- o$text_size %||% 13
    # A panel's true width and height, once a figure page has put it in place.
    panel <- s$figure$panel
    known <- !is.null(panel) || !is.null(s$figure$sides)
    # The axis shows from its lowest to over the highest bracket, or as typed.
    # An end that shows no value or leaves no place over them counts for none.
    lowest <- if (isTRUE(view[1L] < ends[2L])) view[1L] else ends[1L]
    highest <- if (isTRUE(view[2L] > ends[2L])) view[2L] else NA_real_
    # Along the x axis: the letters' widths in Helvetica, and a gap. All
    # count as wide as the widest, so that places and panels with the same
    # brackets have them alike.
    letters_wide <- max(vapply(strsplit(br$label, ""), function(l) sum(ifelse(l %in% c(" ", "."), 0.28, 0.57)), numeric(1))) + 0.3
    # Beside each panel stand the numbers of its axis, which goes on over
    # the brackets.
    point <- 1 / (if (is.null(panel)) along_x(s, back(if (is.na(highest)) ends[2L] + diff(ends) / 2 else highest), places, beyond, panels, width)$place
                  else panel[1L] / (places + beyond))
    middle <- (br$x + br$xend) / 2
    beside <- min(middle, places + 1 - middle) - (1 - beyond) / 2
    # A figure page writes every word at one size; elsewhere no words are
    # wider than their place in the panel, and further in only where they
    # could not be read there.
    in_place <- 2 * beside / (letters_wide * point)
    if (is.null(panel) && known) in_place <- max(in_place, readable(s))
    words <- s$figure$one_size %||% min(0.8 * size, in_place)
    wide <- letters_wide * words * point
    br$at <- if (known) inside_panel(middle, wide, places, beyond) else middle
    from <- pmin(br$x, br$at - wide / 2)
    to <- pmax(br$xend, br$at + wide / 2)
    # Each one's level, from 1, the lowest: over the shorter ones that it or
    # its words reach, and beside none of its own length that they reach.
    # Rounded: spans of one length differ in their last digits.
    span <- round(br$xend - br$x, 6)
    level <- integer(nrow(br))
    done <- integer()
    for (i in order(span, round(br$x, 6))) {
      reached <- done[from[done] < to[i] - 1e-6 & to[done] > from[i] + 1e-6]
      over <- max(0L, level[reached[span[reached] < span[i]]])
      level[i] <- min(setdiff(over + seq_len(length(reached) + 1L), level[reached]))
      done <- c(done, i)
    }
    # Up the y axis. The words are as tall in every figure, so in a low one,
    # or at a large size, they take more of its axis; where they would take
    # too much, they are smaller, so that no bracket crosses another's.
    levels <- max(level)
    lines <- around + 0.9 * caption + (if (is.null(o$title)) 0 else 1.7)
    # ggplot2 leaves a twentieth of the axis empty at each end.
    axis <- (if (is.null(panel)) max((s$figure$height %||% 4) * 72 - size * lines, 1.5 * size) else panel[2L]) / 1.1
    # A line of words and the space under it, up to the next bracket's ends.
    line <- 1.4
    label <- min(line * words / axis, 0.7 / (levels + 1))
    step <- least * diff(ends)
    if (is.na(highest)) {
      tall <- label * (ends[2L] - lowest) / (1 - label * (levels + 1))
    } else {
      # Under a typed end they take the place there is, as long as the words
      # can be read (and have the size a figure page writes at); under a lower
      # one the axis cuts them, as it does dots.
      shown <- highest - lowest
      place <- (highest - ends[2L]) / (levels + 1)
      if (place / shown * axis / line >= (s$figure$one_size %||% min(5, words))) {
        label <- min(label, place / shown)
        step <- min(step, place)
      }
      tall <- label * shown
    }
    step <- max(step, tall, 1e-9)
    y <- ends[2L] + step * level
    br$y <- back(y)
    br$tick <- back(y - step * 0.2)
    br$room <- back(y + max(0.75 * step, tall))
    br$words <- min(words, label * axis / line)
    br$axis <- axis
    attr(br, "low") <- 0.7 / (levels + 1) * axis / line < min(words, readable(s)) - 1e-6
    for_page(br, 1.1 * line * words * (levels + 1) / 0.7, s)
  }
  # What a panel shows on the axis `ax`, under its brackets if any, for its
  # numbers.
  shown_of <- function(drawn, br, ax) {
    marked <- !is.null(br) && nrow(br)
    data.frame(low = ax$back(drawn[1L]), high = ax$back(drawn[2L]), top = if (marked) max(br$room) else ax$back(drawn[2L]),
               axis = if (marked) br$axis[1L] else NA_real_)
  }
  # The brackets `br` (`label`: their words) with what a figure page asks of
  # its panels: `least`, and whether the one it has is narrower than the words.
  for_page <- function(br, least, s) {
    attr(br, "least") <- least
    attr(br, "narrow") <- !is.null(s$figure$panel) && max(widths_of(br$label, s$figure$one_size)) / 1.05 > s$figure$panel[1L]
    br
  }
  # What is said of a figure as it is drawn. `p` with it: its text's size,
  # asked for in `asked` and drawn in `s`, the ends typed for its axis, and the
  # sentence about what the axis has no place for.
  drawn_with <- function(p, asked, s, ends = NULL, no_place = NULL) {
    attr(p, "sandhill_drawn") <- list(asked = asked$options$text_size %||% 13, size = s$options$text_size %||% 13,
                                      ends = if (any(!is.na(ends))) ends, marks = s$options$marks %||% "p", no_place = no_place,
                                      lacks = sandhill_font$lacks(p))
    p
  }
  # What lies outside the figure's typed ends, `below` and `above`, which the
  # figure cuts off: how many (`n`), `what` they are, and the end as it was
  # typed. `figure`: its width and height, in inches; `panel`: its panel's, in
  # points, where known.
  cut_off <- function(p, figure, panel = NULL) {
    d <- attr(p, "sandhill_drawn")
    if (is.null(d$ends)) return(NULL)
    look <- suppressWarnings(measured({
      built <- ggplot2::ggplot_build(p)
      high <- if (!is.null(panel)) panel[2L] else {
        rows <- ggplot2::ggplot_gtable(built)$heights
        (figure$height %||% 4) * 72 - sum(grid::convertHeight(rows[grid::unitType(rows) != "null"], "bigpts", valueOnly = TRUE))
      }
      list(data = built$data, range = built$layout$panel_params[[1L]]$y.range, high = high,
           word = grid::convertHeight(grid::grobHeight(grid::textGrob("p = 0", gp = grid::gpar(fontsize = 1000))), "bigpts", valueOnly = TRUE) / 1000)
    }))
    kinds <- vapply(p$layers, function(l) class(l$geom)[1L], "")
    up <- function(y) (y - look$range[1L]) / diff(look$range) * look$high
    of <- function(kind) lapply(look$data[kinds == kind], function(x) data.frame(low = up(x$ymin %||% x$y), high = up(x$ymax %||% x$y), size = x$size[1L] %||% 0))
    dots <- do.call(rbind, of("GeomPoint"))
    # The first are the bars, the second the lines at their middles.
    bars <- of("GeomErrorbar")[[1L]]
    # Each p-value's words stand over its bracket. What has no place on the
    # axis (a 0 or less, on one in steps) is NA: not drawn, so not cut off.
    marks <- do.call(rbind, of("GeomText"))
    if (!is.null(marks)) marks$high <- marks$high + 1.4 * look$word * marks$size * ggplot2::.pt
    ends <- if (anyNA(d$ends)) d$ends else sort(d$ends)
    outside <- function(end, beyond) {
      if (is.na(end)) return(NULL)
      n <- vapply(list(marks, dots, bars), function(x) if (is.null(x)) 0L else sum(beyond(x), na.rm = TRUE), integer(1))
      if (!sum(n)) return(NULL)
      list(n = sum(n), what = join_and(c(if (n[1L]) counted_words(n[1L], if (d$marks == "stars") "mark" else "p-value"), if (n[2L]) counted_words(n[2L], "dot"),
                                         if (n[3L]) sprintf(if (n[3L] == 1L) "the end of %d bar" else "the ends of %d bars", n[3L]))), end = typed(end))
    }
    list(below = outside(ends[1L], function(x) x$low < 0), above = outside(ends[2L], function(x) x$high > look$high))
  }
  # A number of Options…, with every digit that was typed.
  typed <- function(x) sub("^-", "−", format(x, big.mark = ",", digits = 15L, scientific = FALSE, trim = TRUE))
  # `cut`, what a figure cuts off, in its reader's words.
  cut_words <- function(cut) unlist(lapply(c("below", "above"), function(where) if (!is.null(x <- cut[[where]]))
    sprintf("%s %s %s %s, where the axis %s.", x$what, if (x$n == 1L) "lies" else "lie", where, x$end, if (where == "below") "starts" else "ends")))
  # What a figure is too narrow for, in words that follow "too narrow for its":
  # whether its p-values and its measures' names are cut, and the names of its
  # groups lie over one another.
  too_narrow <- function(marks, measures, groups) {
    cut <- c(if (marks) "p-values", if (measures) "measures' names")
    said <- c(if (length(cut)) paste0(paste(cut, collapse = " and "), ", which are cut"), if (groups) "groups' names, which lie over one another")
    if (length(said)) paste(said, collapse = ", and its ")
  }
  # The same without what became of them, for words that are whole.
  in_short <- function(narrow) join_and(strsplit(gsub(", which (are cut|lie over one another)", "", narrow), ", and its | and ")[[1L]])
  # What the figure `p` doesn't show, in its reader's words.
  missing_words <- function(p) {
    d <- attr(p, "sandhill_drawn")
    c(d$no_place, cut_words(d$cut))
  }
  # The figure that `once` draws with the words under it about what its typed
  # ends cut off. They take room, and with less of it more may be cut off: it
  # is drawn again until they are true of it. A figure page has its own size
  # for it, and says there what it cuts off.
  as_cut <- function(s, once) {
    words <- NULL
    for (try in 1:5) {
      p <- once(words)
      cut <- cut_off(p, s$figure)
      attr(p, "sandhill_drawn")$cut <- cut
      if (!is.null(s$figure$one_size) || identical(cut_words(cut), words)) break
      words <- cut_words(cut)
    }
    p
  }
  # What Options… says of the figure: `size`, why its text is smaller than
  # asked, and what it is too narrow for; `no_place`, what its axis has no
  # place for; `below` and `above`, what lies outside its typed ends. Nothing
  # where all is as asked. `cut`: cut_off's.
  as_drawn <- function(p, cut = attr(p, "sandhill_drawn")$cut) {
    d <- attr(p, "sandhill_drawn")
    said <- list()
    if (isTRUE(d$size < d$asked - 0.05))
      said$size <- sprintf("%s points would leave the figure too little room: its words are drawn at %s.", typed(d$asked), num(round(d$size, 1L)))
    if (!is.null(d$narrow)) said$size <- paste(c(said$size, sprintf("The figure is too narrow for its %s.", d$narrow)), collapse = " ")
    small <- attr(p, "sandhill_words")$cut
    if (length(small)) said$size <- paste(c(said$size, sprintf("The figure is too small for its %s.", too_small(small))), collapse = " ")
    if (!is.null(d$low)) said$size <- paste(c(said$size, sprintf("The figure is too low for its %s: they are drawn at %s points.", if (d$marks == "stars") "stars" else "p-values",
                                                                 num(round(d$low, 1L)))), collapse = " ")
    if (length(d$lacks)) said$size <- paste(c(said$size, sandhill_font$missing(d$lacks)), collapse = " ")
    two <- attr(p, "sandhill_rows")
    if (!is.null(two)) said$rows <- sprintf("One row would be too narrow for its %s: its measures are in two rows%s.", in_short(two),
                                            if (is.null(high <- attr(p, "sandhill_high"))) "" else sprintf(", and it is %s mm tall", num(round(25.4 * high))))
    said$no_place <- d$no_place
    for (where in c("below", "above")) if (!is.null(x <- cut[[where]]))
      said[[where]] <- sprintf("%s %s %s %s: the figure cuts %s off.", x$what, if (x$n == 1L) "is" else "are", where, x$end, if (x$n == 1L) "it" else "them")
    if (length(said)) said
  }
  # Words `wide` (in places) over `middle`, moved in to where the panel shows
  # all of them; in its middle where it is narrower than they are.
  inside_panel <- function(middle, wide, places, beyond) {
    room <- pmax(0, (places + beyond - wide) / 2)
    pmin(pmax(middle, (places + 1) / 2 - room), (places + 1) / 2 + room)
  }
  # `p` with what a figure page needs to give its brackets, those of its
  # panels, and its names the room they take: brackets's attributes, whether
  # names of groups lie `over` one another and those of measures are `cut`,
  # and `again`, the figure drawn for a panel of the width and height, in
  # points, that it has there, and with its `measures`, how many it has, in so
  # many `rows` of panels. Without brackets the dots keep some height, `low`.
  # Those of several measures in one row, whose panels are narrow, keep as much
  # as their panel is wide, between five and ten lines of text.
  marked_for_page <- function(p, s, panels, again, over = FALSE, cut = FALSE, low = 8 * s$figure$one_size, measures = 1L) {
    panels <- Filter(Negate(is.null), panels)
    if (!is.null(s$figure$one_size)) {
      rows <- s$figure$rows %||% 1L
      least <- if (length(panels)) max(vapply(panels, attr, 1, "least")) else low
      size <- s$figure$one_size
      wide <- s$figure$panel[1L]
      attr(p, "sandhill_marks") <- list(
        least = if (rows > 1L) with_dots(least, size) else if (measures > 1L && !is.null(wide)) with_dots(least, size, min(10, max(5, wide / size))) else least,
        narrow = any(vapply(panels, attr, NA, "narrow")), over = isTRUE(over), cut = isTRUE(cut), panel = s$figure$panel, rows = rows, measures = measures,
        again = function(panel, rows = s$figure$rows) {
          s$figure[c("around", "wider")] <- NULL
          s$figure$panel <- panel
          s$figure$rows <- rows
          sandhill_one_size(again(s), s$figure$one_size)
        })
    }
    p
  }
  # How high a panel is, in points, that leaves its dots so many `lines` of text
  # of `size` under brackets that need it to be `least`.
  with_dots <- function(least, size, lines = 5) max(least, 0.7 * least + lines * size, (lines + 2) * size)

  # The figure: every value, the line and the bar the options say, one
  # bracket for each comparison with its p (or stars), the project's
  # colours, plain text (no bold). The groups' order and names
  # change the figure only; the table, the test and the words keep the
  # table's own. Several measures stand beside one another, and in two rows
  # where one would cut a p-value or a name and two do not. A figure page looks
  # at that itself, once it has given the figure its place.
  figure <- function(long, res, s) {
    p <- figure_in(long, res, s)
    narrow <- attr(p, "sandhill_drawn")$narrow
    if (is.null(narrow) || is.null(long$measure) || !is.null(s$figure$one_size)) return(p)
    two <- in_two_rows(long, res, s, p)
    if (is.null(two)) return(p)
    attr(two, "sandhill_rows") <- narrow
    two
  }
  # The figure with its measures in two rows of panels, or none where a word is
  # cut there too. It is as high as its words and dots need it, in whole
  # millimetres, up to a journal's page; with a height that was typed (`grows`
  # is not set) it has that one, and none where that leaves the dots less than
  # three lines of text. `one`: the figure in one row.
  in_two_rows <- function(long, res, s, one) {
    room <- function(p, high) {
      z <- suppressWarnings(measured(table_sizes(ggplot2::ggplotGrob(p))))
      c(wide = (72 * (s$figure$width %||% 5) - sum(z$across)) / length(z$columns), high = (72 * high - sum(z$tall)) / length(z$rows), around = sum(z$tall))
    }
    base <- s$figure$height %||% 4
    s$figure$rows <- 2L
    grows <- isTRUE(s$figure$grows)
    page <- 247 / 25.4
    high <- if (grows) max(base, min(2 * base, page)) else base
    alone <- room(one, base)[["high"]]
    for (try in 1:5) {
      s$figure$height <- high
      p <- figure_in(long, res, s)
      marks <- attr(p, "sandhill_brackets")
      if (!is.null(attr(p, "sandhill_drawn")$narrow)) return(NULL)
      at <- room(p, high)
      if (!grows) break
      size <- attr(p, "sandhill_drawn")$size
      # As low as leaves the dots their place, and no lower than wide panels
      # look well, but not higher than the one row's.
      need <- max(with_dots(marks$least %||% 0, size), min(0.6 * at[["wide"]], alone))
      need <- min(page, max(base, ceiling(25.4 / 72 * (at[["around"]] + 2 * need) - 0.05) / 25.4))
      if (abs(need - high) < 0.5 / 25.4) break
      high <- need
      # What stands beside the panels is known by now, whatever the height.
      s$figure$sides <- attr(p, "sandhill_sides")
    }
    # Dots pressed into a line would be no better than a word that is cut.
    if (isTRUE(marks$words < readable(s)) || at[["high"]] - 0.7 * (marks$least %||% 0) < 3 * attr(p, "sandhill_drawn")$size) return(NULL)
    if (high != base) attr(p, "sandhill_high") <- high
    p
  }
  # The figure with its measures in `s$figure$rows` rows of panels.
  figure_in <- function(long, res, s) {
    p <- whole_words(s, function(s) as_cut(s, function(cut) figure_once(long, res, s, cut)))
    # How wide the panels of several measures are shows once they are drawn.
    # Where a word is then not whole, they are drawn again for that width,
    # which their own words may change once more.
    whole <- attr(p, "sandhill_whole")
    if (is.null(whole)) return(p)
    exactly <<- TRUE
    on.exit(exactly <<- FALSE)
    for (try in 1:5) {
      sides <- sides_of(p)
      known <- s$figure$sides
      if (if (is.null(known)) whole(sides) else all(sides <= known + 0.02)) break
      s$figure$sides <- pmax(sides, known %||% sides)
      p <- figure_once(long, res, s, NULL)
    }
    # What was widest of all may have stood beside an earlier drawing, whose
    # axes had longer numbers: no word is said to be cut for that.
    if (!is.null(attr(p, "sandhill_drawn")$narrow)) {
      own <- s
      own$figure$sides <- sides_of(p)
      again <- figure_once(long, res, own, NULL)
      if (is.null(attr(again, "sandhill_drawn")$narrow) && all(sides_of(again) <= own$figure$sides + 0.02)) {
        s <- own
        p <- again
      }
    }
    attr(p, "sandhill_sides") <- s$figure$sides
    p
  }
  # What stands beside the panels of the figure `p`, for each point of its
  # text: `left`, before the first, and `beside`, in all; without the margin
  # that names_under gives it. And what stands `around` them, over and under
  # them in all, and how far that has their middle `off` the figure's. More of
  # each leaves less room, but names lean out of the figure sooner where less
  # stands before the first panel: `before` is `left` below 0.
  sides_of <- function(p) {
    size <- attr(p, "sandhill_drawn")$size
    all <- suppressWarnings(measured({
      z <- table_sizes(ggplot2::ggplotGrob(p))
      c(c(sum(z$across[seq_len(z$columns[1L])]), sum(z$across)) - attr(p, "sandhill_margin"), sum(z$tall[seq_len(z$rows[1L])]),
        sum(z$tall[-(z$rows[1L]:max(z$rows))]))
    }))
    c(left = all[1L], beside = all[2L], around = all[4L], off = abs(2 * all[3L] - all[4L]), before = -all[1L]) / size
  }
  figure_once <- function(long, res, s, cut) {
    asked <- s
    o <- s$options %||% list()
    groups <- unlist(s$groups) %||% unique(long$group)
    used <- long[long$used, , drop = FALSE]
    # Several measures: a panel for each, on its own axis; the
    # marks carry the p adjusted across the measures.
    measures <- if (!is.null(used$measure)) unique(long$measure) else NA_character_
    several <- !anyNA(measures)
    # Their panels stand in so many rows, and side by side in so many columns.
    in_rows <- if (several) s$figure$rows %||% 1L else 1L
    columns <- ceiling(length(measures) / in_rows)
    ratios <- isTRUE(res$ratios)
    scale <- axis_of(s, ratios)
    ax <- axis_fns(scale)
    # Each group keeps its colour whatever the order.
    colours <- colours_of(o, groups)
    # The order by the mean is the first measure's when there are several.
    first <- if (several) used[used$measure == measures[1L], , drop = FALSE] else used
    means <- vapply(groups, function(g) { v <- first$value[first$group == g]; c(mean(ax$to(v)), mean(v)) }, numeric(2))
    groups <- switch(o$order %||% "table", mean_up = groups[order(means[1L, ], means[2L, ])], mean_down = groups[order(-means[1L, ], -means[2L, ])], groups)
    shown <- shown_names(o, groups)
    m <- middle(s)
    marks <- o$marks %||% "p"
    cmp_all <- res$comparisons
    p_mark <- if (several) "p_across" else "p_adjusted"
    hidden <- 0L
    wells <- identical(s$one_row_is, "well")
    kind <- o$kind %||% "dots"
    # The line under the figure: the dots, then what the options have drawn.
    caption_of <- function(hidden) {
      matched <- (s$one_row_is %||% "sample") %in% c("experiment", "well")
      said <- middle_words(m, scale)
      sprintf("%sDots: every %s%s. %s: %s. Bar: %s.%s%s%s%s", if (wells) "Faint dots: every well. " else
                if (!is.null(s$faint_words)) paste0("Faint dots: ", s$faint_words, ". ") else "",
              s$each %||% if (matched) "experiment" else "value", if (matched && !isFALSE(o$join)) ", joined" else "",
              if (kind == "bars") "Column and line" else "Line", said[1L], said[2L], kind_words(kind),
              if (several && marks != "none") sprintf(" p: adjusted across the %d measures with %s.", length(measures),
                                                      across_words(length(measures))) else "",
              if (hidden && marks != "none") " Marked: the comparisons below p = 0.05." else "",
              if (kind == "bars" && scale != "even") " The columns do not start at 0: this axis has none." else "")
    }
    # The dots of a measure (of the only one, NA): the values, or the mean of
    # each experiment's wells, which the test counted, with each well `faint`
    # behind it.
    dots_of <- function(mm) {
      u <- if (several) used[used$measure == mm, , drop = FALSE] else used
      if (!wells) return(list(u = u))
      one <- stats::aggregate(value ~ row + group, data = u, FUN = mean)
      one$used <- TRUE
      list(u = one, faint = u)
    }
    stat_of <- function(u) do.call(rbind, lapply(seq_along(groups), function(i) data.frame(x = i, middle_at(u$value[u$group == groups[i]], m, ax))))
    # What no figure on this axis can show, and what its typed ends cut off, is
    # said under it, with or without the line about the dots.
    absent <- if (scale != "even") {
      # Of the groups that are drawn: a table of measures may hold others.
      all <- lapply(if (several) measures else NA_character_, function(mm) lapply(dots_of(mm), function(d) d[d$group %in% groups, , drop = FALSE]))
      no_place(unlist(lapply(all, function(d) (d$faint %||% s[["faint"]] %||% d$u)$value)), do.call(rbind, lapply(all, function(d) stat_of(d$u))), kind,
               sum(vapply(all, function(d) length(unique(d$u$group[d$u$value <= 0])), 1L)))
    }
    words_under <- function(hidden) c(if (!isFALSE(o$caption)) caption_of(hidden), absent, cut)
    # The names under the figure: beside numbers as high as the brackets take
    # the axis.
    top_of <- function(values) { high <- ends_on(values, ax); ax$back(high[2L] + diff(high) / 2) }
    # What the axis shows past the middles of the first and last group: about,
    # and by how wide each kind's shapes are.
    past <- c(dots = 0.36, bars = 0.6, box = 0.5, violin = 0.7)[[kind]]
    beyond_of <- function(s) if (!is.null(s$figure$sides)) past else if (kind %in% c("bars", "violin")) 0.7 else 0.5
    highest <- max(top_of(c(used$value, s[["faint"]]$value)), if (!several) typed_ends(o, scale)[2L], na.rm = TRUE)
    at_of <- function(s) {
      at <- along_x(s, highest, length(groups), beyond_of(s), columns, 5)
      # Before the first panel of a figure page stand its own numbers alone,
      # which may be shorter than another measure's: as little as they take.
      if (several && !is.null(s$figure$one_size)) at$left <- (s$options$text_size %||% 13) * (2.1 + 0.55 * nchar(format(trunc(top_of(first$value)), scientific = FALSE)))
      at
    }
    # Under a panel of the first row that has none below it stand the names too:
    # what is between it and its neighbours is theirs, their own panels aren't.
    own_of <- function(s) {
      size <- s$options$text_size %||% 13
      sides <- s$figure$sides
      if (columns == 1L || in_rows * columns == length(measures)) Inf else
        if (is.null(sides)) 1.5 * size else 0.9 * size * (sides[["beside"]] - sides[["left"]] - 0.5) / (columns - 1L)
    }
    under_of <- function(s) names_under(shown, s, at_of(s), beyond_of(s), columns, own = own_of(s))
    # `s` with the width that the names' margin leaves it, once the panels'
    # own is known.
    inside <- function(s, under) {
      if (!is.null(s$figure$sides)) s$figure$width <- (s$figure$width %||% 5) - under$margin / 72
      s
    }
    room_of <- function(s, under) at_of(s)$place * (length(groups) + beyond_of(s)) - under$margin / columns
    above_of <- function(s, under) if (several) names_above(measures, s, room_of(s, under))
    # Those below 0.05 alone where Options… asks so, each with its words.
    marked_of <- function(cmp) if (isTRUE(o$significant_only)) cmp[is.finite(cmp[[p_mark]]) & cmp[[p_mark]] < 0.05, , drop = FALSE] else cmp
    mark_words <- function(cmp) vapply(cmp[[p_mark]], if (marks == "stars") stars else pword, "")
    all_marks <- if (several && marks != "none" && nrow(cmp_all)) mark_words(marked_of(cmp_all))
    # What the panels are too narrow for, once their width is known, or would
    # be for words `spare` times as wide. A picture's dots make words a little
    # wider: p-values count so always; names go a little over their panel.
    narrow_of <- function(s, under = under_of(s), above = above_of(s, under), spare = 1) if (several && !is.null(s$figure$sides)) {
      room <- room_of(s, under)
      too_narrow(length(all_marks) && max(widths_of(unique(all_marks), readable(s))) / 1.05 * max(spare, 1.02) > room, if (spare > 1) above$wide * spare > room else above$cut, isTRUE(under$over))
    }
    said_narrow <- function(narrow) if (!is.null(narrow)) paste0("This figure is too narrow for its ", narrow, ".")
    caption_lines_of <- function(s, under, narrow) lines_under(c(words_under(isTRUE(o$significant_only)), said_narrow(narrow), said_small(words_of(s, under)$cut)), s, 5, under$margin)
    caption_high <- function(s, under, narrow = NULL)
      max(length(lines_under(if (!isFALSE(o$caption)) strrep("nine words ", 16L), s, 5, under$margin)), length(caption_lines_of(s, under, narrow)))
    # The axis's name, the title and the line under the figure run out of it
    # where they are longer than these, in points: the name stands over the
    # panel's middle, the title from its left, the line under its middle.
    y_name <- o$axis_name %||% paste0(s$values_name %||% "Value", if (nzchar(s$unit %||% "")) paste0(" (", s$unit, ")") else "")
    lengths_of <- function(s) {
      size <- s$options$text_size %||% 13
      sides <- size * s$figure$sides
      high <- 72 * (s$figure$height %||% 4)
      beside <- 72 * (s$figure$width %||% 5) - sides[["left"]]
      list(high = max(4 * size, high - sides[["around"]]), name = high - sides[["off"]],
           title = beside - size / 2, caption = beside + size / 2, whole = 72 * (s$figure$width %||% 5))
    }
    words_of <- function(s, under) {
      free <- under$free %||% Inf
      if (is.null(s$figure$sides)) {
        on <- names_around(list(title = o$title, y = y_name), s, free)
        # Beside several measures the width comes first: sides_of.
        if (several && is.null(s$figure$one_size)) on$asked <- NULL
        return(on)
      }
      room <- lengths_of(s)
      long_words(Filter(Negate(is.null), list(title = o$title, y = y_name)), s,
                 list(title = rep(room$title - under$margin, 2L), y = c(min(room$name, room$high + 2 * free), room$high)))
    }
    caption_wide <- function(caption, s) if (length(caption)) max(widths_of(caption, 0.75 * (s$options$text_size %||% 13))) / 1.05 else 0
    around_of <- function(above) if (several) 4.2 + above$lines else 2.7
    # What one more row of panels takes besides: its measures' names, and a gap.
    between <- function(above) if (in_rows > 1L) (in_rows - 1L) * (2 + above$lines) else 0
    # `s` with the height that one row's panels would have those of each in.
    one_row_of <- function(s, lines, above) {
      size <- s$options$text_size %||% 13
      if (in_rows > 1L) s$figure$height <- ((72 * (s$figure$height %||% 4) - size * (lines + between(above))) / in_rows + size * lines) / 72
      s
    }
    s <- leave_room(s, function(s) {
      under <- under_of(s)
      above <- above_of(s, under)
      around_of(above) + between(above) + under$lines + 0.9 * caption_high(s, under, narrow_of(s, under, above)) + (if (is.null(o$title)) 0 else 1.7) + words_of(s, under)$lines
    }, part = if (in_rows > 1L && isTRUE(s$figure$grows)) Inf else 0.5, fits = function(s) {
      under <- under_of(s)
      narrow <- narrow_of(s, under, spare = 1.05)
      is.null(narrow) && !length(words_of(s, under)$cut) && (is.null(s$figure$sides) || caption_wide(caption_lines_of(s, under, narrow), s) <= lengths_of(s)$whole)
    }, least = if (is.null(s$figure$sides)) 9 else max(9, readable(s) / 0.71))
    panel <- function(mm) {
      d <- dots_of(mm)
      u <- d$u
      faint <- d$faint
      u$x <- match(u$group, groups)
      u$x <- u$x + stats::ave(seq_along(u$x), u$group, FUN = function(i) (seq_along(i) - (length(i) + 1) / 2) * 0.05)
      if (wells) faint$x <- u$x[match(paste(faint$row, faint$group, sep = "\r"), paste(u$row, u$group, sep = "\r"))] +
        stats::ave(seq_along(faint$value), faint$row, faint$group, FUN = function(i) (seq_along(i) - (length(i) + 1) / 2) * 0.012)
      stat <- stat_of(u)
      cmp <- if (several && nrow(cmp_all)) cmp_all[cmp_all$measure == mm, , drop = FALSE] else cmp_all
      # Leave out those above 0.05: only the comparisons below it are
      # marked, and the line under the figure says so.
      if (nrow(cmp)) {
        all <- nrow(cmp)
        cmp <- marked_of(cmp)
        hidden <<- hidden + all - nrow(cmp)
      }
      br <- NULL
      # The faint dots too: no bracket goes through one.
      drawn <- ends_on(c(u$value, if (wells) faint$value, if (!wells) s[["faint"]]$value, stat$low, stat$high), ax)
      # A column stands on 0 (on 1 of an axis in steps), and so does the axis.
      if (kind == "bars") drawn <- range(drawn, 0)
      if (nrow(cmp) && marks != "none") {
        ends <- cbind(match(cmp$against, groups), match(cmp$group, groups))
        br <- data.frame(x = pmin(ends[, 1L], ends[, 2L]) + 0.04, xend = pmax(ends[, 1L], ends[, 2L]) - 0.04, label = mark_words(cmp))
        # Panels side by side are shorter: their brackets further apart.
        lines <- around + under$lines + 0.9 * caption_high(s, under, narrow) + (if (is.null(o$title)) 0 else 1.7)
        br <- brackets(br, one_row_of(inside(s, under), lines, above), drawn, ax$back, length(groups), if (is.null(s$figure$panel) && is.null(s$figure$sides)) 0.36 else past,
                       columns, if (several) 0.2 else 0.12, caption_high(s, under, narrow), around + under$lines, 5, if (several) NA_real_ else ax$to(typed_ends(o, scale)))
      }
      tag <- function(d) {
        if (several && !is.null(d) && nrow(d)) d$measure <- factor(mm, levels = measures)
        d
      }
      list(used = tag(u), stat = tag(stat), br = tag(br), faint = tag(faint), shown = shown_of(drawn, br, ax))
    }
    repeat {
      o <- s$options %||% list()
      under <- under_of(s)
      above <- above_of(s, under)
      narrow <- narrow_of(s, under, above)
      on <- words_of(s, under)
      around <- around_of(above) + on$lines
      hidden <- 0L
      panels <- lapply(if (several) measures else NA_character_, panel)
      # While the panels' width is only guessed at, so are the p-values.
      smaller <- if (!several || !is.null(s$figure$sides)) for_low(s, lapply(panels, `[[`, "br"))
      if (is.null(smaller)) break
      s <- smaller
    }
    gather <- function(what) do.call(rbind, lapply(panels, `[[`, what))
    used <- gather("used")
    stat <- gather("stat")
    br <- gather("br")
    faint <- gather("faint")
    # No box or violin of only some of its values.
    shaped <- if (scale == "even") used else used[stats::ave(used$value, paste(used$measure, used$group, sep = "\r"), FUN = min) > 0, , drop = FALSE]
    used$value <- ax$on(used$value)
    if (!is.null(faint)) faint$value <- ax$on(faint$value)
    p <- ggplot2::ggplot()
    if ((s$one_row_is %||% "sample") %in% c("experiment", "well") && !isFALSE(o$join))
      p <- p + ggplot2::geom_line(data = used, ggplot2::aes(x = x, y = value, group = row), colour = "grey62", linewidth = 0.3, na.rm = TRUE)
    fields <- s[["faint"]]
    if (!wells && !is.null(fields) && nrow(fields)) {
      # The image Guide's fields, each faint at its sample's place.
      faint <- fields
      key <- paste(used$row, used$group, sep = "\r")
      faint$x <- used$x[match(paste(faint$row, faint$group, sep = "\r"), key)] +
        stats::ave(seq_along(faint$value), faint$row, faint$group, FUN = function(i) (seq_along(i) - (length(i) + 1) / 2) * 0.006)
      faint$value <- ax$on(faint$value)
      faint <- faint[is.finite(faint$x), , drop = FALSE]
      p <- p + ggplot2::geom_point(data = faint, ggplot2::aes(x = x, y = value, colour = group), size = 1.1, alpha = 0.45, na.rm = TRUE) +
        ggplot2::scale_colour_manual(values = colours, guide = "none")
    }
    if (wells && !is.null(faint)) {
      p <- p + ggplot2::geom_point(data = faint, ggplot2::aes(x = x, y = value, colour = group), size = 1.1, alpha = 0.45, na.rm = TRUE) +
        ggplot2::scale_colour_manual(values = colours, guide = "none")
    }
    if (kind == "bars")
      # (Not stacked: ggplot2 before 3.5 warns of a column without a height.)
      p <- p + ggplot2::geom_col(data = stat, ggplot2::aes(x = x, y = mean, fill = groups[x]), position = "identity", alpha = 0.45, width = 0.6, colour = "black", linewidth = 0.3, na.rm = TRUE)
    if (kind == "box")
      p <- p + ggplot2::geom_boxplot(data = shaped, ggplot2::aes(x = match(group, groups), y = value, group = group), width = 0.5, outlier.shape = NA, fill = NA)
    if (kind == "violin")
      p <- p + ggplot2::geom_violin(data = shaped, ggplot2::aes(x = match(group, groups), y = value, group = group), width = 0.7, fill = NA)
    p <- p +
      ggplot2::geom_errorbar(data = stat, ggplot2::aes(x = x, ymin = low, ymax = high), width = 0.1, linewidth = 0.4, na.rm = TRUE) +
      ggplot2::geom_errorbar(data = stat, ggplot2::aes(x = x, ymin = mean, ymax = mean), width = 0.36, linewidth = 0.7, na.rm = TRUE) +
      ggplot2::geom_point(data = used, ggplot2::aes(x = x, y = value, fill = group), shape = 21,
                          size = switch(o$dot_size %||% "medium", small = 1.8, large = 3.6, 2.6), stroke = 0.4, na.rm = TRUE) +
      ggplot2::scale_fill_manual(values = colours, guide = "none")
    if (!is.null(br) && nrow(br)) {
      p <- p + ggplot2::geom_blank(data = br, ggplot2::aes(x = x, y = room)) +
        ggplot2::geom_segment(data = br, ggplot2::aes(x = x, xend = xend, y = y, yend = y), linewidth = 0.3) +
        ggplot2::geom_segment(data = br, ggplot2::aes(x = x, xend = x, y = y, yend = tick), linewidth = 0.3) +
        ggplot2::geom_segment(data = br, ggplot2::aes(x = xend, xend = xend, y = y, yend = tick), linewidth = 0.3) +
        ggplot2::geom_text(data = br, ggplot2::aes(x = at, y = y, label = label), vjust = -0.4,
                           size = min(br$words) / ggplot2::.pt)
    }
    caption <- lines_under(c(words_under(hidden > 0L), said_narrow(narrow), said_small(on$cut)), s, 5, under$margin)
    p <- p + ggplot2::scale_x_continuous(breaks = seq_along(groups), labels = under$labels, expand = ggplot2::expansion(add = 0.5)) +
      ggplot2::labs(x = NULL, y = on$y$labels, title = on$title$labels, caption = if (length(caption)) paste(caption, collapse = "\n")) +
      ggplot2::theme_classic(base_size = o$text_size %||% 13) +
      ggplot2::theme(text = ggplot2::element_text(face = "plain", family = sandhill_font$family()), plot.title = ggplot2::element_text(face = "plain"),
                     plot.caption = ggplot2::element_text(hjust = 0.5, size = ggplot2::rel(0.75)),
                     strip.background = ggplot2::element_blank(), strip.text = ggplot2::element_text(face = "plain")) + under$theme + sized_names(on)
    if (several) p <- p + ggplot2::facet_wrap(ggplot2::vars(measure), scales = "free_y", nrow = in_rows, labeller = ggplot2::as_labeller(above$labels))
    if (several && !above$cut && (above$full || !is.null(s$figure$sides))) p <- p + ggplot2::theme(strip.clip = "off")
    if (!is.null(s$figure$sides)) {
      p <- p + ggplot2::theme(strip.text = ggplot2::element_text(size = above$size))
      if (caption_wide(caption, s) > lengths_of(s)$caption) p <- p + ggplot2::theme(plot.caption.position = "plot")
    }
    # The axis's ends crop the view and never drop a value from what is
    # drawn (coord_cartesian, not the scale's limits); either may stay
    # automatic. Several measures each keep their own axis.
    ends <- if (several) c(NA_real_, NA_real_) else typed_ends(o, scale)
    if (scale != "even") p <- p + stretched_axis(scale, gather("shown"), ends, small_text(s))
    if (any(!is.na(ends))) p <- p + ggplot2::coord_cartesian(ylim = ends)
    p <- drawn_with(p, asked, s, if (!several) ends, absent)
    attr(p, "sandhill_drawn")$narrow <- narrow
    if (is.null(s$figure$one_size)) attr(p, "sandhill_drawn")$low <- low_words(s, lapply(panels, `[[`, "br"), 0.05)
    attr(p, "sandhill_margin") <- under$margin
    attr(p, "sandhill_words") <- on
    if (!is.null(br)) attr(p, "sandhill_brackets") <- list(words = min(br$words), least = max(vapply(Filter(Negate(is.null), lapply(panels, `[[`, "br")), attr, 1, "least")))
    # Whether every word of a figure drawn for panels of a width that was only
    # guessed at is whole with what stands beside them, sides_of's.
    if (several && is.null(s$figure$one_size)) attr(p, "sandhill_whole") <- function(sides) {
      s$figure$sides <- sides
      now <- under_of(s)
      room <- room_of(s, under)
      left <- at_of(s)$left
      place <- room / (length(groups) + past)
      s$figure$sides <- NULL
      as_guessed <- room / room_of(s, under)
      s$figure$sides <- sides
      other <- words_of(s, now)
      least <- readable(s)
      size <- o$text_size %||% 13
      same <- c("labels", "theme", "lines")
      # A p-value whose panel is a little narrower may still be inside it.
      (is.null(br) || (min(br$words) >= least && (as_guessed >= 0.98 ||
         (as_guessed >= 0.9 && all(abs(br$at - (length(groups) + 1) / 2) * place + widths_of(br$label, min(br$words)) / 2 <= room / 2))))) &&
        (identical(now[same], under[same]) || as_guessed >= 0.98) &&
        all(under$leans <= under$margin + 1 + left + ((1 + past) / 2 + seq_along(groups) - 1) * place) &&
        max(widths_of(measures, above$size)) / 1.05 * 1.02 <= room &&
        identical(other$y$labels, y_name) && (is.null(o$title) || identical(other$title$labels, o$title)) &&
        caption_wide(caption, s) <= lengths_of(s)$caption && 0.75 * size >= min(0.75 * (asked$options$text_size %||% 13), least)
    }
    marked_for_page(p, asked, lapply(panels, `[[`, "br"), function(s) figure(long, res, s), under$over, above$cut, measures = length(measures))
  }

  # The figure page asks for each figure as an object, every
  # word at one size, and puts the figures together itself.
  kept <- new.env(parent = emptyenv())
  draw <- function(p, f) {
    if (identical(f$format, "object")) {
      if (!is.null(f$one_size)) p <- sandhill_one_size(p, f$one_size)
      assign("plot", p, envir = kept)
      return(invisible(NULL))
    }
    dir.create(dirname(f$file), recursive = TRUE, showWarnings = FALSE)
    width <- f$width %||% 5
    height <- attr(p, "sandhill_high") %||% f$height %||% 4
    dpi <- f$dpi %||% 200
    family <- attr(p, "sandhill_font") %||% sandhill_font$family()
    if (!nzchar(family)) family <- sandhill_font$USUAL
    seed <- get0(".Random.seed", envir = .GlobalEnv, inherits = FALSE)
    on.exit(if (!is.null(seed)) assign(".Random.seed", seed, envir = .GlobalEnv))
    switch(f$format %||% "png",
      # Cairo's PDF writes any letter (the β of IL-1β); R's own PDF
      # device only those of its one-byte encoding.
      pdf = if (capabilities("cairo")) grDevices::cairo_pdf(f$file, width = width, height = height, family = family)
            else grDevices::pdf(f$file, width = width, height = height),
      svg = grDevices::svg(f$file, width = width, height = height, family = family),
      tiff = {
        if (!capabilities("tiff")) stop("This R cannot write TIFF: save as PDF or PNG.")
        grDevices::tiff(f$file, width = round(width * dpi), height = round(height * dpi), res = dpi, compression = "lzw", family = family,
                        type = if (capabilities("cairo")) "cairo" else getOption("bitmapType"))
      },
      grDevices::png(f$file, width = round(width * dpi), height = round(height * dpi), res = dpi, family = family,
                     type = if (capabilities("cairo")) "cairo" else getOption("bitmapType")))
    device <- grDevices::dev.cur()
    # A figure put together from parts (the survival curves over their
    # numbers at risk) is a gtable, drawn as it is.
    tryCatch(if (inherits(p, "gtable")) grid::grid.draw(p) else print(p), finally = grDevices::dev.off(device))
    invisible(f$file)
  }

  # Several measures in one table: each measure tested as
  # one table would be, the same test for all; the comparisons put
  # together with a Measure column and each p adjusted across them
  # (p_across); one figure with a panel for each.
  run_measures <- function(s) {
    long <- read_measures(s)
    measures <- unlist(s$measures)
    groups <- unlist(s$groups) %||% unique(long$group)
    k <- length(groups)
    design <- list(groups = groups, compare = s[["compare"]] %||% "control", control = s$control %||% groups[1L],
                   pairs = s$pairs, one_row_is = s$one_row_is %||% "sample", compare_as = s$compare_as %||% "differences",
                   test = s$test, correction = s$correction)
    counts <- long[long$used & long$group %in% groups, , drop = FALSE]
    one <- if (identical(s$one_row_is, "experiment")) averaged(counts, c("measure", "group", "row"))
    # Said and drawn as the wells of a table of one measure.
    if (!is.null(one)) s$one_row_is <- "well"
    per <- lapply(measures, function(m) {
      used <- one %||% counts
      used <- used[used$measure == m, , drop = FALSE]
      tryCatch(one_comparison(sandhill_stats$compare_groups(list(value = used$value, group = used$group, block = used$row), design), k),
               sandhill_no_answer = identity)
    })
    names(per) <- measures
    # Measures without an answer, those with the same words together. The
    # p-values are adjusted across every measure, so the others wait.
    none <- vapply(per, inherits, logical(1), "sandhill_no_answer")
    if (any(none)) {
      if (length(per) == 1L) stop(per[[1L]])
      why <- vapply(per[none], conditionMessage, "")
      why <- vapply(unique(why), function(w) paste0(join_and(names(why)[why == w]), ": ", w), "")
      sandhill_stats$no_answer(paste(c(why, if (!all(none)) "The other measures wait for it, as every p-value is adjusted across all of them."), collapse = " "),
                               paste(sprintf("%s: %s", names(per)[none], vapply(per[none], `[[`, "", "r_words")), collapse = "; "))
    }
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
    # nlme and mvtnorm, when a measure's test used them.
    for (r in per) versions <- c(versions, r$versions[setdiff(names(r$versions), names(versions))])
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
    p <- drawn <- NULL
    figures <- list()
    if (all(can) && !is.null(s$figure) && requireNamespace("ggplot2", quietly = TRUE)) {
      p <- sandhill_font$lettered(function() figure(long, list(ratios = ratios, comparisons = cmp), s))
      draw(p, s$figure)
      drawn <- as_drawn(p)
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
    if (!is.null(one)) checks <- rbind(checks, averaged_check("experiment", "group"))
    checks <- rbind(copies_of_groups(counts, s, cmp), checks)
    tests <- vapply(per, function(r) the_test(s, k, r$mixed %||% ""), "")
    alike <- length(unique(tests)) == 1L
    methods_text <- paste0(methods(s, per, long, k, ratios, versions, p),
                           sprintf(" Each of the %d measures was compared %s, and the p-values of all %d comparisons were adjusted across the measures with %s method.",
                                   length(measures), if (alike) "alike" else "on its own", nrow(cmp), across_words(length(measures))))
    list(can_test = all(can), why = why,
         test = paste0(if (alike) paste0("For each measure, ", tests[[1L]]) else
                         paste(vapply(unique(tests), function(t) paste0(join_and(measures[tests == t]), ": ", t), ""), collapse = "; "),
                       "; ", across_words(length(measures)), " across the measures"),
         sentence = sentence, overall = overall, comparisons = cmp, groups = gather("groups"), checks = checks,
         spread = NULL, left_out_blocks = gather("left_out_blocks"), left_out = long[!long$used, c("measure", "line", "row", "group", "reason")],
         methods = methods_text, figures = figures, drawn = drawn, drawn_high = attr(p, "sandhill_high"), versions = as.list(versions), measures = measures, across = across)
  }

  # Two things varied: the table as New Table… writes it. Its
  # first line names the column's thing over each repeat (a name over only
  # the first of its repeats, as a merged cell pastes, carries on), its
  # second the repeats' names; the first column the rows' names.
  read_two_way <- function(s) {
    t <- read_cells(s)
    groups <- trimws(names(t)[-1L])
    for (j in seq_along(groups)) if (!nzchar(groups[j]) && j > 1L) groups[j] <- groups[j - 1L]
    reps <- if (nrow(t)) trimws(as.character(unlist(t[1L, -1L]))) else character()
    body <- t[-1L, , drop = FALSE]
    lines <- lines_of(t)[-1L]
    long <- do.call(rbind, lapply(seq_along(groups), function(j) {
      cells <- trimws(body[[j + 1L]])
      data.frame(row = trimws(body[[1L]]), group = rep(groups[j], nrow(body)), rep = rep(reps[j], nrow(body)),
                 value = suppressWarnings(as.numeric(cells)), .line = lines, .column = rep(j, nrow(body)), .text = cells,
                 stringsAsFactors = FALSE)
    }))
    long <- leave_out(long, s, function(long, o) long$row == o$row & paste(long$group, long$rep, sep = " · ") == o$group)
    long <- long[nzchar(long$row), , drop = FALSE]
    bad <- which(long$used & !is.finite(long$value))
    if (length(bad)) stop(sprintf("%s, %s · %s: “%s” is not a number. Type a number, or leave it out with a reason.",
                                  long$row[bad[1L]], long$group[bad[1L]], long$rep[bad[1L]], long$.text[bad[1L]]))
    rownames(long) <- NULL
    read_cells_done(long)
  }

  two_way_words <- function(s) {
    row_thing <- tolower(s[["row_name"]] %||% "row")
    plural <- function(w) if (grepl("s$", w)) w else paste0(w, "s")
    list(row = row_thing, rows = plural(row_thing), column = tolower(s$column_name %||% "column"))
  }

  two_way_test <- function(s) {
    w <- two_way_words(s)
    compare <- s[["compare"]] %||% "control"
    then <- if (compare == "every pair") "Tukey's test" else if (compare == "pairs") chosen_words(s) else "Dunnett's test"
    first <- switch(s$repeat_is %||% "sample", experiment = "Two-way ANOVA with the experiment as a block",
                    subject = "A mixed model of both, each subject followed down its column", "Two-way ANOVA")
    paste0(first, ", ", switch(s$inside %||% "rows",
      cells = "then every place with every other (Tukey's test)",
      main = paste0("without the interplay, then ", then, " on the ", w$column),
      paste0("then ", then, " inside each ", w$row, "; Holm's across the ", w$rows)))
  }

  # The values of one experiment, or of one subject, in a place averaged.
  averaged_places <- function(used, s) if (isTRUE(s$repeat_is %in% c("experiment", "subject"))) averaged(used, c("row", "group", "rep"), s$repeat_is)

  # How many there are, as the test counted them: the values in a place, the
  # experiments and the subjects of a column; whether every experiment is in
  # every place.
  counted <- function(used, s) {
    rows <- unlist(s$rows) %||% unique(used$row)
    groups <- unlist(s$groups) %||% unique(used$group)
    by <- table(used$rep, factor(paste(used$row, used$group, sep = "\r"), levels = outer(rows, groups, paste, sep = "\r")))
    said <- function(n) paste(unique(range(n)), collapse = " to ")
    list(place = said(colSums(by)), experiments = nrow(by), whole = all(by > 0L),
         subjects = said(vapply(groups, function(g) length(unique(used$rep[used$group == g])), 1L)))
  }

  # The most places whose every pair is marked over a figure: 15 brackets.
  # Options… says so where there are more (the app's `MOST_PLACES`).
  most_places <- 6L

  # The columns' `names` over the figure where they are compared over every
  # row, with the p-value (`said`) of each comparison after its column's: with
  # what, too, unless all are with the one that the caption names.
  names_with_p <- function(names, groups, cmp, said) {
    one <- length(unique(cmp$against)) == 1L
    with <- if (one) "" else paste(" with", names[match(cmp$against, groups)])
    after <- split(paste0(said, with), factor(cmp$group, groups))
    mapply(function(name, p) paste(c(name, p), collapse = ", "), names, after, USE.NAMES = FALSE)
  }

  # Grouped dots: a cluster for each row, a colour for each column; a bracket
  # for each comparison inside its cluster, or of every place with every other
  # where they are few, or the p-values after the columns' names where these
  # are compared over every row; bars, boxes or violins behind the dots as
  # Options… says.
  figure_two_way <- function(long, res, s) whole_words(s, function(s) as_cut(s, function(cut) figure_two_way_once(long, res, s, cut)))
  figure_two_way_once <- function(long, res, s, cut) {
    asked <- s
    o <- s$options %||% list()
    rows <- unlist(s$rows) %||% unique(long$row)
    groups <- unlist(s$groups) %||% unique(long$group)
    used <- long[long$used, , drop = FALSE]
    one <- averaged_places(used, s)
    faint <- if (!is.null(one)) used
    used <- one %||% used
    scale <- axis_of(s, res$ratios)
    ax <- axis_fns(scale)
    colours <- colours_of(o, groups)
    # The order by the mean: over the rows, each counting the same, and
    # alike in every cluster.
    means <- vapply(groups, function(g) { d <- used[used$group == g, , drop = FALSE]; c(mean(tapply(ax$to(d$value), d$row, mean)), mean(tapply(d$value, d$row, mean))) }, numeric(2))
    groups <- switch(o$order %||% "table", mean_up = groups[order(means[1L, ], means[2L, ])], mean_down = groups[order(-means[1L, ], -means[2L, ])], groups)
    m <- middle(s)
    nc <- length(groups)
    w <- 0.8 / nc
    pos <- function(r, g) match(r, rows) + (match(g, groups) - (nc + 1) / 2) * w
    reps <- unique(used$rep)
    x_of <- function(d) pos(d$row, d$group) + (match(d$rep, reps) - (length(reps) + 1) / 2) * min(0.012, w / (2 * length(reps)))
    used$x <- x_of(used)
    # Each value faint behind its experiment's or its subject's mean.
    if (!is.null(faint)) faint$x <- x_of(faint) +
      stats::ave(seq_along(faint$value), faint$row, faint$group, faint$rep, FUN = function(i) (seq_along(i) - (length(i) + 1) / 2) * 0.008)
    stat <- do.call(rbind, lapply(rows, function(r) do.call(rbind, lapply(groups, function(g) {
      v <- used$value[used$row == r & used$group == g]
      if (length(v)) data.frame(group = g, x = pos(r, g), middle_at(v, m, ax))
    }))))
    cmp <- res$comparisons
    marks <- o$marks %||% "p"
    p_mark <- if (!is.null(cmp$p_across)) "p_across" else "p_adjusted"
    inside <- s$inside %||% "rows"
    marked <- nrow(cmp) > 0L && marks != "none" &&
      switch(inside, rows = , main = TRUE, cells = length(rows) * length(groups) <= most_places, FALSE)
    # Leave out those above 0.05, as in the figure of one thing.
    below <- !isTRUE(o$significant_only) | (is.finite(cmp[[p_mark]]) & cmp[[p_mark]] < 0.05)
    hidden <- marked && !all(below)
    if (marked) cmp <- cmp[below, , drop = FALSE]
    marked <- marked && nrow(cmp) > 0L
    said_p <- if (marked) vapply(cmp[[p_mark]], if (marks == "stars") stars else pword, "")
    names_over_all <- unname(shown_names(o, groups))
    in_names <- marked && inside == "main"
    if (in_names) names_over_all <- names_with_p(names_over_all, groups, cmp, said_p)
    kind <- o$kind %||% "dots"
    # What the x axis shows past the middles of the first and last cluster.
    beyond <- if (kind == "dots") 0.74 else 0.78
    y_name <- o$axis_name %||% paste0(s$values_name %||% "Value", if (nzchar(s$unit %||% "")) paste0(" (", s$unit, ")") else "")
    words <- two_way_words(s)
    said <- middle_words(m, scale)
    n <- counted(used, s)
    each <- switch(s$repeat_is %||% "sample",
                   experiment = sprintf(if (is.null(one)) "every value of the %d experiments" else "the %d experiments' means", n$experiments),
                   subject = sprintf("%s, %s in each %s", if (is.null(one)) "every subject" else "each subject's mean", n$subjects, words$column),
                   sprintf("every value, %s in each place", n$place))
    what_p <- if (!marked) "" else switch(inside,
      cells = " p: every place with every other, Tukey's.",
      main = sprintf(" p: %s, over every %s.", if (length(unique(cmp$against)) > 1L) sprintf("each %s with the one named", words$column) else
        sprintf("each%s %s with %s", if (length(unique(res$comparisons$group)) == length(groups) - 1L) "" else " marked", words$column,
                shown_names(o, cmp$against[1L])), words$row),
      sprintf(" p: inside each %s, then Holm's across the %s.", words$row, words$rows))
    # What no figure on this axis can show, and what its typed ends cut off, is
    # said under it, with or without the line about the dots.
    held <- if (scale != "even") stats::ave(used$value, paste(used$row, used$group, sep = "\r"), FUN = min) <= 0
    absent <- if (scale != "even") no_place((faint %||% used)$value, stat, kind, sum(!duplicated(paste(used$row, used$group, sep = "\r")[held])))
    caption <- c(if (!isFALSE(o$caption)) sprintf("%sDots: %s%s. %s: %s. Bar: %s.%s%s%s%s", if (is.null(one)) "" else "Faint dots: every value. ", each,
                       if ((s$repeat_is %||% "sample") %in% c("experiment", "subject") && !isFALSE(o$join)) ", joined" else "",
                       if (kind == "bars") "Column and line" else "Line", said[1L], said[2L], kind_words(kind),
                       what_p,
                       if (hidden) " Marked: the comparisons below p = 0.05." else "",
                       if (kind == "bars" && scale != "even") " The columns do not start at 0: this axis has none." else ""), absent, cut)
    high <- ends_on(c(used$value, faint$value), ax)
    highest <- max(ax$back(high[2L] + diff(high) / 2), typed_ends(o, scale)[2L], na.rm = TRUE)
    words_of <- function(s) {
      at <- along_x(s, highest, length(rows), beyond, 1L, 6)
      under <- names_under(rows, s, at, beyond, 1L, 0.3)
      over <- names_over(names_over_all, s, at$left, 6, under$margin)
      # The keys of the colours over the axis stay as tall with small words.
      on <- names_around(list(title = o$title, y = y_name), s, under$free %||% Inf)
      list(under = under, over = over, on = on, caption = lines_under(c(caption, said_small(on$cut)), s, 6, under$margin),
           around = 4.2 + 20 / (s$options$text_size %||% 13) + under$lines + over$lines + on$lines)
    }
    s <- leave_room(s, function(s) {
      w <- words_of(s)
      w$around + 0.9 * length(w$caption) + (if (is.null(o$title)) 0 else 1.7)
    }, fits = function(s) !length(words_of(s)$on$cut))
    # Over every place, so that its brackets stand level with the others'.
    drawn <- ends_on(c(used$value, faint$value, stat$low, stat$high), ax)
    # A column stands on 0 (on 1 of an axis in steps), and so does the axis.
    if (kind == "bars") drawn <- range(drawn, 0)
    repeat {
      o <- s$options %||% list()
      around <- words_of(s)
      under <- around$under
      over <- around$over
      caption <- around$caption
      br <- NULL
      if (marked && !in_names) {
        # A place's name is its row's and its column's.
        place <- outer(rows, groups, paste, sep = " · ")
        at <- function(side) if (inside == "cells") outer(rows, groups, pos)[match(side, place)] else pos(cmp$row, side)
        ends <- cbind(at(cmp$against), at(cmp$group))
        br <- data.frame(x = pmin(ends[, 1L], ends[, 2L]) + 0.01, xend = pmax(ends[, 1L], ends[, 2L]) - 0.01, label = said_p)
        br <- brackets(br, s, drawn, ax$back, length(rows), beyond, 1L, 0.12, length(caption), around$around, 6, ax$to(typed_ends(o, scale)))
      }
      smaller <- for_low(s, list(br))
      if (is.null(smaller)) break
      s <- smaller
    }
    # No box or violin of only some of its values.
    shaped <- if (scale == "even") used else used[!held, , drop = FALSE]
    used$value <- ax$on(used$value)
    if (!is.null(faint)) faint$value <- ax$on(faint$value)
    p <- ggplot2::ggplot()
    if ((s$repeat_is %||% "sample") %in% c("experiment", "subject") && !isFALSE(o$join)) {
      join <- if (identical(s$repeat_is, "subject")) paste(used$group, used$rep) else paste(used$row, used$rep)
      p <- p + ggplot2::geom_line(data = transform(used, j = join), ggplot2::aes(x = x, y = value, group = j), colour = "grey62", linewidth = 0.3, na.rm = TRUE)
    }
    if (!is.null(faint))
      p <- p + ggplot2::geom_point(data = faint, ggplot2::aes(x = x, y = value, colour = group), size = 1.1, alpha = 0.45, na.rm = TRUE) +
        ggplot2::scale_colour_manual(values = colours, guide = "none")
    # Each at its own place in the cluster, touching none beside it. The
    # colours over the figure stay the dots'.
    if (kind == "bars")
      p <- p + ggplot2::geom_col(data = stat, ggplot2::aes(x = x, y = mean, fill = group), position = "identity", alpha = 0.45, width = w * 0.84, colour = "black",
                                 linewidth = 0.3, show.legend = FALSE, na.rm = TRUE)
    if (kind == "box")
      p <- p + ggplot2::geom_boxplot(data = shaped, ggplot2::aes(x = pos(row, group), y = value, group = pos(row, group)), width = w * 0.8,
                                     outlier.shape = NA, fill = NA)
    if (kind == "violin")
      p <- p + ggplot2::geom_violin(data = shaped, ggplot2::aes(x = pos(row, group), y = value, group = pos(row, group)), width = w * 0.94, fill = NA)
    p <- p +
      ggplot2::geom_errorbar(data = stat, ggplot2::aes(x = x, ymin = low, ymax = high), width = w * 0.25, linewidth = 0.4, na.rm = TRUE) +
      ggplot2::geom_errorbar(data = stat, ggplot2::aes(x = x, ymin = mean, ymax = mean), width = w * (if (kind %in% c("box", "violin")) 0.5 else 0.8),
                             linewidth = 0.7, na.rm = TRUE) +
      ggplot2::geom_point(data = used, ggplot2::aes(x = x, y = value, fill = group), shape = 21,
                          size = switch(o$dot_size %||% "medium", small = 1.8, large = 3.6, 2.6), stroke = 0.4, na.rm = TRUE) +
      ggplot2::scale_fill_manual(values = colours, breaks = groups, labels = over$labels, name = NULL)
    if (!is.null(over$guide)) p <- p + ggplot2::guides(fill = over$guide)
    if (!is.null(br) && nrow(br)) {
      p <- p + ggplot2::geom_blank(data = br, ggplot2::aes(x = x, y = room)) +
        ggplot2::geom_segment(data = br, ggplot2::aes(x = x, xend = xend, y = y, yend = y), linewidth = 0.3) +
        ggplot2::geom_segment(data = br, ggplot2::aes(x = x, xend = x, y = y, yend = tick), linewidth = 0.3) +
        ggplot2::geom_segment(data = br, ggplot2::aes(x = xend, xend = xend, y = y, yend = tick), linewidth = 0.3) +
        ggplot2::geom_text(data = br, ggplot2::aes(x = at, y = y, label = label), vjust = -0.4,
                           size = min(br$words) / ggplot2::.pt)
    }
    p <- p + ggplot2::scale_x_continuous(breaks = seq_along(rows), labels = under$labels, expand = ggplot2::expansion(add = 0.5)) +
      ggplot2::labs(x = NULL, y = around$on$y$labels, title = around$on$title$labels, caption = if (length(caption)) paste(caption, collapse = "\n")) +
      ggplot2::theme_classic(base_size = o$text_size %||% 13) +
      ggplot2::theme(text = ggplot2::element_text(face = "plain", family = sandhill_font$family()), plot.title = ggplot2::element_text(face = "plain"),
                     plot.caption = ggplot2::element_text(hjust = 0.5, size = ggplot2::rel(0.75)), legend.position = "top") + under$theme + over$theme + sized_names(around$on)
    ends <- typed_ends(o, scale)
    if (scale != "even") p <- p + stretched_axis(scale, shown_of(drawn, br, ax), ends, small_text(s))
    if (any(!is.na(ends))) p <- p + ggplot2::coord_cartesian(ylim = ends)
    p <- drawn_with(p, asked, s, ends, absent)
    if (is.null(s$figure$one_size)) attr(p, "sandhill_drawn")$low <- low_words(s, list(br), 0.05)
    attr(p, "sandhill_words") <- around$on
    marked_for_page(p, asked, list(br), function(s) figure_two_way(long, res, s), under$over)
  }

  run_two_way <- function(s) {
    long <- read_two_way(s)
    used <- long[long$used, , drop = FALSE]
    rows <- unlist(s$rows) %||% unique(long$row)
    groups <- unlist(s$groups) %||% unique(long$group)
    design <- list(rows = rows, groups = groups, control = s$control %||% groups[1L], repeat_is = s$repeat_is %||% "sample",
                   inside = s$inside %||% "rows", compare = s[["compare"]] %||% "control", pairs = s$pairs, correction = s$correction,
                   compare_as = s$compare_as %||% "differences")
    one <- averaged_places(used, s)
    tested <- one %||% used
    res <- sandhill_stats$two_way(list(value = tested$value, row = tested$row, group = tested$group, rep = tested$rep), design)
    if (!is.null(one) && res$can_test) res$checks <- rbind(res$checks, averaged_check(s$repeat_is, "place"))
    res$checks <- rbind(copies_of_places(used, s, res$comparisons), res$checks)
    ratios <- isTRUE(res$ratios)
    cmp <- res$comparisons
    words <- two_way_words(s)
    versions <- c(R = as.character(getRversion()))
    if (requireNamespace("ggplot2", quietly = TRUE)) versions <- c(versions, ggplot2 = as.character(utils::packageVersion("ggplot2")))
    if (!is.null(s$sandhill)) versions <- c(versions, Sandhill = s$sandhill)
    versions <- c(versions, res$versions[setdiff(names(res$versions %||% character()), names(versions))])
    if (nrow(cmp)) {
      said <- cmp
      if (!is.null(cmp$p_across)) said$p_adjusted <- cmp$p_across
      cmp$sentence <- sentences(said, s, ratios)
    }
    out <- s$output
    if (!is.null(out)) {
      dir.create(out, recursive = TRUE, showWarnings = FALSE)
      utils::write.table(long[, c("row", "group", "rep", "value", "used", "reason")], file.path(out, "values.tsv"), sep = "\t",
                         row.names = FALSE, quote = FALSE)
      utils::write.table(cmp, file.path(out, "comparisons.tsv"), sep = "\t", row.names = FALSE, quote = FALSE)
      if (nrow(res$overall)) utils::write.table(res$overall, file.path(out, "anova.tsv"), sep = "\t", row.names = FALSE, quote = FALSE)
    }
    p <- drawn <- NULL
    figures <- list()
    if (res$can_test && !is.null(s$figure) && requireNamespace("ggplot2", quietly = TRUE)) {
      p <- sandhill_font$lettered(function() figure_two_way(long, res, s))
      draw(p, s$figure)
      drawn <- as_drawn(p)
      figures <- list(list(file = s$figure$relative %||% s$figure$file,
                           label = s$figure$label %||% paste(s$values_name %||% "Values", "by", words$row, "and", words$column)))
    }
    ov <- res$overall
    f_words <- function(i) sprintf("F(%s, %s) = %s, %s", num(ov$df1[i]), num(ov$df2[i]), num(ov$statistic[i]), pword(ov$p[i]))
    interplay <- if (nrow(ov) && ov$term[1L] == "interplay") {
      if (ov$p[1L] < 0.05) sprintf("The %s works differently in the %s (interplay %s).", words$column, words$rows, f_words(1L)) else
        sprintf("By this test the %s works alike in every %s (interplay %s).", words$column, words$row, f_words(1L))
    } else ""
    sentence <- if (!res$can_test) res$why else if (nrow(cmp) && all(nzchar(cmp$row))) paste(c(interplay, vapply(rows, function(r) {
      paste0("In ", r, ": ", paste(cmp$sentence[cmp$row == r], collapse = " "))
    }, "")), collapse = " ") else paste(c(interplay, cmp$sentence), collapse = " ")
    sentence <- trimws(sentence)
    overall <- if (nrow(ov)) paste(vapply(seq_len(nrow(ov)), function(i) sprintf("%s %s", switch(ov$term[i],
      interplay = "Interplay", columns = s$column_name %||% "Columns", rows = s[["row_name"]] %||% "Rows", block = "Experiment"), f_words(i)), ""),
      collapse = "; ") else ""
    n <- counted(tested, s)
    in_all <- if (is.null(one)) "" else sprintf("; %d values in all, those of one %s in a place averaged first", nrow(used), s$repeat_is)
    methods_text <- paste0(if (is.null(s$values_name)) "The values were" else paste(s$values_name, "was"), " measured in ",
      length(rows), " ", words$rows, " and ", length(groups), " ", words$column, " groups, ", switch(s$repeat_is %||% "sample",
        experiment = sprintf("in %d independent experiments%s%s", n$experiments, if (n$whole) ", each with every place" else "", in_all),
        subject = sprintf("with %s subjects in each group, each followed down the %s%s", n$subjects, words$rows, in_all),
        sprintf("%s separate samples in each place", n$place)), ". Values were compared ", if (ratios) "as ratios (log2)" else "as measured",
      " by ", tolower(substr(two_way_test(s), 1L, 1L)), substr(two_way_test(s), 2L, 10000L), " (two-sided",
      if (isFALSE(res$exact)) "; Dunnett's p-values and intervals from the multivariate t, mvtnorm, with a fixed seed" else
        if (grepl("Dunnett", two_way_test(s))) "; Dunnett's p-values and intervals worked out exactly, by numerical integration" else "", ").",
      if (identical(s$repeat_is, "subject")) " The mixed model was fitted by REML with nlme, its degrees of freedom nlme's own." else "",
      figures_show(s, ratios, p), left_out_words(long), " ",
      paste(sprintf("%s %s", names(versions), versions), collapse = "; "), ".")
    list(can_test = res$can_test, why = res$why %||% "", test = two_way_test(s), sentence = sentence, overall = overall,
         anova = ov, comparisons = cmp, groups = res$groups, checks = res$checks, spread = NULL,
         left_out_blocks = data.frame(), left_out = long[!long$used, c("row", "group", "rep", "reason")],
         methods = methods_text, figures = figures, drawn = drawn, versions = as.list(versions), two_way = TRUE)
  }

  # What can't be worked out ends as a result that says so (`why`), with
  # R's own words beside it.
  run <- function(s) tryCatch(run_any(s), sandhill_no_answer = function(e) {
    why <- conditionMessage(e)
    list(can_test = FALSE, why = why, r_words = e$r_words, test = "", sentence = why, overall = "", comparisons = data.frame(),
         groups = data.frame(), checks = data.frame(kind = "no_answer", level = "warn", text = why, stringsAsFactors = FALSE), spread = NULL,
         left_out_blocks = data.frame(), left_out = data.frame(), methods = "", figures = list(),
         versions = list(R = as.character(getRversion())))
  })
  run_any <- function(s) {
    # X and Y: a line, a curve or a standard curve.
    if (!is.null(s$xy)) return(sandhill_xy$run(s))
    # Time to an event and counts.
    if (!is.null(s$survival)) return(sandhill_survival$run(s))
    if (!is.null(s$counts)) return(sandhill_counts$run(s))
    if (!is.null(s$repeat_is)) return(run_two_way(s))
    if (length(unlist(s$measures))) return(run_measures(s))
    long <- read_table(s)
    groups <- unlist(s$groups) %||% unique(long$group)
    used <- long[long$used, , drop = FALSE]
    design <- list(groups = groups, compare = s[["compare"]] %||% "control", control = s$control %||% groups[1L],
                   pairs = s$pairs, one_row_is = s$one_row_is %||% "sample", compare_as = s$compare_as %||% "differences",
                   test = s$test, correction = s$correction)
    values <- list(value = used$value, group = used$group, block = used$row)
    k <- length(groups)
    res <- one_comparison(sandhill_stats$compare_groups(values, design), k)
    followed <- attr(long, "followed") %||% 0L
    if (is.list(s$as_groups) && !is.null(s$as_groups$times) && followed > 0L) {
      tm <- s$as_groups$times
      what <- if (grepl("^[A-Z]{2}", tm$value)) tm$value else paste0(tolower(substr(tm$value, 1L, 1L)), substr(tm$value, 2L, nchar(tm$value)))
      res$checks <- rbind(data.frame(kind = "followed", level = "warn", text = sprintf(
        "%d of the %d %s still followed when last seen (%s not %s): here their %s count as if the event had happened then, so %s times are too short. Time to an event (Compare Survival) counts each until then.",
        followed, nrow(used), if (followed == 1L) "was" else "were", tm$event, tm$event_value %||% "1", what,
        if (followed == 1L) "that group's" else "those groups'"), stringsAsFactors = FALSE), res$checks)
    }
    res$checks <- rbind(copies_of_groups(used, s, res$comparisons), res$checks)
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
    p <- drawn <- NULL
    figures <- list()
    if (res$can_test && !is.null(s$figure) && requireNamespace("ggplot2", quietly = TRUE)) {
      p <- sandhill_font$lettered(function() figure(long, res, s))
      draw(p, s$figure)
      drawn <- as_drawn(p)
      figures <- list(list(file = s$figure$relative %||% s$figure$file, label = s$figure$label %||% paste(s$values_name %||% "Values", "by group")))
    }
    sentence <- if (!res$can_test) res$why else paste(cmp$sentence, collapse = " ")
    # nlme and mvtnorm, when the mixed model or the general Dunnett's ran.
    versions <- c(versions, res$versions[setdiff(names(res$versions), names(versions))])
    overall <- if (nrow(res$overall)) sprintf("Among the %d groups: %s%s, %s.", k,
      if (res$overall$test == "Kruskal-Wallis") "Kruskal-Wallis chi-square" else if (res$overall$test == "Friedman") "Friedman chi-square" else "F",
      if (is.finite(res$overall$df2)) sprintf("(%s, %s) = %s", num(res$overall$df1), num(res$overall$df2), num(res$overall$statistic)) else
        sprintf("(%s) = %s", num(res$overall$df1), num(res$overall$statistic)), pword(res$overall$p)) else ""
    list(can_test = res$can_test, why = res$why, test = the_test(s, k, res$mixed %||% ""), sentence = sentence, overall = overall,
         comparisons = cmp, groups = res$groups, checks = res$checks, spread = res$spread,
         left_out_blocks = res$left_out_blocks, left_out = long[!long$used, c("row", "group", "reason")],
         methods = methods(s, list(res), long, k, ratios, versions, p), figures = figures, drawn = drawn, versions = as.list(versions))
  }

  list(run = run, figure = figure, draw = draw, kept = kept, num = num, sig2 = sig2, fixed = fixed, per_cent = per_cent, pct = pct,
       pval = pval, sentences = sentences, pword = pword, read_cells = read_cells, lines_of = lines_of, row_names_of = row_names_of, leave_out = leave_out, read_cells_done = read_cells_done,
       left_out_words = left_out_words, colours_of = colours_of, along_x = along_x, too_narrow = too_narrow, in_short = in_short, names_under = names_under, names_over = names_over,
       measured = measured, widths_of = widths_of, folded = folded, small_text = small_text, leave_room = leave_room,
       reading_step = reading_step, typed_again = typed_again, copies_check = copies_check, copies_of_people = copies_of_people, sets_words = sets_words, side_by_side = side_by_side,
       names_around = names_around, whole_words = whole_words, sized_names = sized_names, said_small = said_small, over_panel = over_panel,
       inside_panel = inside_panel, for_page = for_page, marked_for_page = marked_for_page, drawn_with = drawn_with, cut_off = cut_off, cut_words = cut_words, as_drawn = as_drawn, lines_under = lines_under, caption_lines = caption_lines)
})

# X and Y: a line and a correlation, dose and response and the other
# curves, and a standard curve with unknowns read off. Checked against
# known answers (NIST's Norris and Misra1d, Anscombe's four sets, nplr's
# and drc's fits of PC-3 with thioguanine).
#
# Curves are fitted by R's own nls from starting values worked out from the
# table. The unit is the experiment: a curve is fitted to each
# experiment, then the experiments' numbers are put together, an IC50 or a
# half-life on the log scale. An end the doses do not reach is fitted
# anyway and said to be a guess; two curves are compared from the
# experiments, paired when an experiment held both; two measures
# give the line and the correlation together; a standard curve's
# line is suggested from the standards, a sample outside them is
# not read off, and each standard is read back.
sandhill_xy <- local({
  `%||%` <- function(a, b) if (is.null(a) || length(a) == 0L) b else a
  NPG <- c("#E64B35", "#4DBBD5", "#00A087", "#3C5488", "#F39B7F", "#8491B4", "#91D1C2", "#DC0000", "#7E6148", "#B09C85")
  num <- sandhill_compare$num
  sig2 <- sandhill_compare$sig2
  reading_step <- sandhill_compare$reading_step
  fixed <- sandhill_compare$fixed
  pword <- sandhill_compare$pword
  check <- function(kind, level, text) data.frame(kind = kind, level = level, text = text, stringsAsFactors = FALSE)
  plural <- function(n, one, many) sprintf("%d %s", n, if (n == 1L) one else many)
  # A unit after a number: "%" for a per cent ("98%"), else a space first.
  unit_after <- function(u) if (startsWith(u %||% "", "%")) "%" else if (nzchar(u %||% "")) paste0(" ", u) else ""
  # A difference between two per cents is in points.
  points <- function(u) if (startsWith(u %||% "", "%")) " points" else unit_after(u)
  lower_first <- function(x) if (nzchar(x %||% "") && !grepl("^[A-Z]{2}", x)) paste0(tolower(substr(x, 1L, 1L)), substr(x, 2L, nchar(x))) else x
  join_and <- function(x) if (length(x) <= 1L) paste(x) else paste(paste(x[-length(x)], collapse = ", "), "and", x[length(x)])

  # ---- The curves ---------------------------------------------------------
  # Each curve: its numbers, the curve itself, and whether X is taken on
  # the log scale. Dose and response is drc's LL.4 (and LL.5), written with
  # log10: slope = drc's b, lic = log10 of drc's e.
  half_fall <- function(lx, p) p[["lic"]] + log10(2^(1 / (p[["asym"]] %||% 1)) - 1) / p[["slope"]]
  models <- list(
    dose4 = list(params = c("bottom", "top", "lic", "slope"), log_x = TRUE, words = "Dose and response, four numbers",
                 f = function(x, p) p[["bottom"]] + (p[["top"]] - p[["bottom"]]) / (1 + 10^((log10(x) - p[["lic"]]) * p[["slope"]]))),
    dose3 = list(params = c("bottom", "top", "lic"), fixed = c(slope = 1), log_x = TRUE, words = "Dose and response, three numbers",
                 f = function(x, p) p[["bottom"]] + (p[["top"]] - p[["bottom"]]) / (1 + 10^((log10(x) - p[["lic"]]) * p[["slope"]]))),
    dose5 = list(params = c("bottom", "top", "lic", "slope", "asym"), log_x = TRUE, words = "Dose and response, five numbers",
                 f = function(x, p) p[["bottom"]] + (p[["top"]] - p[["bottom"]]) / (1 + 10^((log10(x) - p[["lic"]]) * p[["slope"]]))^p[["asym"]]),
    line_log = list(params = c("intercept", "slope"), log_x = TRUE, words = "A straight line on the log of the dose",
                    f = function(x, p) p[["intercept"]] + p[["slope"]] * log10(x)),
    saturating = list(params = c("top", "half"), log_x = FALSE, words = "Rises to a plateau (Michaelis–Menten, binding)",
                      f = function(x, p) p[["top"]] * x / (p[["half"]] + x)),
    decay = list(params = c("bottom", "top", "rate"), log_x = FALSE, words = "Decay to a plateau",
                 f = function(x, p) p[["bottom"]] + (p[["top"]] - p[["bottom"]]) * exp(-p[["rate"]] * x)),
    rise = list(params = c("bottom", "top", "rate"), log_x = FALSE, words = "Rise to a plateau",
                f = function(x, p) p[["bottom"]] + (p[["top"]] - p[["bottom"]]) * (1 - exp(-p[["rate"]] * x))),
    line = list(params = c("intercept", "slope"), log_x = FALSE, words = "A straight line",
                f = function(x, p) p[["intercept"]] + p[["slope"]] * x))
  models$standard4 <- utils::modifyList(models$dose4, list(words = "Standard curve, four numbers"))
  models$standard_line <- utils::modifyList(models$line, list(words = "Standard curve, a straight line"))

  # A curve of three or four numbers can be written two ways: its ends change
  # names and its slope the sign. This is the same curve written the other way.
  other_way <- function(fit) {
    p <- fit$p
    fit$p[c("bottom", "top")] <- p[c("top", "bottom")]
    fit$p$slope <- -p$slope
    from <- match(c(bottom = "top", top = "bottom", lic = "lic", slope = "slope")[fit$free], fit$free)
    sign <- ifelse(fit$free == "slope", -1, 1)
    fit$V[] <- fit$V[from, from] * outer(sign, sign)
    fit
  }

  # Starting values from the table: the ends from the lowest and highest X,
  # the middle where the values cross halfway, so a fit never fails for want
  # of a guess (there is nothing to install).
  starts <- function(model, x, y) {
    ux <- sort(unique(x))
    my <- vapply(ux, function(v) mean(y[x == v]), numeric(1))
    lo <- my[1L]
    hi <- my[length(my)]
    mid <- (lo + hi) / 2
    cross <- function(xs) {
      k <- which(diff(sign(my - mid)) != 0)[1L]
      if (is.na(k)) return(stats::median(xs))
      xs[k] + (mid - my[k]) / (my[k + 1L] - my[k]) * (xs[k + 1L] - xs[k])
    }
    switch(model,
      dose4 = , dose3 = , dose5 = , standard4 = {
        lx <- log10(ux)
        c(bottom = hi, top = lo, lic = cross(lx), slope = if (hi < lo) 1 else -1, asym = 1)
      },
      line = , standard_line = , line_log = {
        xx <- if (model == "line_log") log10(x) else x
        b <- stats::coef(stats::lm(y ~ xx))
        c(intercept = b[[1L]], slope = b[[2L]])
      },
      saturating = {
        ok <- x > 0 & y > 0
        b <- tryCatch(stats::coef(stats::lm(I(1 / y[ok]) ~ I(1 / x[ok]))), error = function(e) c(NA, NA))
        if (all(is.finite(b)) && b[[1L]] > 0) c(top = 1 / b[[1L]], half = b[[2L]] / b[[1L]]) else c(top = max(y), half = stats::median(x))
      },
      decay = c(bottom = min(my), top = lo, rate = log(2) / max(cross(ux) - ux[1L], diff(range(ux)) / 20)),
      rise = c(bottom = lo, top = max(my), rate = log(2) / max(cross(ux) - ux[1L], diff(range(ux)) / 20)))
  }

  # Why standards can't tell a low amount from a high one, when their curve
  # doesn't show it. A step between two of them (or any curve that they don't
  # settle) has a place that looks well known, and many others fit as well.
  # Four wells for the curve's four numbers leave nothing to check it by, so it is
  # taken only where they never go back. NULL when neither is so.
  no_signal <- function(fit) {
    if (fit$model != "standard4") return(NULL)
    p <- fit$p
    # A weighted one was held to that when it was found (`fit_exactly`).
    if (is.null(fit$power) && !settled(attr(s_curve(fit$x, p$bottom, p$top, p$lic, p$slope), "gradient"))) return("many curves")
    way <- sign(diff(fit$y[order(fit$x)]))
    if (fit$df < 1L && any(way > 0) && any(way < 0)) "no order"
  }

  # A curve's numbers by nls with the exact slope of each. nls takes them from
  # small differences otherwise, which are nothing but rounding for an end near 0
  # under readings much higher: it then finds no curve for good values. The four
  # numbers start the way the readings go. NULL when there is none.
  s_curve <- function(x, bottom, top, lic, slope) {
    from <- log10(x) - lic
    odds <- 10^(from * slope)
    part <- 1 / (1 + odds)
    along <- (top - bottom) * log(10) * ifelse(is.finite(odds), odds * part^2, 0)
    structure(bottom + (top - bottom) * part, gradient = cbind(bottom = 1 - part, top = part, lic = along * slope, slope = -along * from))
  }
  # The same for a decay and a rise.
  e_curve <- function(x, bottom, top, rate, falls) {
    left <- exp(-rate * x)
    gone <- (top - bottom) * x * left
    if (falls) structure(bottom + (top - bottom) * left, gradient = cbind(bottom = 1 - left, top = left, rate = -gone)) else
      structure(top - (top - bottom) * left, gradient = cbind(bottom = left, top = 1 - left, rate = gone))
  }
  turned <- function(x, y) {
    st <- starts("standard4", x, y)[c("bottom", "top", "lic", "slope")]
    if (st[["slope"]] < 0) st[c("bottom", "top")] <- st[c("top", "bottom")]
    st
  }
  fit_exactly <- function(x, y, w = rep(1, length(y)), st = turned(x, y), curve = s_curve) {
    form <- stats::as.formula(sprintf("y ~ curve(x, %s)", paste(names(st), "=", names(st), collapse = ", ")))
    environment(form) <- environment()
    fit <- tryCatch(suppressWarnings(stats::nls(form, data.frame(x = x, y = y, w = w), start = as.list(st),
                                                algorithm = "port", weights = w, control = to_the_last)), error = function(e) NULL)
    if (!is.null(fit) && settled(fit$m$gradient())) fit
  }
  # The same for a dose curve, a decay or a rise that nls found no way to, with
  # any of its numbers `fixed`. Values without a response must get no curve
  # by it: it is taken only where its middle (the IC50, the half-life) lies
  # inside the X measured, those above 0, and it describes their means clearly
  # better than one value for all of them would (F test, P < 0.01).
  fit_late <- function(model, x, y, fixed) {
    dose <- model %in% c("dose4", "dose3")
    if (!dose && !model %in% c("decay", "rise")) return(NULL)
    st <- if (model == "dose4" || isTRUE(fixed$slope < 0)) turned(x, y) else starts(model, x, y)
    st <- st[setdiff(models[[model]]$params, names(fixed))]
    curve <- function(x, ...) {
      p <- c(list(...), fixed)
      y <- if (dose) s_curve(x, p$bottom, p$top, p$lic, p$slope) else e_curve(x, p$bottom, p$top, p$rate, model == "decay")
      attr(y, "gradient") <- attr(y, "gradient")[, names(st), drop = FALSE]
      y
    }
    fit <- fit_exactly(x, y, st = st, curve = curve)
    if (is.null(fit)) return(NULL)
    p <- c(as.list(stats::coef(fit)), fixed)
    middle <- if (dose) 10^p$lic else log(2) / p$rate
    at <- sort(unique(x))
    if (!(middle >= min(at[at > 0]) && middle <= max(at))) return(NULL)
    means <- vapply(at, function(v) mean(y[x == v]), numeric(1))
    left <- sum((means - models[[model]]$f(at, p))^2)
    df <- length(at) - length(st)
    better <- (sum((means - mean(means))^2) - left) / max(length(st) - 1L, 1L) / (left / df)
    if (df > 0L && stats::pf(better, max(length(st) - 1L, 1L), df, lower.tail = FALSE) < 0.01) fit
  }
  # Whether the values settle all the numbers of a curve. Of standards that hardly
  # change, port makes a step between two of them, which many slopes and ends
  # draw as well: the 20% rule would then take the step for a place well known.
  settled <- function(slopes) {
    size <- sqrt(colSums(slopes^2))
    if (!all(is.finite(size) & size > 0)) return(FALSE)
    apart <- svd(sweep(slopes, 2L, size, "/"), 0L, 0L)$d
    apart[length(apart)] > 1e-6 * apart[1L]
  }
  to_the_last <- stats::nls.control(maxiter = 1000L, tol = 1e-10, minFactor = 1e-12, warnOnly = FALSE, scaleOffset = 1)

  # The standard curve with each well weighing 1/Y or 1/Y^2 (`power`), Y being the
  # curve's own at its X, as in Prism: from the standards' means first, then
  # from the last curve, until it stays. NULL when it can't be weighted so.
  fit_weighted <- function(x, y, power) {
    if (any(y <= 0)) return(NULL)
    at <- stats::ave(y, x)
    last <- NULL
    # port may stop beside the answer and find no way on from there: then from
    # the standards themselves, and from a little off them.
    off <- list(c(0, 1), c(-0.2, 1), c(0.2, 1), c(0, 0.7), c(0, 1.4))
    from <- lapply(off, function(by) turned(x, y) * c(1, 1, 1, by[2L]) + c(0, 0, by[1L], 0))
    for (i in 1:100) {
      w <- (max(at) / at)^power
      fit <- NULL
      for (st in c(list(last), from)) if (is.null(fit) && !is.null(st)) fit <- fit_exactly(x, y, w, st)
      if (is.null(fit)) return(NULL)
      last <- stats::coef(fit)
      now <- models$standard4$f(x, as.list(last))
      if (any(!(now > 0))) return(NULL)
      if (max(abs(now / at - 1)) < 1e-7) return(list(model = "standard4", p = as.list(last), free = names(last), V = stats::vcov(fit), df = length(y) - 4L,
                                                     sse = sum((y - now)^2 / now^power), n = length(y), x = x, y = y, power = power))
      at <- now
    }
    NULL
  }

  # One curve fitted by least squares (nls; port, then Gauss-Newton from
  # where an optimiser left it), with the free numbers' covariance.
  fit_one <- function(model, x, y, fixed = list()) {
    m <- models[[model]]
    fixed <- utils::modifyList(as.list(m$fixed %||% numeric()), fixed[!vapply(fixed, is.null, logical(1))])
    free <- setdiff(m$params, names(fixed))
    st <- starts(model, x, y)
    if (isTRUE(fixed$slope < 0)) st[c("bottom", "top")] <- st[c("top", "bottom")]
    st <- st[free]
    d <- data.frame(x = x, y = y)
    .f <- function(x, ...) m$f(x, c(list(...), fixed))
    form <- stats::as.formula(paste0("y ~ .f(x, ", paste(sprintf("%s = %s", free, free), collapse = ", "), ")"))
    environment(form) <- environment()
    said <- ""
    attempt <- function(start, algorithm) tryCatch(suppressWarnings(stats::nls(form, d, start = as.list(start), algorithm = algorithm,
                                                                               control = to_the_last)), error = function(e) {
      said <<- conditionMessage(e)
      NULL
    })
    late <- function() fit_late(model, x, y, fixed)
    left <- function(fit) sum(stats::resid(fit)^2)
    # Three numbers that rise to or from one fixed end: `fit_series` asks for them
    # where nls has no curve.
    if (model == "dose3" && isTRUE(fixed$slope < 0) && length(free) > 1L) {
      fit <- late()
      if (is.null(fit)) stop("no curve")
    } else if (is.null(fit <- attempt(st, "port"))) {
      sse <- function(p) { names(p) <- free; sum((y - m$f(x, c(as.list(p), fixed)))^2) }
      o <- stats::optim(st, sse, control = list(maxit = 5000L, reltol = 1e-14))
      o <- stats::optim(o$par, sse, method = "BFGS", control = list(maxit = 1000L, reltol = 1e-14))
      fit <- attempt(o$par, "default") %||% attempt(o$par, "port") %||% if (model == "standard4" && !length(fixed)) fit_exactly(x, y) else late()
      if (is.null(fit)) stop(said)
    } else {
      # Polish with Gauss-Newton, which keeps the last digits of a
      # certified answer; keep port's when it will not.
      polished <- attempt(stats::coef(fit), "default")
      if (!is.null(polished) && left(polished) <= left(fit)) fit <- polished
    }
    # nls starts four numbers that rise upside down. With one end fixed it may
    # stop far from the values, where another curve is clearly closer.
    if (model == "dose4" && length(fixed) == 1L) {
      other <- late()
      if (!is.null(other) && left(other) < 0.99 * left(fit)) fit <- other
    }
    est <- stats::coef(fit)
    V <- tryCatch(stats::vcov(fit), error = function(e) matrix(NA_real_, length(free), length(free), dimnames = list(free, free)))
    fit <- list(model = model, p = c(as.list(est), fixed), free = free, V = V, df = length(y) - length(free),
                sse = sum(stats::resid(fit)^2), n = length(y), x = x, y = y)
    # nls lands on either way to write one that rises. Always this one, its top
    # at the lowest doses, so that experiments can be put together. A fixed end
    # leaves only one way.
    if (model == "dose4" && !length(fixed) && fit$p$slope < 0) other_way(fit) else fit
  }

  # A number worked out from a fit, with its standard error (delta method),
  # on the log scale for what is always above 0.
  derived <- list(
    ic50 = list(log = TRUE, f = function(p) 10^half_fall(NA, p), words = "IC50"),
    top = list(log = FALSE, f = function(p) p[["top"]], words = "Top"),
    bottom = list(log = FALSE, f = function(p) p[["bottom"]], words = "Bottom"),
    slope = list(log = FALSE, f = function(p) p[["slope"]], words = "Slope"),
    asym = list(log = FALSE, f = function(p) p[["asym"]], words = "Asymmetry"),
    intercept = list(log = FALSE, f = function(p) p[["intercept"]], words = "Intercept"),
    half_life = list(log = TRUE, f = function(p) log(2) / p[["rate"]], words = "Half-life"),
    half = list(log = TRUE, f = function(p) p[["half"]], words = "Half-maximal X"))
  shown <- function(model) switch(model,
    dose4 = , standard4 = c("top", "bottom", "ic50", "slope"), dose3 = c("top", "bottom", "ic50"),
    dose5 = c("top", "bottom", "ic50", "slope", "asym"), line_log = , line = , standard_line = c("slope", "intercept"),
    saturating = c("top", "half"), decay = c("half_life", "bottom", "top"), rise = c("half_life", "top", "bottom"))
  value_se <- function(fit, what) {
    g <- derived[[what]]
    # A dose curve's slope says how steep it is, also where its series rises.
    way <- if (what == "slope" && isTRUE(fit$rises)) -1 else 1
    f <- function(q) { p <- fit$p; p[fit$free] <- as.list(q); v <- way * g$f(p); if (g$log) log10(v) else v }
    q <- unlist(fit$p[fit$free])
    if (!what %in% c("ic50", "half_life") && !what %in% fit$free) return(c(est = f(q), se = 0))
    grad <- vapply(seq_along(q), function(i) {
      h <- 1e-6 * max(1, abs(q[[i]]))
      a <- q; b <- q; a[[i]] <- a[[i]] + h; b[[i]] <- b[[i]] - h
      (f(a) - f(b)) / (2 * h)
    }, numeric(1))
    c(est = f(q), se = sqrt(max(0, drop(t(grad) %*% fit$V[fit$free, fit$free, drop = FALSE] %*% grad))))
  }

  # Which end of a dose curve is at the highest doses: its bottom, or its top
  # where the slope is below 0.
  last_end <- function(p) if (p[["slope"]] > 0) "bottom" else "top"
  # How far a dose curve has gone towards an end at the doses given: 1 is
  # all the way, 0.9 the least taken as reached.
  reached <- function(p, x) {
    lx <- log10(range(x[x > 0]))
    z <- function(l) 1 / (1 + 10^((l - p[["lic"]]) * p[["slope"]]))^(p[["asym"]] %||% 1)
    left <- if (last_end(p) == "bottom") z(lx) else 1 - z(lx)
    c(low_end = left[1L], high_end = 1 - left[2L])
  }

  # ---- Reading the table --------------------------------------------------
  # X in one column; each series' columns (one series: its Y columns) with
  # the repeats' names; a names column for the rows when there is one;
  # a header of one line, or two (series over repeats, as two things varied
  # writes it). Rows with no X are unknowns, read off a standard curve.
  read_xy <- function(s) {
    t <- sandhill_compare$read_cells(s)
    xy <- s$xy
    head2 <- isTRUE((xy$header_lines %||% 1L) == 2L)
    body <- if (head2) t[-1L, , drop = FALSE] else t
    xcol <- as.integer(xy$x_column %||% 0L) + 1L
    ncol <- if (is.null(xy$names_column)) NULL else as.integer(xy$names_column) + 1L
    xs_text <- trimws(body[[xcol]])
    # A curve's rows go by their X; without names, a line's by their numbers.
    names_col <- if (!is.null(ncol)) sandhill_compare$row_names_of(body[[ncol]]) else
      if (identical(xy$kind %||% "curve", "curve")) xs_text else as.character(seq_along(xs_text))
    lines <- sandhill_compare$lines_of(t)
    if (head2) lines <- lines[-1L]
    x <- suppressWarnings(as.numeric(xs_text))
    # A number as the app reads one: R takes 0x5 for one too.
    x[!grepl("^[-+]?([0-9]+[.]?[0-9]*|[.][0-9]+)([eE][-+]?[0-9]+)?$", xs_text)] <- NA_real_
    # Rows whose X is no number are not used, whatever the table is.
    wrong <- lines[nzchar(xs_text) & !is.finite(x)]
    long <- do.call(rbind, lapply(xy$series, function(se) {
      cols <- as.integer(unlist(se$columns)) + 1L
      reps <- unlist(se$reps) %||% names(t)[cols]
      do.call(rbind, lapply(seq_along(cols), function(j) {
        cells <- trimws(body[[cols[j]]])
        data.frame(row = names_col, x = x, series = rep(se$name, nrow(body)), rep = rep(reps[j], nrow(body)),
                   value = suppressWarnings(as.numeric(cells)), .line = lines, .column = rep(cols[j] - 1L, nrow(body)), .text = cells,
                   stringsAsFactors = FALSE)
      }))
    }))
    long <- sandhill_compare$leave_out(long, s, function(long, o) long$row == o$row & paste(long$series, long$rep, sep = " · ") == o$group)
    # The rows with a value and no X, by their names or their places.
    no_x <- unique(long$.line[long$used & !is.finite(long$x) & is.finite(long$value)])
    not_x <- intersect(no_x, wrong)
    no_x <- setdiff(no_x, wrong)
    place <- function(at) if (is.null(ncol)) sprintf("Row %s", at) else names_col[match(at, lines)]
    no_x <- place(no_x)
    not_x <- data.frame(row = place(not_x), x = xs_text[match(not_x, lines)], stringsAsFactors = FALSE)
    long <- long[nzchar(long$row) | is.finite(long$x), , drop = FALSE]
    bad <- which(long$used & !is.finite(long$value))
    if (length(bad)) stop(sprintf("%s, %s · %s: “%s” is not a number. Type a number, or leave it out with a reason.",
                                  long$row[bad[1L]], long$series[bad[1L]], long$rep[bad[1L]], long$.text[bad[1L]]))
    rownames(long) <- NULL
    in_words <- long$.line %in% wrong
    long <- sandhill_compare$read_cells_done(long)
    attr(long, "no_x") <- no_x[nzchar(no_x)]
    attr(long, "not_x") <- not_x
    attr(long, "in_words") <- in_words
    long
  }

  # Rows by their names, 12 at most, as the app's page names them.
  named_rows <- function(rows) if (length(rows) <= 12L) join_and(rows) else
    sprintf("%s and %d more", paste(rows[1:11], collapse = ", "), length(rows) - 11L)
  # What a line or a curve can't use for want of an X, and the rows whose X
  # is no number (words::no_x and words::not_x in the app), and the values
  # as they are written: those not used.
  no_x_check <- function(rows) {
    if (!length(rows)) return(NULL)
    check("no_x", "warn", paste(named_rows(rows), if (length(rows) == 1L) "has no X: its values are not used." else "have no X: their values are not used."))
  }
  not_x_check <- function(rows, standards = FALSE) {
    if (!nrow(rows)) return(NULL)
    said <- if (nrow(rows) == 1L) sprintf("%s has “%s” for X, which is not a number: its values are not used.", rows$row, rows$x) else
      paste(named_rows(sprintf("%s (“%s”)", rows$row, rows$x)), "have an X that is not a number: their values are not used.")
    check("not_x", "warn", paste0(said, if (standards) " A sample has no X at all."))
  }
  # `samples`: a standard curve's, which have no X, are used.
  written <- function(long, samples = FALSE) {
    words <- attr(long, "in_words")
    none <- long$used & (if (samples) words else !is.finite(long$x))
    long$used <- long$used & !none
    long$reason[none] <- ifelse(words[none], "X is not a number", "no X")
    long
  }

  # ---- Curves for each series ---------------------------------------------
  # Each experiment's curve, then the experiments put together: the mean
  # and its t interval (on the log scale for an IC50 or a half-life). Wells
  # of one experiment are averaged at each X; "one" fits every value at
  # once. Both of those take the fit's own interval. `fits`: those made already.
  fit_series <- function(u, model, xy, fits = NULL) {
    fixed <- list(bottom = xy$fix_bottom, top = xy$fix_top)
    each <- identical(xy$combine %||% "each", "each") && !identical(xy$repeat_is, "wells")
    groups <- if (each) split(u, u$rep) else {
      if (identical(xy$repeat_is, "wells")) list(all = stats::aggregate(value ~ x, data = u, FUN = mean)) else list(all = u)
    }
    # Three numbers have their slope given: with both ends fixed, it goes the
    # way that the values go.
    rises <- function() { m <- vapply(range(u$x), function(v) mean(u$value[u$x == v]), numeric(1)); m[1L] < m[2L] }
    free_ends <- is.null(xy$fix_bottom) && is.null(xy$fix_top)
    if (model == "dose3" && !is.null(xy$fix_bottom) && !is.null(xy$fix_top) && rises()) fixed$slope <- -1
    fit_each <- function(fixed) lapply(names(groups), function(k) tryCatch(fit_one(model, groups[[k]]$x, groups[[k]]$value, fixed), error = function(e)
      stop(structure(class = c("no_fit", "error", "condition"), list(message = conditionMessage(e), call = NULL, rep = if (each && length(groups) > 1L) k)))))
    if (is.null(fits)) fits <- tryCatch(fit_each(fixed), no_fit = function(e) {
      # With one end fixed, three numbers are first taken to fall.
      up <- if (model == "dose3" && !free_ends && is.null(fixed$slope) && rises()) tryCatch(fit_each(c(fixed, slope = -1)), no_fit = function(e) NULL)
      up %||% stop(e)
    })
    names(fits) <- names(groups)
    # Its top is the highest end, also of a curve that rises.
    if (model %in% c("dose4", "dose3") && free_ends && mean(vapply(fits, function(f) f$p$top - f$p$bottom, numeric(1))) < 0) fits <- lapply(fits, other_way)
    if (model == "dose4" && mean(vapply(fits, function(f) f$p$slope, numeric(1))) < 0) for (k in seq_along(fits)) fits[[k]]$rises <- TRUE
    what <- shown(model)
    rows <- do.call(rbind, lapply(what, function(w) {
      g <- derived[[w]]
      vals <- vapply(fits, function(f) value_se(f, w)[["est"]], numeric(1))
      if (length(fits) > 1L) {
        n <- length(vals)
        h <- stats::qt(0.975, n - 1L) * stats::sd(vals) / sqrt(n)
        est <- mean(vals); lo <- est - h; hi <- est + h
      } else {
        vs <- value_se(fits[[1L]], w)
        # As many numbers as wells leave nothing to work a range out from.
        h <- if (fits[[1L]]$df > 0L) stats::qt(0.975, fits[[1L]]$df) * vs[["se"]] else NaN
        est <- vs[["est"]]; lo <- est - h; hi <- est + h
      }
      back <- function(v) if (g$log) 10^v else v
      fixed_here <- w %in% names(fixed[!vapply(fixed, is.null, logical(1))]) || (w == "slope" && model == "dose3")
      data.frame(parameter = w, estimate = back(est), low = if (fixed_here) NA_real_ else back(lo),
                 high = if (fixed_here) NA_real_ else back(hi), fixed = fixed_here,
                 each = paste(vapply(vals, function(v) num(back(v)), ""), collapse = ", "), stringsAsFactors = FALSE)
    }))
    # The curve drawn: the experiments' numbers put together.
    p <- fits[[1L]]$p
    for (k in names(p)) {
      v <- vapply(fits, function(f) f$p[[k]], numeric(1))
      p[[k]] <- mean(v)
    }
    list(fits = fits, params = rows, curve = p, n = length(fits), experiments = if (identical(xy$repeat_is, "wells")) 1L else length(unique(u$rep)))
  }

  # A curve's number in words, as the methods name the curve's own: one, or
  # many of them.
  number_word <- function(w, model, many = FALSE) {
    ends <- switch(model, decay = c(top = "start", bottom = "floor"), rise = c(top = "plateau", bottom = "start"),
                   saturating = c(top = "plateau"), c(top = "top", bottom = "bottom"))
    one <- c(ic50 = "IC50", half_life = "half-life", half = "half-maximal X", slope = "slope", asym = "asymmetry", ends)[[w]]
    if (!many) one else switch(w, half_life = "half-lives", half = "half-maximal X values", asym = "asymmetries", paste0(one, "s"))
  }

  # The comparisons in sentences: the first in full, up to two more series
  # each in their own, then which of the rest differ. `number`: a series'
  # own number with X's unit.
  comparison_sentences <- function(cmp, model, dose, x_name, y_unit, number) {
    several <- sum(is.finite(cmp$p)) > 1L
    after <- if (several) " after Holm’s" else ""
    main <- cmp$parameter[1L]
    first <- cmp$against[1L]
    size <- function(r) if (is.finite(r$ratio)) paste(sig2(r$ratio), "times") else
      paste0(if (r$difference > 0) "+", num(r$difference), if (r$parameter %in% c("top", "bottom")) points(y_unit))
    tested <- function(r) if (is.finite(r$p)) sprintf(" (95%% interval %s to %s, %s, %s%s)", if (is.finite(r$ratio)) sig2(r$low) else num(r$low),
      if (is.finite(r$ratio)) sig2(r$high) else num(r$high), plural(r$n, "experiment", "experiments"), pword(r$p_adjusted), after) else
      if (any(is.finite(cmp$p))) " (without a test)" else ""
    own <- cmp[cmp$parameter == main, , drop = FALSE]
    said <- vapply(seq_len(if (nrow(own) > 3L) 1L else nrow(own)), function(i) {
      r <- own[i, ]
      paste0(if (!dose) sprintf("%s's %s is %s times %s's", r$series, number_word(main, model), sig2(r$ratio), first) else
               sprintf("%s needs %s times %s's%s", r$series, sig2(r$ratio), first, if (i == 1L) sprintf(" %s for half its effect", lower_first(x_name)) else ""),
             tested(r), ": ", if (dose) "IC50 ", number(r$series), if (i == 1L) paste(" against", number(first)), ".",
             if (is.finite(r$p) && r$p_adjusted >= 0.05) sprintf(" By this test it cannot be told from %s's.", first))
    }, "")
    differing <- function(rows) rows[is.finite(rows$p) & rows$p_adjusted < 0.05, , drop = FALSE]
    listed <- function(d, name) join_and(vapply(seq_len(nrow(d)), function(i) sprintf("%s (%s, %s)", name(d[i, ]), size(d[i, ]), pword(d$p_adjusted[i])), ""))
    more <- if (nrow(own) > 3L) own[-1L, , drop = FALSE][is.finite(own$p[-1L]), , drop = FALSE]
    if (!is.null(more) && nrow(more)) {
      d <- differing(more)
      said <- c(said, sprintf("%s of the other %d %s%s %s from %s's%s%s.", if (!nrow(d)) "None" else if (nrow(d) == nrow(more)) "All" else nrow(d), nrow(more), number_word(main, model, TRUE),
                              if (nrow(more) < nrow(own) - 1L) " tested" else "", if (!nrow(d)) "can be told" else if (nrow(d) > 1L) "differ" else "differs", first, after, if (nrow(d)) paste0(": ", listed(d, function(r) r$series)) else ""))
    }
    rest <- cmp[cmp$parameter != main & is.finite(cmp$p), , drop = FALSE]
    if (nrow(rest)) {
      two <- length(unique(rest$series)) == 1L
      d <- differing(rest)
      which_ones <- if (nrow(d)) listed(d, function(r) if (two) paste("the", number_word(r$parameter, model)) else sprintf("%s's %s", r$series, number_word(r$parameter, model)))
      said <- c(said, if (nrow(rest) == 1L) sprintf("%s's %s %s %s's%s (%s, %s).", rest$series, number_word(rest$parameter, model),
                                                    if (nrow(d)) "differs from" else "cannot be told from", first, after, size(rest), pword(rest$p_adjusted)) else
        sprintf("Of %s %s, %s from %s's%s.", if (two) paste0(rest$series[1L], "'s") else "the other curves'",
                join_and(vapply(unique(rest$parameter), number_word, "", model = model, many = !two)),
                if (!nrow(d)) (if (nrow(rest) == 2L) "neither can be told" else "none can be told") else if (nrow(d) == 1L) paste("only", which_ones, "differs") else paste(which_ones, "differ"), first, after))
    }
    paste(said, collapse = " ")
  }

  # Two curves or more: each against the first, from the experiments:
  # the IC50s' ratio (or a half-life's), paired by experiment when
  # every experiment held both; "all" adds the other numbers as
  # differences (top, bottom, slope); Holm's across them.
  compare_series <- function(per, xy, model) {
    names_s <- names(per)
    what <- intersect(c("ic50", "half_life", "half"), shown(model))[1L]
    if (length(names_s) < 2L || is.na(what) || identical(xy$compare, "none")) return(data.frame())
    first <- per[[1L]]
    fixed <- c(if (!is.null(xy$fix_bottom)) "bottom", if (!is.null(xy$fix_top)) "top")
    params <- c(what, if (identical(xy$compare, "all")) setdiff(shown(model), c(what, fixed)) else character())
    rows <- do.call(rbind, lapply(names_s[-1L], function(nm) do.call(rbind, lapply(params, function(w) {
      b <- per[[nm]]
      log_scale <- derived[[w]]$log
      va <- vapply(first$fits, function(f) value_se(f, w)[["est"]], numeric(1))
      vb <- vapply(b$fits, function(f) value_se(f, w)[["est"]], numeric(1))
      paired <- identical(xy$repeat_is, "experiment") && setequal(names(va), names(vb)) && length(va) > 1L
      tt <- if (length(va) > 1L && length(vb) > 1L) sandhill_stats$tried({
        if (paired) stats::t.test(vb[names(va)], va, paired = TRUE) else stats::t.test(vb, va)
      }, function() paste(sprintf("%s and %s can't be compared by these experiments.", names_s[1L], nm), sprintf(
        "Their %s differ in exactly the same way in every experiment, so there is no scatter to hold a difference against.", number_word(w, model, TRUE)),
        sandhill_stats$NOTHING, "Look whether one experiment's values were entered twice.")) else NULL
      est <- if (is.null(tt)) mean(vb) - mean(va) else if (paired) unname(tt$estimate) else mean(vb) - mean(va)
      back <- function(v) if (log_scale) 10^v else v
      data.frame(parameter = w, series = nm, against = names_s[1L], ratio = if (log_scale) 10^est else NA_real_,
                 difference = if (log_scale) NA_real_ else est,
                 low = if (is.null(tt)) NA_real_ else back(tt$conf.int[1L]), high = if (is.null(tt)) NA_real_ else back(tt$conf.int[2L]),
                 p = if (is.null(tt)) NA_real_ else tt$p.value, paired = paired, n = min(length(va), length(vb)), stringsAsFactors = FALSE)
    }))))
    rows$p_adjusted <- stats::p.adjust(rows$p, "holm")
    rows
  }

  # ---- Whether there is a response ----------------------------------
  # A curve can be drawn through values that only scatter, and it then has an
  # IC50, a half-life or a half-maximal X all the same. So none is given unless the
  # curve changes, over the X measured, by at least 3 times what the values' mean
  # at one X scatters by chance: how far a value lies from its own curve, over the
  # root of how many there are at an X, in all the experiments. From 3 SD a compound
  # counts as having an effect (Inglese et al. 2006). A decay must go down
  # as well, and a rise up, and each curve slow down on its way: one that gets
  # steeper has no half-life. Experiments are judged together, by the mean
  # of their curves, but for the way they go: a half-life is the mean of the experiments'
  # own, and one that goes the other way has none to put into it, only how
  # fast it rises (`against`). NULL where there is a response, and why not where there is none.
  # As many numbers as values leave nothing to tell the scatter by.
  # A saturating curve is 0 at X = 0 whatever the values are, so it counts from the
  # lowest X above 0, and by its two ends: one that goes down, or gets steeper, has
  # its half-maximal X below 0 and can jump in between. Values that go
  # from 0 down to a plateau have one above 0, and it is given.
  LEAST_CHANGE <- 3
  no_response <- function(one, model) {
    timed <- model %in% c("decay", "rise")
    saturates <- model == "saturating"
    if (!timed && !saturates && !model %in% c("dose4", "dose3", "dose5")) return(NULL)
    places <- if (saturates) 2L else 60L
    ends <- function(x) range(if (timed || !any(x > 0)) x else x[x > 0])
    each <- vapply(one$fits, function(f) {
      x <- ends(f$x)
      models[[model]]$f(if (timed || saturates) seq(x[1L], x[2L], length.out = places) else 10^seq(log10(x[1L]), log10(x[2L]), length.out = places), f$p)
    }, numeric(places))
    along <- rowMeans(each)
    of <- function(what) vapply(one$fits, function(f) as.numeric(what(f)), numeric(1))
    from <- along[1L]
    to <- along[places]
    change <- diff(range(along))
    df <- sum(of(function(f) f$df))
    value <- if (df > 0) sqrt(sum(of(function(f) f$sse)) / df) else NA_real_
    mean_of <- value / sqrt(length(one$fits) * mean(of(function(f) f$n / length(unique(f$x)))))
    lost <- if (timed || saturates) names(one$fits)[!(of(function(f) if (timed) f$p$rate else f$p$half) > 0)]
    wrong <- if (timed) (to > from) != (model == "rise") else length(lost) > 0L && to < from
    against <- if (timed && length(one$fits) > 1L) (each[places, ] - each[1L, ]) * (if (model == "rise") -1 else 1) > 1e-10 * abs(each[1L, ])
    why <- if (never_change(along) || (is.finite(mean_of) && change < LEAST_CHANGE * mean_of)) "little change" else
      if (wrong) "wrong way" else if (any(against)) "one wrong way" else if (length(lost)) "no slowing"
    if (!is.null(why)) list(why = why, from = from, to = to, change = change, value = value, mean = mean_of, curves = length(one$fits), lost = lost,
                            against = names(one$fits)[against], ends = each[c(1L, places), against, drop = FALSE], x = ends(unlist(lapply(one$fits, `[[`, "x"))))
  }
  # The experiments that clearly go the other way where one of them has no curve:
  # that nls finds none for a decay that rises says nothing of values that hardly
  # change. Along a straight line they change by 3 times what they lie from it.
  goes_against <- function(u, model, xy) {
    if (!model %in% c("decay", "rise") || identical(xy$repeat_is, "wells") || !identical(xy$combine %||% "each", "each")) return(character())
    runs <- split(u, factor(u$rep, unique(u$rep)))
    if (length(runs) < 2L) return(character())
    names(runs)[vapply(runs, function(d) {
      if (length(unique(d$x)) < 3L || never_change(d$value)) return(FALSE)
      l <- stats::lm(value ~ x, data = d)
      up <- stats::coef(l)[[2L]] * diff(range(d$x)) * (if (model == "rise") -1 else 1)
      up > 0 && up >= LEAST_CHANGE * sqrt(stats::deviance(l) / l$df.residual)
    }, NA)]
  }
  # Why, after the values' name: "they change by little more than they differ by chance".
  # Values with a background left on do change, and only the saturating curve,
  # which starts at 0, hardly does: so it is the curve that is said to.
  # `q`: what `no_response` found.
  other_way_words <- function(against, model) sprintf("in %s they %s", join_and(against), if (model == "rise") "go down, and a rise goes up" else "go up, and a decay goes down")
  no_response_words <- function(q, model) if (model == "saturating") switch(q$why,
    "little change" = "from the lowest X above 0 to the highest, the curve through them changes by little more than they lie from it",
    "wrong way" = "they go down, and this curve goes up",
    "not every curve through them rises to a plateau") else switch(q$why,
    "little change" = paste(if (model %in% c("decay", "rise")) "from the first time to the last" else "from the lowest dose to the highest",
                            "they change by little more than they differ by chance"),
    "wrong way" = if (model == "rise") "they go down, and a rise goes up" else "they go up, and a decay goes down",
    "one wrong way" = other_way_words(q$against, model),
    paste("not every curve through them slows down, as a", if (model == "rise") "rise to a plateau" else "decay", "does"))

  # ---- The line and the correlation --------------------------------
  fit_line <- function(x, y, rows) {
    f <- stats::lm(y ~ x)
    co <- summary(f)$coefficients
    ci <- stats::confint(f)
    pear <- stats::cor.test(x, y, method = "pearson")
    spear <- suppressWarnings(stats::cor.test(x, y, method = "spearman", exact = FALSE))
    loo <- vapply(seq_along(x), function(i) {
      if (length(unique(x[-i])) < 2L) return(NA_real_)
      stats::coef(stats::lm(y[-i] ~ x[-i]))[[2L]]
    }, numeric(1))
    bend <- if (length(unique(x)) >= 4L) summary(stats::lm(y ~ x + I(x^2)))$coefficients[3L, 4L] else NA_real_
    # Whether what is left over spreads alike along the line: its size
    # against the line's value, by rank (8 rows or more).
    spread <- if (length(x) >= 8L) suppressWarnings(stats::cor.test(abs(stats::residuals(f)), stats::fitted(f),
                                                                    method = "spearman", exact = FALSE)) else NULL
    list(n = length(x), slope = co[2L, 1L], slope_low = ci[2L, 1L], slope_high = ci[2L, 2L], intercept = co[1L, 1L],
         intercept_low = ci[1L, 1L], intercept_high = ci[1L, 2L], r_squared = summary(f)$r.squared,
         r = unname(pear$estimate), r_low = pear$conf.int[1L], r_high = pear$conf.int[2L], p = pear$p.value,
         spearman = unname(spear$estimate), spearman_p = spear$p.value, loo_low = min(loo, na.rm = TRUE),
         loo_high = max(loo, na.rm = TRUE), loo_undefined = rows[is.na(loo)], bend_p = bend,
         spread_rho = if (is.null(spread)) NA_real_ else unname(spread$estimate), spread_p = if (is.null(spread)) NA_real_ else spread$p.value,
         moves = rows[is.finite(loo) & (loo < ci[2L, 1L] | loo > ci[2L, 2L])], model = f)
  }

  # ---- The standard curve ------------------------------------
  # Suggested from the standards: a straight line when they lie on one
  # (R^2 of 0.995 or more over their range), four numbers otherwise, when
  # they span at least 30-fold (an S on the tenfold axis).
  never_change <- function(y) diff(range(y)) <= 1e-10 * max(abs(y))
  suggest_standard <- function(x, y) {
    pos <- x > 0
    # A straight line explains nothing of standards that never change: 0/0 in
    # R, or a number made of rounding, by the computer.
    r2 <- if (never_change(y)) 0 else summary(stats::lm(y ~ x))$r.squared
    span <- if (any(pos)) max(x[pos]) / min(x[pos]) else 1
    # An 81-fold, an 11,000-fold: as the number is said.
    fold <- paste(if (grepl("^(8|1[18]([.]|(,...)+$|$))", num(span, 2L))) "an" else "a", paste0(num(span, 2L), "-fold"))
    list(model = if (r2 >= 0.995 || span < 30) "standard_line" else "standard4",
         why = if (r2 >= 0.995) sprintf("The standards lie on a straight line (R² %.3f), so the line is suggested.", r2) else
           if (span < 30) sprintf("The standards span only %s range, too little for an S, so a straight line is suggested (R² %.3f).", fold, r2) else
             sprintf("The standards span %s range and lie on no straight line (R² %.3f), so the four-number curve is suggested.", fold, r2))
  }
  read_back <- function(fit, y) {
    p <- fit$p
    if (fit$model == "standard_line") return((y - p[["intercept"]]) / p[["slope"]])
    ratio <- (p[["top"]] - p[["bottom"]]) / (y - p[["bottom"]]) - 1
    # No amount past either end.
    ratio[!is.na(ratio) & ratio <= 0] <- NA_real_
    10^(p[["lic"]] + log10(ratio) / p[["slope"]])
  }
  # How well an amount read off the curve is known, alike for the four numbers
  # and the straight line: the standard error of its log10 (delta
  # method), from the covariance of the curve's numbers and the scatter of the
  # `wells` averaged in each `y`, as large there as the curve's weights take it
  # to be. Infinite where the curve says nothing; NULL when the standards leave
  # nothing over to tell the scatter from.
  grown <- function(fit, y) pmax(y, 0)^(fit$power %||% 0)
  read_error <- function(fit, y, wells) {
    if (fit$df < 1L) return(NULL)
    p <- fit$p
    if (fit$model == "standard_line") {
      x <- read_back(fit, y)
      x[!(x > 0)] <- NA
      by_y <- 1 / (p$slope * x * log(10))
      by <- cbind(intercept = -by_y, slope = -x * by_y)
    } else {
      above <- y - p$bottom
      ratio <- (p$top - p$bottom) / above - 1
      ratio[!(ratio > 0)] <- NA
      by_ratio <- 1 / (ratio * log(10) * p$slope)
      by_y <- -by_ratio * (p$top - p$bottom) / above^2
      by <- cbind(bottom = by_ratio * (p$top - y) / above^2, top = by_ratio / above, lic = 1, slope = -log10(ratio) / p$slope^2)
    }
    by <- by[, fit$free, drop = FALSE]
    error <- sqrt(pmax(0, rowSums((by %*% fit$V) * by)) + by_y^2 * fit$sse / fit$df * grown(fit, y) / wells)
    ifelse(is.finite(error), error, Inf)
  }
  # The same as a coefficient of variation, in per cent.
  read_cv <- function(error) 100 * sqrt(exp((error * log(10))^2) - 1)
  # The most it may be for an amount to be known: the limit of drLumi's.
  # Standards with no place under it, from the lowest to the highest, can't
  # tell a low amount from a high one.
  KNOWN <- 20L
  places <- function(lowest, highest) 10^seq(log10(lowest), log10(highest), length.out = 25L)
  cv_words <- function(cv) if (cv < 1) "under 1%" else if (cv > 1000) "over 1,000%" else sprintf("%s%%", num(cv, 2L))
  surest <- function(fit, lowest, highest, wells) {
    error <- read_error(fit, models[[fit$model]]$f(places(lowest, highest), fit$p), wells)
    if (is.null(error)) NA_real_ else min(read_cv(error))
  }
  # The least that a well of a straight line's standards is taken to scatter
  # by. In 63 public BCA and Bradford curves the wells of one standard scatter
  # by 3% (the middle one) to 5% (all together) of what they read; a few
  # standards that happen to lie closer to a line don't show that theirs
  # scatter less. So at least 3% of what the standards read; and where one reads
  # 0 or below, the blank was taken off, and absorbance keeps the scatter that
  # it had: 0.005.
  WELL <- c(part = 0.03, blank_off = 0.005)
  least_scatter <- function(y) max(WELL[["part"]] * mean(abs(y)), if (any(y <= 0) && max(y) <= ABSORBANCE) WELL[["blank_off"]])
  least_words <- function(y) if (least_scatter(y) > WELL[["part"]] * mean(abs(y)))
    sprintf("%s, as absorbance does also where the blank was taken off", num(WELL[["blank_off"]])) else
    sprintf("%d%% of what the standards read (%s here)", round(100 * WELL[["part"]]), num(least_scatter(y), 2L))
  # Whether the line's standards change so little that no amount is known to
  # within the limit once a well scatters by that much: a plate without a
  # signal, whose few readings go one way by chance. The ranges and the amounts
  # go by the scatter seen.
  hardly_changes <- function(fit, lowest, highest, wells) {
    if (fit$model != "standard_line") return(FALSE)
    x <- places(lowest, highest)
    apart <- fit$x - mean(fit$x)
    spread <- 1 / fit$n + (x - mean(fit$x))^2 / sum(apart^2) + 1 / wells
    scatter <- max(least_scatter(fit$y), sqrt(fit$sse / fit$df))
    min(read_cv(scatter * sqrt(spread) / (abs(fit$p$slope) * x * log(10)))) > KNOWN
  }
  # Whether the wells of every standard, or of every sample, read exactly the
  # same, as when one reading is typed more than once: copies that count as wells
  # and make a plate look more exact than it is. All together, because the two
  # wells of one sample agree by chance too often. `wells`: those of each;
  # `readings`: all that are written in the same steps.
  typed_twice <- function(wells, readings) {
    repeated <- wells[lengths(wells) > 1L]
    2L * length(repeated) > length(wells) && all(vapply(repeated, function(v) all(v == v[1L]), NA)) &&
      not_by_chance(vapply(repeated, function(v) v[1L], numeric(1)), lengths(repeated), readings)
  }
  # The experiments of a series that read exactly the same at every X, as when
  # one is typed more than once: the names of each such set. A control of 100, or
  # of 1, and 0 are the same in all of them by how they are worked out.
  copied <- function(u) {
    runs <- lapply(split(u, factor(u$rep, unique(u$rep))), function(d) d[order(d$x, d$value), c("x", "value")])
    read <- vapply(runs, function(d) paste(sprintf("%.17g", c(d$x, d$value)), collapse = " "), "")
    alike <- split(names(runs), factor(read, unique(read)))
    unname(Filter(function(k) length(k) > 1L && {
      reads <- runs[[k[1L]]]$value
      not_by_chance(reads[!(reads %in% c(0, 1, 100))], rep(length(k), length(reads)), u$value)
    }, alike))
  }
  # Whether readings that are the same so many times each are too unlikely to be
  # by chance. Real wells and experiments can agree too where they are read in
  # coarse steps, so the chance that all of them do must be under one in a
  # thousand, with wells that scatter as real ones do (`WELL`; experiments
  # scatter more). A highest or a lowest reading that is there more than once tells
  # nothing: it is the reader's limit.
  not_by_chance <- function(reads, times, readings) {
    if (!length(reads)) return(FALSE)
    own <- !(reads %in% range(reads) & reads %in% reads[duplicated(reads)])
    step <- reading_step(readings)
    prod(vapply(which(own), function(i) alike_by_chance(reads[[i]], times[[i]], step), numeric(1))) < 0.001
  }
  # How likely so many wells of one standard are to read the same: that they lie
  # less than a step apart, wherever its steps fall.
  alike_by_chance <- function(reading, wells, step) {
    scatter <- WELL[["part"]] * abs(reading)
    if (scatter <= 0) return(1)
    stats::integrate(function(part) stats::ptukey(part * step / scatter, wells, Inf), 0, 1)$value
  }

  # Why four numbers find no curve for the standards `d`: they go on as
  # steeply at the highest, so the end of the S is out of sight, or not. That
  # they change one way is held against their order and their wells' scatter;
  # wells that are copies of one another have none to tell it by.
  unfitted <- function(d, highest) {
    d <- d[d$x > 0, , drop = FALSE]
    x <- sort(unique(d$x))
    y <- vapply(x, function(v) mean(d$value[d$x == v]), numeric(1))
    n <- length(x)
    steps <- diff(y) / diff(log10(x))
    order <- abs(stats::cor(x, y, method = "spearman"))
    scatter <- max(vapply(x, function(v) diff(range(d$value[d$x == v])), numeric(1)))
    change <- if (scatter > 1e-9 * diff(range(y))) order >= 0.7 && isTRUE(stats::anova(stats::lm(value ~ factor(x), data = d))[["Pr(>F)"]][1L] < 0.001) else
      order >= 0.9
    onward <- change && y[n] %in% range(y) && abs(steps[n - 1L]) >= max(abs(steps)) / 2
    paste("The standard curve could not be fitted to these standards.", if (onward) sprintf(
      "They are still %s at %s, the highest, so where the S ends can't be told.", if (steps[n - 1L] > 0) "rising" else "falling", highest) else
      "Four numbers do not describe them, as when they hardly change along X or one of them is far off.",
      "No sample was read off, and no other curve was tried.", if (onward) "Add a higher standard," else "Look for a standard typed in the wrong row,",
      "or pick the straight line in Change….")
  }

  # How much each well weighs in the four numbers' curve. Automatic goes by the
  # standards' highest reading: a plate reader's absorbance is 10 or less;
  # fluorescence and luminescence are above, and scatter more the higher they
  # read. A script or a table from before there was a choice asks for nothing:
  # the same for all, as then. A reading of 0 or below, or no curve that stays,
  # leaves them the same too, and `without` says why.
  WEIGHTS <- c(equal = 0, `1/Y` = 1, `1/Y2` = 2)
  ABSORBANCE <- 10
  weighed <- function(asked, on, highest) {
    asked <- asked %||% "equal"
    if (!asked %in% c("auto", names(WEIGHTS))) stop(sprintf("weights is “%s”: it can be \"auto\", \"equal\", \"1/Y\" or \"1/Y2\".", asked))
    means <- vapply(split(on$value, on$row), mean, numeric(1))
    up_to <- max(means)
    power <- if (asked == "auto") (if (up_to > ABSORBANCE) 2 else 0) else WEIGHTS[[asked]]
    low <- unique(on$row[on$value <= 0])
    fit <- if (power) fit_weighted(on$x, on$value, power)
    without <- if (power && is.null(fit)) (if (length(low)) sprintf("%s %s 0 or below", named_rows(low), if (length(low) == 1L) "reads" else "read") else "no curve was found that way")
    by <- function(p) if (p == 1) "1/Y" else "1/Y²"
    much <- num(up_to)
    said <- if (!is.null(without)) sprintf(
      "The curve could not be weighted by %s: %s. Every well weighs the same instead, so the low amounts are less sure.", by(power), without) else if (asked == "auto") {
      if (power) sprintf(paste("The curve is weighted by 1/Y²: the standards read up to %s, above %d, so they are taken for fluorescence or luminescence, which scatter more the higher they read.",
        "If they are absorbance in thousandths (2,500 for 2.5), pick “Every well the same” in Change…."), much, ABSORBANCE) else
        sprintf("Every well weighs the same: the standards read up to %s, %d or less, as absorbance does.", much, ABSORBANCE)
    } else if (power) sprintf("The curve is weighted by %s, as picked.", by(power)) else paste0("Every well weighs the same", if (up_to > ABSORBANCE) sprintf(
      ", so the high readings decide the curve and the low amounts are the least sure. The standards read up to %s, as fluorescence or luminescence does: Automatic in Change… weights them by 1/Y².", much) else ".")
    if (is.null(fit)) {
      power <- 0
      fit <- sandhill_stats$tried(fit_one("standard4", on$x, on$value), function() unfitted(on, highest))
    }
    list(fit = fit, weights = names(WEIGHTS)[WEIGHTS == power], said = check("weights", if (is.null(without)) "ok" else "warn", said),
         figure = if (power) sprintf("The curve is weighted by %s.", by(power)) else "Every well weighs the same.",
         methods = if (power) sprintf(", each well weighted by %s, Y being the curve's own%s (Azadeh et al. 2018)", by(power), if (asked == "auto") sprintf(
           ", as for fluorescence and luminescence: the standards read up to %s, above %d", much, ABSORBANCE) else "") else
           paste0(", every well weighing the same", if (!is.null(without)) sprintf(" (it could not be weighted: %s)", without)))
  }

  # The blank (X = 0) against the standards and the samples read off: what
  # reads no further from it than its wells' mean and 2 SD can't be told from
  # it (the usual limit of a kit's leaflet; one well has no SD). `at_most`:
  # the most that a sample can hold and not be told from it, from that limit on the
  # curve and the lowest standards that it reaches. Alike for the four numbers
  # and the line, and the other way round where the readings fall. NULL
  # without a blank. The amounts stay as they are.
  against_blank <- function(std, unk, fit, rising, dil, xu) {
    wells <- std$value[std$x == 0]
    if (!length(wells)) return(NULL)
    way <- if (rising) 1 else -1
    limit <- mean(wells) + way * if (length(wells) > 1L) 2 * stats::sd(wells) else 0
    beyond <- function(y) way * (y - limit) > 1e-9 * abs(limit)
    on <- std[std$x > 0, , drop = FALSE]
    x <- sort(unique(on$x))
    means <- vapply(x, function(v) mean(on$value[on$x == v]), numeric(1))
    like <- !beyond(means)
    reached <- if (all(like)) max(x) else if (like[1L]) x[which(!like)[1L] - 1L] else 0
    # As far as the highest standard, where the limit lies beyond its reading.
    far <- way * (limit - models[[fit$model]]$f(max(x), fit$p)) >= 0
    on_curve <- if (far) max(x) else suppressWarnings(read_back(fit, limit))
    at_most <- max(reached, if (is.finite(on_curve) && on_curve >= min(x)) min(on_curve, max(x)))
    sample <- unk$status == "inside" & unk$plate <= at_most * (1 + 1e-9)
    n <- length(wells)
    reads <- if (n == 1L) sprintf("its one well reads %s (one well tells no scatter)", num(wells)) else
      sprintf("its %d wells read %s on average, %s with 2 SDs %s", n, num(mean(wells)), num(limit), if (rising) "added" else "taken off")
    under <- if (rising) "below" else "above"
    those <- unk$row[sample]
    trust <- if (length(those)) sprintf(": don't trust the %s of %s.", if (length(those) == 1L) "amount" else "amounts", named_rows(those)) else ". No amount given here is that low."
    most <- paste0(num(at_most, if (at_most %in% x) 6L else 3L), xu)
    no_more <- sprintf("%s or less%s can't be told from the blank", most, if (dil != 1) sprintf(" on the plate (%s in the sample)", num(at_most * dil, if (at_most %in% x) 6L else 3L)) else "")
    said <- if (all(like)) sprintf(
      "The blank isn't %s any standard: %s. Where readings %s as the amount goes up, a blank reads the %s, so look whether the right row has the 0. As it is, no sample can be told from the blank.",
      under, reads, if (rising) "rise" else "fall", if (rising) "lowest" else "highest") else if (any(like)) {
      named <- if (sum(like) > 4L && reached == max(x[like])) sprintf("the %d standards from %s to %s%s", sum(like), num(min(x), 6L), num(reached, 6L), xu) else
        sprintf("the %s at %s%s", if (sum(like) == 1L) "standard" else "standards", named_rows(vapply(x[like], num, "", 6L)), xu)
      paste0(sprintf("The blank isn't %s every standard: %s, and %s %s no %s", under, reads, named, if (sum(like) == 1L) "reads" else "read", if (rising) "higher" else "lower"),
             if (at_most > 0) paste0(". A sample of ", no_more, trust) else sprintf(", though lower ones read %s it. Look at %s wells.", if (rising) "above" else "below", if (sum(like) == 1L) "its" else "their"))
    } else if (any(sample)) paste0(sprintf("The blank is %s every standard: %s. But a sample of ", under, reads), no_more, trust) else
      paste0(sprintf("The blank is %s every standard: %s, and the lowest standard reads %s.", under, reads, num(means[1L])),
             if (models[[fit$model]]$log_x) " It is not drawn: the tenfold axis has no 0.")
    ok <- !any(like) && !any(sample)
    warned <- at_most > 0 && !ok
    by <- if (n == 1L) sprintf("the blank's one well (%s)", num(wells)) else sprintf("the mean of the blank's %d wells %s 2 SD (%s)", n, if (rising) "plus" else "minus", num(limit))
    list(sample = sample, said = check("blank", if (ok) "ok" else "warn", said),
         sentence = if (all(like)) " No sample can be told from the blank."[any(unk$status == "inside")] else if (length(those)) sprintf(" %s can't be told from the blank.", named_rows(those)),
         figure = if (all(like)) "No sample can be told from the blank." else if (warned) sprintf("A sample of %s or less can't be told from the blank.", most),
         methods = paste0(if (any(like)) sprintf("%s did not read %s", plural(sum(like), "standard", "standards"), if (rising) "above" else "below") else sprintf("Every standard read %s", if (rising) "above" else "below"),
                          " ", by, if (all(like)) "; no sample can be told from the blank" else if (warned) paste0("; a sample of ", most, " or less on the plate can't be told from the blank"), ". "))
  }

  # ---- Words ------------------------------------------------------------------
  per_unit <- function(u) if (nzchar(u %||% "")) paste0(" ", u) else ""

  run <- function(s) {
    xy <- s$xy
    long <- read_xy(s)
    no_x <- attr(long, "no_x")
    not_x <- attr(long, "not_x")
    used <- long[long$used & !attr(long, "in_words"), , drop = FALSE]
    kind <- xy$kind %||% "curve"
    x_name <- xy$x_name %||% "X"
    x_unit <- xy$x_unit %||% ""
    y_name <- s$values_name %||% "Y"
    y_unit <- s$unit %||% ""
    checks <- check("", "", "")[0L, ]
    left_words <- trimws(paste(sandhill_compare$left_out_words(long, none = ""), ""), "left")
    versions <- c(R = as.character(getRversion()))
    if (requireNamespace("ggplot2", quietly = TRUE)) versions <- c(versions, ggplot2 = as.character(utils::packageVersion("ggplot2")))
    if (!is.null(s$sandhill)) versions <- c(versions, Sandhill = s$sandhill)
    out <- list(can_test = TRUE, why = "", comparisons = data.frame(), groups = data.frame(), spread = NULL,
                left_out_blocks = data.frame(), left_out = long[!long$used, c("row", "series", "rep", "reason")],
                versions = as.list(versions), figures = list())
    fail <- function(why) { out$can_test <- FALSE; out$why <- why; out$sentence <- why; out$checks <- check("xy", "warn", why)
                            out$methods <- ""; out$test <- ""; out$xy <- list(kind = kind); out }

    if (kind == "line") {
      d <- stats::aggregate(value ~ row + x, data = used[is.finite(used$x), , drop = FALSE], FUN = mean)
      d <- d[order(match(d$row, used$row)), , drop = FALSE]
      if (nrow(d) < 3L) return(fail("A line needs at least 3 rows with both values."))
      if (length(unique(d$x)) < 2L) return(fail("Every row has the same X: no line can be drawn through it."))
      if (length(unique(d$value)) < 2L) return(fail(sprintf("Every row has the same %s: there is no line or correlation to work out.", y_name)))
      l <- fit_line(d$x, d$value, d$row)
      t_unit <- if (nzchar(y_unit)) y_unit else ""
      spearman <- identical(xy$correlation, "spearman")
      rho <- if (spearman) l$spearman else l$r
      said_r <- if (spearman) sprintf("Spearman's ρ = %s (%s)", fixed(l$spearman, 2L), pword(l$spearman_p)) else
        sprintf("Pearson's r = %s (%s to %s, %s)", fixed(l$r, 2L), fixed(l$r_low, 2L), fixed(l$r_high, 2L), pword(l$p))
      sentence <- sprintf("%s %s %s%s (95%% interval %s to %s) with each 1%s of %s, and the two go together %s: %s, %s.",
        y_name, if (l$slope >= 0) "rises" else "falls", sig2(abs(l$slope)), if (identical(t_unit, "%")) " percentage points" else per_unit(t_unit),
        sig2(l$slope_low), sig2(l$slope_high), per_unit(x_unit), lower_first(x_name),
        if (abs(rho) >= 0.7) "closely" else if (abs(rho) >= 0.4) "loosely" else "hardly",
        said_r, plural(l$n, xy$row_word %||% "row", xy$rows_word %||% "rows"))
      checks <- rbind(checks, not_x_check(not_x), no_x_check(no_x))
      sets <- sandhill_compare$typed_again(list(matrix(c(d$x, d$value), ncol = 2L, dimnames = list(d$row, NULL))), 1:2)
      if (length(sets)) checks <- rbind(checks, sandhill_compare$copies_check(sandhill_compare$sets_words(sets[[1L]]), paste(" in", x_name, "and", y_name),
        xy$row_word %||% "row", "the p-value can come out too small and the interval too narrow"))
      checks <- rbind(checks, check("rows", "ok", sprintf("%s, one row each: each counts once.", plural(l$n, xy$row_word %||% "row", xy$rows_word %||% "rows"))))
      checks <- rbind(checks, if (is.finite(l$bend_p) && l$bend_p < 0.05) check("bend", "warn", sprintf(
        "The dots bend away from the line (a curve fits better, p = %s): a straight line may not describe them; look at the dots before the slope.",
        sprintf("%.3f", l$bend_p))) else check("bend", "ok", if (is.finite(l$spread_p) && l$spread_p < 0.05)
        "The dots follow the line: what is left over shows no bend." else
        "The dots follow the line: what is left over shows no bend, and spreads alike along it."))
      if (is.finite(l$spread_p) && l$spread_p < 0.05) checks <- rbind(checks, check("spread", "warn", sprintf(
        "What is left over %s along the line (Spearman's ρ = %.2f between its size and the line, p = %s): the intervals are too narrow where it is wide. Y on a log scale may suit.",
        if (l$spread_rho > 0) "grows" else "shrinks", l$spread_rho, sprintf("%.3f", l$spread_p))))
      checks <- rbind(checks, if (length(l$loo_undefined)) check("one", "warn", sprintf(
        "Without %s every X is the same: that one row alone makes the line. Look at the dots (Anscombe's fourth set).",
        paste(l$loo_undefined, collapse = ", "))) else if (length(l$moves)) check("one", "warn", sprintf(
        "%s alone moves the line: left out, the slope leaves its 95%% interval. Check %s's values.", paste(l$moves, collapse = ", "),
        if (length(l$moves) == 1L) "its" else "their")) else check("one", "ok", sprintf(
        "No one %s moves the line: left out in turn, the slope stays between %s and %s.", xy$row_word %||% "row", sig2(l$loo_low), sig2(l$loo_high))))
      checks <- rbind(checks, if (spearman) check("spearman", "ok", sprintf(
        "Spearman's ρ uses only the ranks: a few values far from the rest weigh no more than the others. Pearson's r here is %s.", fixed(l$r, 2L)))
        else check("spearman", "ok", sprintf(
        "Spearman's ρ, from the ranks alone, %s (%s): it is in Change… for values with a few far from the rest.",
        if (abs(l$spearman - l$r) < 0.1) "agrees" else "differs", fixed(l$spearman, 2L))))
      out$test <- if (spearman) "A straight line, and Spearman's correlation" else "A straight line, and Pearson's correlation"
      out$sentence <- sentence
      out$checks <- checks
      out$xy <- list(kind = "line", model = "line", correlation = if (spearman) "spearman" else "pearson",
                     line = l[setdiff(names(l), c("model", "loo_undefined", "moves"))])
      out$methods <- paste0(y_name, " and ", lower_first(x_name), " were measured in ", plural(l$n, xy$row_word %||% "row", xy$rows_word %||% "rows"),
        ". A straight line was fitted by least squares (R's lm), with 95% intervals for its slope and intercept, and Pearson's correlation ",
        "with its 95% interval (Fisher's z); Spearman's rank correlation is given beside it. Each row was left out in turn to see whether ",
        "one moved the line. ", left_words, paste(sprintf("%s %s", names(versions), versions), collapse = "; "), ".")
      if (!is.null(s$output)) {
        dir.create(s$output, recursive = TRUE, showWarnings = FALSE)
        utils::write.table(written(long), file.path(s$output, "values.tsv"), sep = "\t", row.names = FALSE, quote = FALSE)
        line_row <- as.data.frame(out$xy$line[!vapply(out$xy$line, is.null, logical(1))])
        utils::write.table(line_row, file.path(s$output, "line.tsv"), sep = "\t", row.names = FALSE, quote = FALSE)
      }
      if (!is.null(s$figure) && requireNamespace("ggplot2", quietly = TRUE)) {
        out$drawn <- shown_in(function() figure_line(d, l, s), s$figure)
        out$figures <- list(list(file = s$figure$relative %||% s$figure$file, label = s$figure$label %||% paste(y_name, "by", tolower(x_name))))
      }
      return(out)
    }

    if (kind == "standard") {
      dil <- as.numeric(xy$dilution %||% 1)
      wells <- stats::aggregate(value ~ row, data = used, FUN = function(v) c(mean = mean(v), cv = if (length(v) > 1L) stats::sd(v) / mean(v) * 100 else NA, n = length(v)))
      wells <- data.frame(row = wells$row, mean = wells$value[, "mean"], cv = wells$value[, "cv"], n = wells$value[, "n"], stringsAsFactors = FALSE)
      wells$x <- vapply(wells$row, function(r) used$x[used$row == r][1L], numeric(1))
      wells <- wells[order(match(wells$row, used$row)), , drop = FALSE]
      std <- used[is.finite(used$x), , drop = FALSE]
      unk <- wells[!is.finite(wells$x), , drop = FALSE]
      stdm <- wells[is.finite(wells$x), , drop = FALSE]
      if (length(unique(std$x[std$x > 0])) < 4L) return(fail("A standard curve needs at least 4 standards with a value above 0."))
      # A straight line fits these, and then nothing can be read off it.
      if (never_change(stdm$mean)) sandhill_stats$no_answer(paste(
        "The standard curve could not be fitted to these standards. They all have the same value, so a sample's value says nothing of its amount.",
        "No sample was read off, and no other curve was tried. Look whether the right columns are the standards, or a value was typed in the wrong row."),
        sandhill_stats$fit_said(data.frame(value = stdm$mean, x = stdm$x), "x"))
      sug <- suggest_standard(stdm$x, stdm$mean)
      model <- xy$model %||% sug$model
      on <- if (model == "standard4") std[std$x > 0, , drop = FALSE] else std
      xu <- per_unit(x_unit)
      lowest <- min(std$x[std$x > 0]); highest <- max(std$x)
      weights <- if (model == "standard4") weighed(xy$weights, on, paste0(num(highest, 6L), xu))
      fit <- if (is.null(weights)) sandhill_stats$tried(fit_one(model, on$x, on$value), function() unfitted(on, paste0(num(highest, 6L), xu))) else weights$fit
      at <- function(v) models[[model]]$f(v, fit$p)
      y_low <- at(lowest); y_high <- at(highest)
      rising <- y_high > y_low
      unk$plate <- read_back(fit, unk$mean)
      unk$status <- ifelse((rising & unk$mean < y_low) | (!rising & unk$mean > y_low) | (is.finite(unk$plate) & unk$plate < lowest), "below",
                    ifelse((rising & unk$mean > y_high) | (!rising & unk$mean < y_high) | (is.finite(unk$plate) & unk$plate > highest) |
                             !is.finite(unk$plate), "above", "inside"))
      # As sure as the sample with the most wells can be.
      best <- surest(fit, lowest, highest, max(1, unk$n))
      unchecked <- is.na(best)
      none <- if (!unchecked && best > KNOWN) "too loose" else no_signal(fit)
      if (is.null(none) && hardly_changes(fit, lowest, highest, max(1, unk$n))) none <- "little change"
      flat <- !is.null(none)
      if (flat) unk$status <- rep("not read off", nrow(unk))
      unk$plate[unk$status != "inside"] <- NA_real_
      unk$sample <- unk$plate * dil
      # The 95% range of an amount that may be more than 20% off.
      error <- read_error(fit, unk$mean, unk$n) %||% rep(NA_real_, nrow(unk))
      wide <- unk$status == "inside" & !is.na(error) & read_cv(error) > KNOWN
      # Beyond any concentration, and a number still.
      by <- 10^pmin(stats::qt(0.975, max(fit$df, 1)) * error, 100)
      unk$low <- ifelse(wide, unk$sample / by, NA_real_)
      unk$high <- ifelse(wide, unk$sample * by, NA_real_)
      backs <- stdm[stdm$x > 0, , drop = FALSE]
      backs$read <- read_back(fit, backs$mean)
      backs$percent <- backs$read / backs$x * 100
      backs$limit_low <- ifelse(backs$x == lowest, 75, 80)
      backs$limit_high <- ifelse(backs$x == lowest, 125, 120)
      off <- backs[!is.finite(backs$percent) | backs$percent < backs$limit_low | backs$percent > backs$limit_high, , drop = FALSE]
      inside <- sum(unk$status == "inside")
      blank <- if (!flat) against_blank(std, unk, fit, rising, dil, xu)
      unk$like_blank <- blank$sample %||% rep(FALSE, nrow(unk))
      lo_rows <- unk$row[unk$status == "below"]
      hi_rows <- unk$row[unk$status == "above"]
      ends <- sprintf("%s and %s%s", num(lowest, 6L), num(highest, 6L), xu)
      sentence <- if (flat) paste0("These standards can't tell a low amount from a high one: ", switch(none,
        "many curves" = "many different curves fit them as well as this one",
        "no order" = "there is one well of each standard, and their readings don't go one way",
        "little change" = "from the lowest to the highest they change by little more than wells differ by chance",
        sprintf("nowhere between %s is an amount known to within %d%%", ends, KNOWN)), ". No sample was read off.") else
        paste0(sprintf("%d of the %d samples %s inside the standards and read off the curve.", inside, nrow(unk), if (inside == 1L) "is" else "are"),
        if (length(lo_rows)) sprintf(" %s %s below the lowest standard (under %s%s in the sample).", paste(lo_rows, collapse = ", "),
                                     if (length(lo_rows) == 1L) "is" else "are", num(lowest * dil, 6L), xu) else "",
        if (length(hi_rows)) sprintf(" %s %s above the highest: dilute %s more and run %s again.", paste(hi_rows, collapse = ", "),
                                     if (length(hi_rows) == 1L) "is" else "are", if (length(hi_rows) == 1L) "it" else "them",
                                     if (length(hi_rows) == 1L) "it" else "them") else "", blank$sentence,
        if (unchecked && inside) " With so few standards, how well the amounts are known can't be checked." else "")
      checks <- rbind(checks, not_x_check(not_x, standards = TRUE))
      # How far a well lies from the curve: the same all along, or by its weights.
      off_by <- vapply(sqrt(fit$sse / fit$df * grown(fit, c(y_low, y_high))), num, "", 2L)
      if (flat) checks <- rbind(checks, check("flat", "warn", paste0(if (none == "no order") sprintf(
        "From the lowest standard to the highest they read %s.", join_and(vapply(fit$y[order(fit$x)], num, ""))) else if (none == "little change") sprintf(
        "The line goes from %s at the lowest standard to %s at the highest. A well is taken to scatter by at least %s, and then no amount is known to within %d%%.",
        num(y_low), num(y_high), least_words(fit$y), KNOWN) else sprintf(
        "The curve goes from %s at the lowest standard to %s at the highest, and %s.", num(y_low), num(y_high), if (none == "many curves")
          "others with different ends and slopes go through the wells as closely" else if (is.null(fit$power)) sprintf("a well lies about %s from it", off_by[1L]) else
            sprintf("a well there lies about %s and %s from it", off_by[1L], off_by[2L])),
        " Look whether the right rows are the standards, with their concentrations as made, and whether the plate developed.",
        if (none == "many curves") " If it did, add standards where the readings change." else if (none == "little change") " If it did, add higher standards, so that the readings change more.")))
      if (flat) weights$said$text <- sub(", so the low amounts are less sure", "", weights$said$text, fixed = TRUE)
      if (unchecked) checks <- rbind(checks, check("unchecked", "warn", sprintf(
        "The curve has as many numbers as there are standards' wells (%d), so it meets each of them whatever they are, and how well an amount is known can't be checked. Add standards, or a second well of each.", fit$n)))
      copies <- c(standard = typed_twice(split(std$value[std$x > 0], std$x[std$x > 0]), std$value),
                  sample = typed_twice(split(used$value[!is.finite(used$x)], used$row[!is.finite(used$x)]), used$value))
      if (any(copies)) checks <- rbind(checks, check(if (copies[["standard"]]) "copies" else "sample_copies", "warn", paste(
        sprintf("Every %s wells read exactly the same, as when one reading is typed more than once.", paste0(names(copies)[copies], "'s", collapse = " and every ")),
        sprintf("Each counts as a well of its own, so the %s. If they are copies, type each reading once.",
                if (copies[["standard"]]) "plate looks more exact than it is" else "amounts look more exact than they are"))))
      for (r in hi_rows) checks <- rbind(checks, check("above", "warn", sprintf(
        "%s is above the highest standard (%s against %s at %s%s): its value is not read off. Dilute it more and run it again.",
        r, fixed(unk$mean[unk$row == r], 3L), sprintf("%.3f", y_high), num(highest, 6L), xu)))
      for (r in lo_rows) checks <- rbind(checks, check("below", "warn", sprintf(
        "%s is below the lowest standard: under %s%s on the plate, %s in the sample. It is said as that, never as 0.",
        r, num(lowest, 6L), xu, num(lowest * dil, 6L))))
      checks <- rbind(checks, if (nrow(off)) check("standards", "warn", sprintf(
        "%s read back from the curve %s outside 80 to 120%% of what %s (75 to 125%% at the lowest): %s. The curve may not fit there.",
        plural(nrow(off), "standard", "standards"), if (nrow(off) == 1L) "is" else "are", if (nrow(off) == 1L) "it is" else "they are",
        paste(paste0(vapply(off$x, num, "", 6L), xu, ifelse(!is.finite(off$percent), " beyond the curve's end",
                                                             ifelse(off$percent < 0, " below 0", sprintf(" at %.0f%%", off$percent)))), collapse = ", "))) else check("standards", "ok", sprintf(
        "Each standard read back from the curve is %.0f to %.0f%% of what it is: inside 80 to 120%% (75 to 125%% at the lowest).",
        min(backs$percent), max(backs$percent)))[!unchecked || nrow(off), ])
      if (inside && !unchecked) checks <- rbind(checks, check("range", "ok", if (any(wide)) sprintf(
        "%s may be more than %d%% off: %s 95%% range stands beside %s. An amount near the middle of the curve is known best.", named_rows(unk$row[wide]), KNOWN,
        if (sum(wide) == 1L) "its" else "each one's", if (sum(wide) == 1L) "it" else "the amount") else sprintf(
        "Each amount read off is known to within %d%%, by the curve and the sample's own wells.", KNOWN)))
      cvs <- unk$cv[is.finite(unk$cv)]
      if (length(cvs)) {
        worst <- unk$row[which.max(unk$cv)]
        checks <- rbind(checks, if (max(cvs) >= 15) check("cv", "warn", sprintf(
          "%s's wells differ by %s%% (a warning from 15%%): one well may be off.", worst, fixed(max(cvs), 0L))) else check("cv", "ok", sprintf(
          "Each sample's wells agree: they differ by at most %s%% (a warning from 15%%).", fixed(max(cvs), 0L))))
      }
      checks <- rbind(checks, blank$said, weights$said, check("why", "ok", sug$why))
      params <- fit_series(on, model, list(combine = "one"), list(fit))$params
      out$test <- models[[model]]$words
      out$sentence <- sentence
      out$checks <- checks
      out$xy <- list(kind = "standard", model = model, weights = weights$weights, suggested = sug$model, why = sug$why, params = params,
                     unknowns = unk[, c("row", "mean", "cv", "status", "plate", "sample", "low", "high", "like_blank")],
                     standards = backs[, c("row", "x", "mean", "read", "percent")], dilution = dil,
                     lowest = lowest, highest = highest, withheld = none %||% "")
      out$methods <- paste0(plural(length(unique(std$x[std$x > 0])), "standard", "standards"), " were fitted with ",
        if (model == "standard4") paste0("a four-parameter logistic curve on log10 of the concentration (R's nls)", weights$methods) else "a straight line (R's lm)",
        "; each sample's wells were averaged", if (!flat) paste0(", read off the curve and multiplied by its dilution (", num(dil),
        " times). Samples outside the standards were not read off"), ". Each standard was read back from the curve and held to 80 to 120% (75 to 125% at the lowest). ",
        if (identical(none, "many curves")) "The standards do not settle the curve's four numbers (its derivatives by them, scaled, depend on one another to within one part in a million), so no sample was read off. " else
          if (unchecked) paste0("The curve has as many numbers as there are standards' wells, so how well an amount is known could not be worked out",
            if (flat) ", and the standards' readings do not go one way, so no sample was read off", ". ") else paste0(
          "How well an amount is known was worked out from the covariance of the curve's numbers and the scatter of the wells (delta method, on log10 of the ",
          "concentration), as a coefficient of variation. At the best of 25 places from the lowest to the highest standard it was ", cv_words(best),
          if (identical(none, "little change")) sprintf(paste(" by the scatter seen, and over the limit of %d%% (as in drLumi: Sanz et al. 2017) with a well scattering by at least %s,",
            "so no sample was read off. "), KNOWN, least_words(fit$y)) else
          if (flat) sprintf(", over the limit of %d%% (as in drLumi: Sanz et al. 2017), so no sample was read off. ", KNOWN) else
            sprintf(", within the limit of %d%% (as in drLumi: Sanz et al. 2017). ", KNOWN),
          if (any(wide)) sprintf("%s over %d%% %s given with %s 95%% range. ", plural(sum(wide), "sample", "samples"), KNOWN,
                                 if (sum(wide) == 1L) "is" else "are", if (sum(wide) == 1L) "its" else "their") else ""),
        blank$methods, left_words, paste(sprintf("%s %s", names(versions), versions), collapse = "; "), ".")
      if (!is.null(s$output)) {
        dir.create(s$output, recursive = TRUE, showWarnings = FALSE)
        utils::write.table(written(long, samples = TRUE), file.path(s$output, "values.tsv"), sep = "\t", row.names = FALSE, quote = FALSE)
        # The range in columns of its own, never in the amount's; an end
        # outside the standards as the page has it, "<3.125".
        file <- out$xy$unknowns
        file$low <- ifelse(wide & unk$low < lowest * dil, sprintf("<%.15g", lowest * dil), sprintf("%.15g", unk$low))
        file$high <- ifelse(wide & unk$high > highest * dil, sprintf(">%.15g", highest * dil), sprintf("%.15g", unk$high))
        file$low[!wide] <- file$high[!wide] <- NA
        file$note <- if (flat) switch(none, "many curves" = "many curves fit the standards as well", "no order" = "the standards don't go one way",
                                      "little change" = "the standards change too little to tell an amount",
                                      sprintf("the standards tell no amount to within %d%%", KNOWN)) else if (unchecked)
          ifelse(unk$status == "inside", "too few standards to check how well it is known", NA) else
          ifelse(wide, sprintf("may be more than %d%% off: 95%% range", KNOWN), NA)
        file$note <- ifelse(unk$like_blank, paste0(ifelse(is.na(file$note), "", paste0(file$note, "; ")), "can't be told from the blank"), file$note)
        file$like_blank <- NULL
        file$weights <- weights$weights
        names(file)[names(file) == "low"] <- "sample_low"
        names(file)[names(file) == "high"] <- "sample_high"
        utils::write.table(file, file.path(s$output, "unknowns.tsv"), sep = "\t", row.names = FALSE, quote = FALSE, na = "")
        utils::write.table(out$xy$standards, file.path(s$output, "standards.tsv"), sep = "\t", row.names = FALSE, quote = FALSE)
      }
      if (!is.null(s$figure) && requireNamespace("ggplot2", quietly = TRUE)) {
        out$drawn <- shown_in(function() figure_standard(std, unk, fit, model, s, c(y_low, y_high), c(lowest, highest), dil, flat, unchecked, weights$figure, blank$figure), s$figure)
        out$figures <- list(list(file = s$figure$relative %||% s$figure$file, label = s$figure$label %||% "Standard curve"))
      }
      return(out)
    }

    # Curves.
    checks <- rbind(checks, not_x_check(not_x), no_x_check(no_x))
    model <- xy$model %||% "dose4"
    series <- vapply(xy$series, function(se) se$name, "")
    u <- used[is.finite(used$x) & (!models[[model]]$log_x | used$x > 0), , drop = FALSE]
    if (length(unique(u$x)) < length(models[[model]]$params) + 1L)
      return(fail(sprintf("%s needs at least %d values of X.", models[[model]]$words, length(models[[model]]$params) + 1L)))
    per <- lapply(stats::setNames(series, series), function(nm) tryCatch(fit_series(u[u$series == nm, , drop = FALSE], model, xy), error = identity))
    none <- per[vapply(per, inherits, logical(1), "error")]
    per <- per[setdiff(series, names(none))]
    fitted <- per
    # Those whose values tell no IC50 or half-life have their dots, and no curve.
    silent <- Filter(Negate(is.null), lapply(per, no_response, model = model))
    per <- per[setdiff(names(per), names(silent))]
    # What a series without its curve lacks, and what its curve is called.
    main <- number_word(intersect(c("ic50", "half_life", "half", "slope"), shown(model))[1L], model)
    r_words <- paste(sprintf("%s%s: %s", names(none), vapply(none, function(e) if (is.null(e$rep)) "" else paste0(", ", e$rep), ""),
                             vapply(none, conditionMessage, "")), collapse = "; ")
    # One that goes the other way is named, also where another one stopped nls.
    against <- Filter(length, lapply(stats::setNames(nm = names(none)), function(nm) goes_against(u[u$series == nm, , drop = FALSE], model, xy)))
    look_at <- function(runs) sprintf(if (length(runs) > 1L) "Look at %s: whether their values are in the right columns, and what was different in them" else
      "Look at %s: whether its values are in the right column, and what was different in it", join_and(runs))
    if (!length(fitted)) sandhill_stats$no_answer(paste(if (length(none) > 1L) "No curve could be fitted to these values." else "The curve could not be fitted to these values.",
      if (length(against)) sprintf("“%s” does not describe them: %s.", models[[model]]$words, if (length(series) == 1L) other_way_words(against[[1L]], model) else
        paste(vapply(names(against), function(nm) sprintf("%s's %s", nm, sub("^in (.*) they go", "values in \\1 go", other_way_words(against[[nm]], model))), ""), collapse = "; ")) else
        sprintf("“%s” does not describe them, as when they hardly change along X.", models[[model]]$words),
      sprintf("No %s was calculated, and no other curve was tried.", main),
      if (length(against) && length(series) == 1L) paste0(look_at(against[[1L]]), ", or pick another curve in Change….") else "Look for a value typed in the wrong row, or pick another curve in Change…."), r_words)
    # The others are compared with the first series: without its curve,
    # never with the next one instead.
    lost_first <- series[1L] %in% c(names(none), names(silent))
    compared <- length(series) > 1L && !identical(xy$compare, "none")
    a_main <- paste(if (main == "IC50") "an" else "a", main)
    if (length(none)) {
      out$r_words <- r_words
      for (nm in names(none)) checks <- rbind(checks, check("fit", "warn", paste0(
        if (length(against[[nm]])) sprintf("%s has no curve: “%s” could not be fitted to its values. %s.", nm, models[[model]]$words, sub("^in", "In", other_way_words(against[[nm]], model))) else
          sprintf("%s has no curve: “%s” could not be fitted to its values%s, as when they hardly change along X.", nm, models[[model]]$words,
                  if (is.null(none[[nm]]$rep)) "" else paste(" in", none[[nm]]$rep)),
        sprintf(" So it has no %s%s.", main, if (!compared) "" else if (nm == series[1L] && length(per) > 0L)
          ", and nothing is compared: the others are compared with it" else ", and is not compared"),
        " ", if (length(against[[nm]])) look_at(against[[nm]]) else "Look for a value typed in the wrong row", ", or pick another curve in Change….")))
    }
    dose <- model %in% c("dose4", "dose3", "dose5")
    saturates <- model == "saturating"
    at_one <- if (dose) "a dose" else if (saturates) "an X" else "a time"
    for (nm in names(silent)) {
      q <- silent[[nm]]
      its <- if (q$curves > 1L) sprintf("the mean of its %d curves", q$curves) else "the curve"
      if (length(series) > 1L) its <- if (q$curves > 1L) sprintf("the mean of %s's %d curves", nm, q$curves) else sprintf("%s's curve", nm)
      goes <- sprintf("%s goes from %s at %s to %s at %s", sub("^the", "The", its), num(q$from),
                      if (dose) "the lowest dose" else if (saturates) sprintf("%s%s, the lowest X above 0,", num(q$x[1L]), per_unit(x_unit)) else "the start",
                      num(q$to), if (dose) "the highest" else if (saturates) sprintf("%s%s, the highest", num(q$x[2L]), per_unit(x_unit)) else "the end")
      so <- sprintf(" So %s no %s%s.", if (length(series) > 1L) paste(nm, "has") else "there is", main,
                    if (!compared) "" else if (nm == series[1L] && length(per)) ", and nothing is compared: the others are compared with it" else ", and it is not compared")
      checks <- rbind(checks, check("no_response", "warn", switch(q$why,
        "little change" = paste0(goes, sprintf(", and changes by %s in all. A value lies about %s from %s, ", num(q$change), num(q$value, 2L), if (q$curves > 1L) "its curve" else "it"),
          if (isTRUE(q$mean < q$value)) sprintf("so the mean at %s about %s, ", at_one, num(q$mean, 2L)),
          sprintf("and a change of less than %d times that can't be told from chance.", LEAST_CHANGE), so,
          if (saturates) paste(" This curve is 0 where X is 0: if your values have a background, like a blank's reading, take it off them first.",
                               "If not, repeat the experiment: a small change could be hidden, and more experiments can tell it.") else sprintf(" That doesn't show that %s: a small %s could be hidden. Repeat the experiment, and a smaller one can be told; %s.",
                  if (dose) "there is no effect" else "nothing changes", if (dose) "one" else "change",
                  if (dose) "higher doses help where the effect comes later" else sprintf("later times help where it %s slowly", if (model == "rise") "rises" else "falls"))),
        "wrong way" = paste0(goes, if (saturates) ": it goes down, and this curve goes up." else if (model == "rise") ": it goes down, and a rise goes up." else ": it goes up, and a decay goes down.", so,
          sprintf(" Look whether the right columns are %s and the values, or pick another curve in Change….", if (saturates) "X" else "the times")),
        "one wrong way" = {
          way <- if (model == "rise") "down" else "up"
          one <- length(q$against) == 1L
          spans <- sprintf("from %s at the start to %s at the end", vapply(q$ends[1L, ], num, ""), vapply(q$ends[2L, ], num, ""))
          paste0(sprintf("In %s the curve%s%s go%s %s, %s", join_and(q$against), if (one) "" else "s", if (length(series) > 1L) paste(" of", nm) else "", if (one) "es" else "", way, join_and(spans)),
            if (model == "rise") ", and a rise goes up." else ", and a decay goes down.", so, sprintf(" In the mean of the experiments, how fast %s would count as a half-life. ", if (one) paste("it goes", way) else paste("they go", way)),
            look_at(q$against), ". No experiment is left out by itself. Where the values only scatter, later times or the mean of more wells at each time show the ", if (model == "rise") "rise." else "decay.")
        },
        if (saturates) paste0(if (q$curves > 1L) sprintf("In %s the curve%s", join_and(q$lost), if (length(series) > 1L) paste(" of", nm) else "") else sub("^the", "The", its),
          " doesn't rise to a plateau.", so, " Look for a value typed in the wrong row, or measure at higher X.") else paste0(if (q$curves > 1L) sprintf("In %s the curve%s", join_and(q$lost), if (length(series) > 1L) paste(" of", nm) else "") else sub("^the", "The", its),
          " gets steeper all the way, and a ", if (model == "rise") "rise to a plateau" else "decay", " slows down.", so,
          " Look for a value typed in the wrong row, or add later times."))))
    }
    # Experiments that look typed more than once, those of several series
    # together. Wells of one experiment are averaged, and a copy changes nothing.
    if (!identical(xy$repeat_is, "wells")) {
      sets <- do.call(rbind, lapply(names(fitted), function(nm) {
        k <- copied(u[u$series == nm, , drop = FALSE])
        if (length(k)) data.frame(series = nm, runs = vapply(k, join_and, ""), stringsAsFactors = FALSE)
      }))
      for (runs in unique(sets$runs)) {
        of <- sets$series[sets$runs == runs]
        checks <- rbind(checks, check("copies", "warn", paste0(
          if (length(series) > 1L) sprintf("In %s, ", named_rows(of)), runs, " read exactly the same at every ", sub("^an? ", "", at_one),
          ", as when one experiment is typed more than once. Each counts as an experiment of its own, so the ",
          if (any(of %in% names(per))) "95% interval comes out too narrow" else "values look more exact than they are",
          ". If they are copies, type the experiment once.")))
      }
    }
    params <- do.call(rbind, lapply(names(per), function(nm) cbind(series = nm, per[[nm]]$params, stringsAsFactors = FALSE))) %||%
      data.frame(series = character(), parameter = character(), estimate = numeric(), low = numeric(), high = numeric(), fixed = logical(), each = character())
    cmp <- if (lost_first || !length(per)) data.frame() else compare_series(per, xy, model)
    guesses <- character(); guess_said <- character()
    params$guess <- rep("", nrow(params))
    rising <- character()
    if (dose) for (nm in names(per)) {
      curve <- per[[nm]]$curve
      r <- reached(curve, u$x[u$series == nm])
      last <- last_end(curve)
      verb <- if ((curve$top > curve$bottom) == (last == "bottom")) "falling" else "rising"
      if (last == "top") rising <- c(rising, nm)
      # Not where five numbers have their bottom above their top.
      or_fix <- function(end, when, add) if (curve$top < curve$bottom) sub("a", "A", add) else
        sprintf("Fix its %s at %s in Change… if %s, or %s", end, if (end == "bottom") "0" else "100", when, add)
      full <- if (verb == "falling") "every cell dies at enough drug" else "enough drug has its full effect"
      first <- setdiff(c("top", "bottom"), last)
      ends <- list(c(last, "high_end", "highest", or_fix(last, full, "add higher doses.")),
                   c(first, "low_end", "lowest", or_fix(first, "the lowest doses do nothing", "add lower doses.")))
      for (e in ends) {
        if (!is.null(xy[[paste0("fix_", e[1L])]])) next
        if (r[[e[2L]]] < 0.9) {
          this <- params$series == nm & params$parameter == e[1L]
          prow <- params[this, ]
          params$guess[this] <- e[3L]
          at <- num(if (e[2L] == "high_end") max(u$x[u$series == nm]) else min(u$x[u$series == nm][u$x[u$series == nm] > 0]))
          checks <- rbind(checks, check("end", "warn", sprintf(
            "%s is still %s at %s%s, your %s dose: its %s is a guess (%s to %s%s), and so is its IC50. %s", nm, verb,
            at, per_unit(x_unit), e[3L], e[1L],
            sig2(prow$low), sig2(prow$high), unit_after(y_unit), e[4L])))
          guesses <- c(guesses, nm)
          # The sentence's words, as drawn: "DU145 is still falling at
          # 300 nM, so its bottom and its IC50 are a guess".
          guess_said <- c(guess_said, sprintf("%s is still %s at %s%s, so its %s and its IC50 are a guess", nm, verb, at, per_unit(x_unit), e[1L]))
        }
      }
    }
    # A saturating curve that is not halfway at the highest X: its half-maximal X
    # lies beyond every value, and so does the plateau, unless it was given.
    # The numbers stay, said to be a guess.
    beyond <- character()
    if (saturates) for (nm in names(per)) {
      highest <- max(u$x[u$series == nm])
      own <- params$series == nm
      if (!(params$estimate[own & params$parameter == "half"] > highest)) next
      beyond <- c(beyond, nm)
      free <- is.null(xy$fix_top)
      params$guess[own & params$parameter %in% c("half", if (free) "top")] <- "highest"
      top <- params[own & params$parameter == "top", ]
      still <- sprintf("%s is still %s at %s%s", nm, if (top$estimate < 0) "falling" else "rising", num(highest), per_unit(x_unit))
      checks <- rbind(checks, check("end", "warn", paste0(still, ", your highest X: its ",
        if (free) sprintf("plateau is a guess%s, and so is its half-maximal X, which lies beyond every X measured.",
                          if (is.finite(top$low) && is.finite(top$high)) sprintf(" (%s to %s%s)", sig2(top$low), sig2(top$high), unit_after(y_unit)) else "") else
          "half-maximal X is a guess, as it lies beyond every X measured.", " Add higher X.")))
      guesses <- c(guesses, nm)
      guess_said <- c(guess_said, paste0(still, if (free) ", so its plateau and its half-maximal X are a guess" else ", so its half-maximal X is a guess"))
    }
    flat <- setdiff(names(per), guesses)
    if (dose && length(flat)) checks <- rbind(checks, check("ends", "ok", sprintf(
      "%s flat at both ends inside your doses, so %s top and bottom are measured, not guessed.",
      if (length(flat) == 1L && length(per) + length(silent) > 1L) paste0(flat, "'s curve is") else if (length(flat) == 1L) "The curve is" else
        paste(join_and(flat), "are"), if (length(flat) == 1L) "its" else "their")))
    # The curves, and the experiments behind them: one curve may be fitted
    # to several experiments' values at once.
    most <- function(of, what) max(vapply(of, function(p) p[[what]], integer(1)))
    n_each <- most(if (length(per)) per else fitted, "n")
    experiments <- most(if (length(per)) per else fitted, "experiments")
    each_word <- if (identical(xy$repeat_is, "wells")) "wells of one experiment" else "experiments"
    if (!length(per)) {
      # Nothing was given that these would explain.
    } else if (identical(xy$combine %||% "each", "each") && !identical(xy$repeat_is, "wells") && n_each > 1L) {
      checks <- rbind(checks, check("unit", "ok", sprintf(
        "%d experiments, each fitted on its own: each %s comes from its %d curves%s, so n is %d.",
        n_each, if (dose) "IC50" else if (model %in% c("decay", "rise")) "half-life" else "number", n_each,
        if (dose || model %in% c("decay", "rise", "saturating")) " (on the log scale)" else "", n_each)))
    } else if (identical(xy$repeat_is, "wells")) {
      checks <- rbind(checks, check("unit", "warn", "The repeats are wells of one experiment: averaged at each X, one curve. Its interval says how well the curve fits, not whether it comes back in another experiment."))
    }
    # One curve for each series gives a ratio, with nothing to test it by.
    # Holm's counts the tests made: with one, there is nothing to adjust.
    ratio_only <- nrow(cmp) > 0L && !any(is.finite(cmp$p))
    several <- sum(is.finite(cmp$p)) > 1L
    # The numbers compared, the first as ratios on the log scale and any
    # others as differences: each is named, none that was not compared.
    numbers <- unique(cmp$parameter)
    others <- vapply(numbers[-1L], number_word, "", model = model, many = TRUE)
    main_ones <- if (length(numbers)) number_word(numbers[1L], model, TRUE)
    all_ones <- join_and(c(main_ones, others))
    test_on <- function(test) if (length(others)) sprintf("%s, the %s on their logarithms", test, main_ones) else paste(test, "on their logarithms")
    if (ratio_only) checks <- rbind(checks, check("compare", "warn", sprintf(
      "%s: the %s compared%s without an interval or a test. %s.",
      if (identical(xy$repeat_is, "wells")) "The wells are of one experiment" else if (experiments > n_each)
        "One curve through every value for each series" else "One experiment for each series",
      paste(all_ones, "are"),
      if (length(others)) "" else if (dose) " as a ratio alone," else " as ratios alone,",
      if (experiments > n_each) "A curve for each experiment gives both" else "Repeat it in other experiments for both")))
    # Each series is compared with the first in its own way: inside each
    # experiment when they share theirs, as separate experiments when not,
    # without a test when either has only one.
    ways <- if (nrow(cmp)) split(cmp$series, factor(ifelse(!is.finite(cmp$p), "untested", ifelse(cmp$paired, "inside", "separate")),
                                                    levels = c("inside", "separate", "untested")), drop = TRUE)
    ways <- lapply(ways, function(nms) join_and(unique(nms)))
    if (length(ways) > 1L) checks <- rbind(checks, check("compare", "ok", paste0("Compared with ", names(per)[1L], ": ", paste(c(
      if (length(ways$inside)) sprintf("%s inside each experiment (%s)", ways$inside, test_on("a paired test")),
      if (length(ways$separate)) sprintf("%s as separate experiments (%s)", ways$separate, test_on("Welch's test")),
      if (length(ways$untested)) sprintf("%s %s, without a test", ways$untested, if (length(others)) "by its numbers alone" else "as a ratio alone")), collapse = "; "), ".")))
    else if (nrow(cmp) && !ratio_only) checks <- rbind(checks, check("compare", "ok", sprintf(
      "%s: the %s compared %s.", if (all(cmp$paired)) sprintf("%d experiments, each with every series", n_each) else "Separate experiments for each series",
      all_ones, if (all(cmp$paired)) sprintf("inside each experiment (%s), so a more sensitive day counts once", test_on("a paired test")) else
        sprintf("as separate experiments (%s)", test_on("Welch's test")))))
    if (dose && length(per)) checks <- rbind(checks, check("halfway", "ok",
      "Each IC50 is where the curve is halfway between its own top and bottom, not where the response is 50."))
    if (model == "decay" && identical(xy$fix_top, 100)) checks <- rbind(checks, check("start", "ok",
      "Each value is a per cent of its own time 0, so the start is 100 in every experiment and is not fitted."))
    # The sentence.
    pv <- function(nm, w) params[params$series == nm & params$parameter == w, , drop = FALSE]
    xu <- per_unit(x_unit)
    guess_note <- if (length(guess_said)) sprintf(" %s: see the %s.", paste(unique(guess_said), collapse = "; "),
                                                  if (length(guess_said) == 1L) "warning" else "warnings") else ""
    sentence <- if (!length(per)) "" else if (nrow(cmp)) {
      paste0(comparison_sentences(cmp, model, dose, x_name, y_unit, function(nm) paste0(sig2(pv(nm, numbers[1L])$estimate), xu)),
        guess_note)
    } else if (length(per) > 1L) {
      # Several curves, none compared: each one's own number, by its name.
      what <- if (dose) "ic50" else if (model %in% c("decay", "rise")) "half_life" else if (model == "saturating") "half" else "slope"
      digits <- if (what == "slope") num else sig2
      own <- vapply(seq_along(per), function(i) {
        v <- pv(names(per)[i], what)
        sprintf("%s%s for %s (95%% interval %s to %s%s)", digits(v$estimate), if (what == "slope") "" else xu, names(per)[i], digits(v$low), digits(v$high),
                if (i == 1L || per[[i]]$experiments != per[[1L]]$experiments) paste(",", plural(per[[i]]$experiments, "experiment", "experiments")) else "")
      }, "")
      paste0(if (dose) paste0("Half of ", lower_first(x_name), "'s effect is reached at ", join_and(own), ": the IC50s.") else
               if (model %in% c("decay", "rise")) paste0(y_name, if (model == "decay") " halves every " else " goes halfway to its plateau every ", join_and(own), ".") else
               if (model == "saturating") paste0(y_name, " reaches half its plateau at ", join_and(own), ".") else
               sprintf("For each %s of %s, %s changes %s.", if (model == "line_log") "tenfold" else paste0("1", xu), x_name, y_name, join_and(own)),
             " They are not compared.", guess_note)
    } else if (dose) {
      nm <- names(per)[1L]
      ic <- pv(nm, "ic50")
      from_to <- if (nm %in% rising) c("bottom", "top") else c("top", "bottom")
      from <- pv(nm, from_to[1L])$estimate; to <- pv(nm, from_to[2L])$estimate
      sprintf("Half of %s's effect is reached at %s%s (95%% interval %s to %s, %s): the IC50. %s %s from %s%s to %s%s.",
        lower_first(x_name), sig2(ic$estimate), xu, sig2(ic$low), sig2(ic$high), plural(per[[nm]]$experiments, "experiment", "experiments"),
        y_name, if (from > to) "falls" else "rises", sig2(from), unit_after(y_unit), sig2(to), unit_after(y_unit))
    } else if (model %in% c("decay", "rise")) {
      nm <- names(per)[1L]
      hl <- pv(nm, "half_life"); fl <- pv(nm, if (model == "decay") "bottom" else "top")
      sprintf("%s %s every %s%s (95%% interval %s to %s, %s), %s %s of %s.", y_name, if (model == "decay") "halves" else
        "goes halfway to its plateau", sig2(hl$estimate), xu, sig2(hl$low), sig2(hl$high), plural(per[[nm]]$experiments, "experiment", "experiments"),
        if (model == "decay") "falling to" else "rising to",
        if (model == "decay") "a floor" else "a plateau", paste0(sig2(fl$estimate), unit_after(y_unit)))
    } else if (model == "saturating") {
      nm <- names(per)[1L]
      hf <- pv(nm, "half"); tp <- pv(nm, "top")
      paste0(sprintf("%s reaches half its plateau (%s) at %s%s (95%% interval %s to %s).", y_name, num(tp$estimate), sig2(hf$estimate), xu,
                     sig2(hf$low), sig2(hf$high)), guess_note)
    } else {
      nm <- names(per)[1L]
      sl <- pv(nm, "slope")
      # A line on the log of the dose changes with each tenfold; a line, with
      # each 1 of X.
      each <- if (model == "line_log") "tenfold" else paste0("1", xu)
      sprintf("%s changes %s for each %s of %s (95%% interval %s to %s).", y_name, num(sl$estimate), each, x_name, num(sl$low), num(sl$high))
    }
    out$test <- models[[model]]$words
    # One curve left of several is said by its name; the series without one,
    # by theirs.
    without <- if (length(none)) sprintf(" No curve could be fitted to %s.", join_and(names(none))) else ""
    if (length(none) + length(silent) && length(per) == 1L) sentence <- paste0(names(per), ": ", lower_first(sentence))
    whys <- vapply(silent, no_response_words, "", model = model)
    by_why <- split(names(silent), factor(whys, unique(whys)))
    untold <- if (length(silent)) paste0(
      paste(sprintf(" %s values can't tell %s: %s.", if (length(series) == 1L) "These" else vapply(by_why, function(nms) join_and(paste0(nms, "'s")), ""),
                    a_main, names(by_why)), collapse = ""),
      sprintf(" No %s is given%s%s.", main, if (length(per) || length(none)) paste(" for", join_and(names(silent))) else "",
              if (!compared) "" else if (!length(per)) ", and nothing is compared" else if (series[1L] %in% names(silent)) ", so nothing is compared with it" else
                if (length(silent) == 1L) ", so it is not compared" else ", so they are not compared")) else ""
    out$sentence <- trimws(paste0(sentence, untold, without))
    out$checks <- checks
    curves <- lapply(names(per), function(nm) per[[nm]]$curve)
    names(curves) <- names(per)
    out$xy <- list(kind = "curve", model = model, params = params, comparisons = cmp, curves = curves,
                   guesses = I(guesses), rising = I(rising), n = n_each)
    if (length(silent)) out$xy$no_response <- data.frame(series = names(silent), why = vapply(silent, `[[`, "", "why", USE.NAMES = FALSE))
    # The methods in a paper's words: the curve and its numbers named,
    # X said as doses or times with their range, and only the number
    # put together on the log scale named.
    said <- c(dose4 = "A four-parameter logistic curve (top, bottom, IC50 and slope)",
              dose3 = "A three-parameter logistic curve (top, bottom and IC50; slope fixed at 1)",
              dose5 = "A five-parameter logistic curve (top, bottom, IC50, slope and asymmetry)",
              line_log = "A straight line on log10 of the dose", saturating = "A saturating curve (plateau and half-maximal X)",
              decay = "A one-phase decay to a plateau (start, floor and half-life)",
              rise = "A one-phase rise to a plateau (start, plateau and half-life)", line = "A straight line")[[model]]
    logged <- c(dose4 = "the IC50", dose3 = "the IC50", dose5 = "the IC50", decay = "the half-life", rise = "the half-life",
                saturating = "the half-maximal X")[model]
    compared <- paste0(toupper(substr(all_ones, 1L, 1L)), substr(all_ones, 2L, nchar(all_ones)))
    # "paired t-test on log10 IC50"; with others, only the IC50s are on it.
    on_log10 <- function(test) if (length(others)) sprintf("%ss, the %s on log10", test, main_ones) else
      sprintf("%s on log10 %s", test, number_word(numbers[1L], model))
    as_what <- if (length(others)) sprintf("the %s as ratios and the %s as differences", main_ones, if (length(others) > 1L) "others" else others) else "as ratios"
    xs <- sort(unique(u$x))
    at <- if (model %in% c("dose4", "dose3", "dose5", "line_log")) sprintf("%d doses of %s, %s to %s%s,", length(xs), lower_first(x_name),
                                                                         num(xs[1L]), num(xs[length(xs)]), per_unit(x_unit))
      else if (model %in% c("decay", "rise")) sprintf("%d times (%s, %s to %s)", length(xs), lower_first(x_name), num(xs[1L]), num(xs[length(xs)]))
      else sprintf("%d values of %s, %s to %s%s,", length(xs), lower_first(x_name), num(xs[1L]), num(xs[length(xs)]), per_unit(x_unit))
    out$methods <- paste0(y_name, " was measured at ", at, " in ",
      if (identical(xy$repeat_is, "wells")) "wells of one experiment, averaged at each value" else plural(most(fitted, "experiments"), "independent experiment", "independent experiments"),
      if (length(series) > 1L) sprintf(", for each of %s", join_and(series)) else "", ". ",
      said, " was fitted by least squares (R's nls)",
      if (identical(xy$combine %||% "each", "each") && !identical(xy$repeat_is, "wells") && most(fitted, "n") > 1L)
        paste0(" to each experiment, and each number put together across the experiments as a mean with its 95% interval",
               if (!is.na(logged)) sprintf(" (%s on the log scale)", logged) else "")
      else paste0(if (most(fitted, "experiments") > most(fitted, "n")) " to every experiment's values at once", " with 95% intervals from the fit"), ".", without,
      paste(vapply(names(by_why), function(why) {
        q <- silent[by_why[[why]]]
        one <- length(q) == 1L
        its <- if (one) "its" else "their"
        paste0(sprintf(" No %s is given%s: ", main, if (length(series) > 1L) paste(" for", join_and(names(q))) else ""), switch(q[[1L]]$why,
          "little change" = sprintf("over the %s %s changed by %s, less than %d times the scatter of %s (%s, from the residual standard deviation), the line for an effect in Inglese et al. (2006).",
            if (dose) "doses" else if (saturates) "X above 0" else "times", if (q[[1L]]$curves > 1L) paste("the mean of", its, "curves") else paste(its, if (one) "curve" else "curves"),
            join_and(vapply(q, function(v) num(v$change), "")), LEAST_CHANGE,
            if (isTRUE(q[[1L]]$mean < q[[1L]]$value)) paste("the mean at", at_one) else paste("the values about", if (one) "it" else "them"),
            join_and(vapply(q, function(v) num(v$mean, 2L), ""))),
          "wrong way" = paste(its, if (model %in% c("rise", "saturating")) "values fall." else "values rise."),
          "one wrong way" = paste0(its, if (model == "rise") " values fall in " else " values rise in ", join_and(q[[1L]]$against), "."),
          paste("not every one of", its, "curves", if (saturates) "rises to a plateau." else "slows down.")))
      }, ""), collapse = ""),
      if (length(beyond)) sprintf(" The %s%s %s above the highest X measured, so %s extrapolated.", number_word("half", model, length(beyond) > 1L),
                                  if (length(series) > 1L) paste(" of", join_and(beyond)) else "", if (length(beyond) > 1L) "lie" else "lies",
                                  if (length(beyond) > 1L) (if (is.null(xy$fix_top)) "they and the plateaus are" else "they are") else if (is.null(xy$fix_top)) "it and the plateau are" else "it is") else "",
      if (!is.null(xy$fix_bottom)) sprintf(" The bottom was fixed at %s.", num(xy$fix_bottom)) else "",
      if (!is.null(xy$fix_top)) sprintf(" The %s was fixed at %s.", number_word("top", model), num(xy$fix_top)) else "",
      if (ratio_only) sprintf(" %s were compared%s %s, without a test.", compared, if (length(others)) "," else "", as_what) else if (nrow(cmp))
        sprintf(" %s were compared %s, %s%s with 95%% intervals%s.", compared,
          paste0(c(inside = sprintf("inside each experiment (%s)", on_log10("paired t-test")),
                   separate = sprintf("between separate experiments (%s)", on_log10("Welch's t-test")),
                   untested = sprintf("without a test (one %s)", if (length(others)) "curve" else number_word(numbers[1L], model)))[names(ways)],
                 if (length(ways) > 1L) paste(" for", unlist(ways)) else "", collapse = ", "),
          as_what, if (length(others)) "," else "", if (several) ", with Holm's adjustment" else "") else "",
      " ", left_words, paste(sprintf("%s %s", names(versions), versions), collapse = "; "), ".")
    if (!is.null(s$output)) {
      dir.create(s$output, recursive = TRUE, showWarnings = FALSE)
      utils::write.table(long, file.path(s$output, "values.tsv"), sep = "\t", row.names = FALSE, quote = FALSE)
      file <- params[names(params) != "guess"]
      if (length(silent) || length(beyond)) file$note <- rep(NA_character_, nrow(file))
      if (length(beyond)) file$note[params$guess != ""] <- "a guess: the half-maximal X is above the highest X measured"
      # The row of a number that isn't given is empty and says why.
      if (length(silent)) file <- rbind(file, data.frame(
        series = names(silent), parameter = shown(model)[shown(model) %in% c("ic50", "half_life", "half")], estimate = NA_real_, low = NA_real_, high = NA_real_, fixed = NA, each = NA_character_,
        note = vapply(silent, function(q) switch(q$why,
          "little change" = if (saturates) "not given: the curve changes by little more than the values lie from it" else "not given: the values change by little more than they differ by chance",
          "wrong way" = if (model %in% c("rise", "saturating")) "not given: the values go down" else "not given: the values go up",
          "one wrong way" = paste("not given: the values go", if (model == "rise") "down in" else "up in", join_and(q$against)),
          if (saturates) "not given: not every curve rises to a plateau" else "not given: not every curve slows down"), "")))
      utils::write.table(file, file.path(s$output, "parameters.tsv"), sep = "\t", row.names = FALSE, quote = FALSE, na = "")
      if (nrow(cmp)) utils::write.table(cmp, file.path(s$output, "comparisons.tsv"), sep = "\t", row.names = FALSE, quote = FALSE)
    }
    if (!is.null(s$figure) && requireNamespace("ggplot2", quietly = TRUE)) {
      out$drawn <- shown_in(function() figure_curves(u, per, model, s, params, series, silent, most(fitted, "experiments")), s$figure)
      out$figures <- list(list(file = s$figure$relative %||% s$figure$file, label = s$figure$label %||% paste(y_name, "by", tolower(x_name))))
    }
    out
  }

  # ---- Figures ---------------------------------------------------------------
  theme_of <- function(o) ggplot2::theme_classic(base_size = o$text_size %||% 13) +
    ggplot2::theme(text = ggplot2::element_text(face = "plain", family = sandhill_font$family()), plot.title = ggplot2::element_text(face = "plain"),
                   plot.caption = ggplot2::element_text(hjust = 0.5, size = ggplot2::rel(0.75)),
                   legend.position = "top", legend.title = ggplot2::element_blank())
  # The figure that `once` draws, given `s` with the text's size that leaves the
  # panel its height where a long title or name of an axis takes more lines, and
  # those words with the line `under` them (names_around, `caption`).
  figure_xy <- function(s, once) {
    sandhill_compare$whole_words(s, function(s) {
      asked <- s
      words <- function(s) sandhill_compare$names_around(list(title = s$options$title, y = y_label(s), x = x_label(s)), s)
      known <- s$figure$around
      if (!is.null(known)) {
        high <- 72 * (s$figure$height %||% 4)
        s <- sandhill_compare$leave_room(s, function(s) known[["around"]] + words(s)$lines, max(0.5, min(0.75, known[["around"]] * (s$options$text_size %||% 13) / high)),
                                         fits = function(s) !length(words(s)$cut))
      }
      on <- words(s)
      p <- once(s, on)
      p <- sandhill_compare$drawn_with(p, asked, s)
      attr(p, "sandhill_words") <- on
      sandhill_compare$marked_for_page(p, asked, list(), function(s) figure_xy(s, once), low = if (is.null(known)) 0 else 8 * asked$figure$one_size)
    })
  }
  # The figure that `once` draws, written to its file; what is said of it.
  shown_in <- function(once, f) {
    p <- sandhill_font$lettered(once)
    sandhill_compare$draw(p, f)
    sandhill_compare$as_drawn(p)
  }
  # The figure `p` with its words: `on`, figure_xy's, and `text` under it.
  worded <- function(p, s, on, text) {
    lines <- sandhill_compare$lines_under(c(if (!isFALSE(s$options$caption)) text, sandhill_compare$said_small(on$cut)), s, 5)
    p + ggplot2::labs(x = on$x$labels, y = on$y$labels, title = on$title$labels, caption = if (length(lines)) paste(lines, collapse = "\n")) +
      theme_of(s$options) + sandhill_compare$sized_names(on)
  }
  y_label <- function(s) s$options$axis_name %||% paste0(s$values_name %||% "Y", if (nzchar(s$unit %||% "")) paste0(" (", s$unit, ")") else "")
  x_label <- function(s) paste0(s$xy$x_name %||% "X", if (nzchar(s$xy$x_unit %||% "")) paste0(" (", s$xy$x_unit, ")") else "")
  dot <- function(o) switch(o$dot_size %||% "medium", small = 1.8, large = 3.6, 2.6)

  # The dashed lines' labels (each IC50, half-life...), over the axis: each
  # beside its own line, with nothing over one another at any size of the
  # figure and its text. Where they stand is worked
  # out as the figure is drawn, from its real width: on the screen, in a
  # saved file and on a figure page. A label stands to the right of its
  # line, at the bottom, unless another label, line, curve or dot is there:
  # then to its left, then higher beside it. `marks`: x, y (where the line ends) and
  # label; `lines` and `pts`: what else is drawn. Gives two layers: paper
  # under the labels, which goes over the dashed lines, and the labels.
  place_labels <- function(at, width, room) {
    # In points from the panel's left: `at$x` the lines, `at$top` how high
    # each goes, `width` the labels' widths, `room` the panel's, the height
    # of a row, and the dots and curves as x and y.
    n <- length(width)
    gap <- room$row * 0.3
    spot <- function(i, side, row) {
      left <- if (side == 1L) at$x[i] + gap else at$x[i] - gap - width[i]
      c(left = left, right = left + width[i], bottom = room$row * (row + 0.15), row = row)
    }
    placed <- matrix(NA_real_, n, 4L, dimnames = list(NULL, c("left", "right", "bottom", "row")))
    clash <- function(s) any(placed[, "row"] == s[["row"]] & placed[, "left"] < s[["right"]] + gap & placed[, "right"] > s[["left"]] - gap, na.rm = TRUE)
    cost <- function(i, s) {
      top <- s[["bottom"]] + room$row * 0.85
      inside <- function(x, y, pad) any(x > s[["left"]] - pad & x < s[["right"]] + pad & y > s[["bottom"]] - pad & y < top + pad)
      10 * inside(room$dots$x, room$dots$y, room$dot) + 8 * inside(room$curves$x, room$curves$y, 1) +
        3 * sum(at$x[-i] > s[["left"]] - 1 & at$x[-i] < s[["right"]] + 1 & at$top[-i] > s[["bottom"]])
    }
    # The outermost first: their outer sides are free.
    o <- order(at$x)
    turn <- unique(c(rev(o)[seq_len(min(1L, n))], o))
    for (i in turn) {
      best <- NULL
      for (row in seq_len(n) - 1L) for (side in c(1L, -1L)) {
        s <- spot(i, side, row)
        if (s[["left"]] < 0 || s[["right"]] > room$width || clash(s)) next
        # Beside its line, not over its end, while there is a place.
        over <- s[["bottom"]] + room$row * 0.85 > at$top[i]
        worth <- cost(i, s) + 2 * row + (if (side == 1L) 0 else 1) + (if (over) 12 else 0)
        if (is.null(best) || worth < best$worth) best <- list(s = s, worth = worth)
      }
      # A panel narrower than that: as near its line as it fits.
      if (is.null(best)) for (row in seq_len(n) - 1L) {
        s <- spot(i, 1L, row)
        left <- max(0, min(s[["left"]], room$width - width[i]))
        s[c("left", "right")] <- c(left, left + width[i])
        if (!clash(s)) { best <- list(s = s); break }
      }
      placed[i, ] <- best$s
    }
    placed
  }
  # The labels as they stand in the panel being drawn (grid asks for this
  # each time it draws them).
  labels_drawn <- function(g) {
    points <- function(n, side) (if (side == "x") grid::convertWidth else grid::convertHeight)(grid::unit(n, "npc"), "bigpts", valueOnly = TRUE)
    d <- g$data
    x <- points(d$x, "x"); y <- points(d$y, "y")
    is <- function(k) d$kind == k
    font <- grid::gpar(fontsize = g$pt, col = "black")
    words <- lapply(d$label[is("mark")], grid::textGrob, gp = font)
    width <- vapply(words, function(w) grid::convertWidth(grid::grobWidth(w), "bigpts", valueOnly = TRUE), numeric(1))
    row <- g$pt * 1.25
    s <- place_labels(list(x = x[is("mark")], top = y[is("mark")]), width, list(width = points(1, "x"), row = row, dot = g$dot,
      dots = list(x = x[is("dot")], y = y[is("dot")]), curves = list(x = x[is("curve")], y = y[is("curve")])))
    unit <- function(v) grid::unit(v, "bigpts")
    grid::setChildren(g, grid::gList(if (g$part == "paper")
      grid::rectGrob(unit(s[, "left"] - 1), unit(s[, "bottom"]), unit(s[, "right"] - s[, "left"] + 2), unit(row * 0.9), just = c("left", "bottom"),
                     gp = grid::gpar(fill = "white", col = NA)) else
      grid::textGrob(d$label[is("mark")], unit(s[, "left"]), unit(s[, "bottom"] + row * 0.45), just = c("left", "centre"), gp = font, name = "line-labels")))
  }
  line_labels <- function(marks, lines, pts, o) {
    registerS3method("makeContent", "sandhill_line_labels", labels_drawn, envir = asNamespace("grid"))
    d <- rbind(data.frame(x = marks$x, y = marks$y, label = marks$label, kind = "mark"),
               data.frame(x = lines$x, y = lines$y, label = "", kind = "curve"),
               data.frame(x = pts$x, y = pts$value, label = "", kind = "dot"))
    layer <- function(part) ggplot2::layer(
      geom = ggplot2::ggproto("GeomLineLabels", ggplot2::GeomText, default_aes = utils::modifyList(ggplot2::GeomText$default_aes, list(kind = "mark")),
        draw_panel = function(data, panel_params, coord, ...) {
          data <- coord$transform(data, panel_params)
          grid::gTree(data = data[is.finite(data$x) & is.finite(data$y), , drop = FALSE], pt = data$size[1L] * ggplot2::.pt, part = part,
                      dot = dot(o) * ggplot2::.pt / 2, cl = "sandhill_line_labels")
        }),
      data = d, mapping = ggplot2::aes(x = x, y = y, label = label, kind = kind), stat = "identity", position = "identity",
      show.legend = FALSE, inherit.aes = FALSE, params = list(size = (o$text_size %||% 13) * 0.65 / ggplot2::.pt))
    list(paper = layer("paper"), words = layer("words"))
  }

  figure_curves <- function(u, per, model, s, params, all, silent, experiments) figure_xy(s, function(s, words) {
    o <- s$options %||% list()
    log_x <- models[[model]]$log_x
    nms <- names(per)
    # A series without a curve keeps its dots and its colour.
    colours <- sandhill_compare$colours_of(o, all)
    rng <- range(u$x[if (log_x) u$x > 0 else TRUE])
    grid <- if (log_x) 10^seq(log10(rng[1L]) - 0.15, log10(rng[2L]) + 0.15, length.out = 200L) else seq(rng[1L], rng[2L] * 1.03, length.out = 200L)
    lines <- do.call(rbind, lapply(nms, function(nm) data.frame(x = grid, y = models[[model]]$f(grid, per[[nm]]$curve), series = nm))) %||%
      data.frame(x = numeric(), y = numeric(), series = character())
    pts <- u
    pts$series <- factor(pts$series, levels = all)
    lines$series <- factor(lines$series, levels = all)
    over <- sandhill_compare$names_over(all, s, sandhill_compare$along_x(s, max(pts$value, lines$y), 1L, 0, 1L, 5)$left, 5)
    marks <- do.call(rbind, lapply(nms, function(nm) {
      what <- intersect(c("ic50", "half_life", "half"), shown(model))[1L]
      if (is.na(what)) return(NULL)
      r <- params[params$series == nm & params$parameter == what, ]
      p <- per[[nm]]$curve
      data.frame(x = r$estimate, y = models[[model]]$f(r$estimate, p), series = factor(nm, levels = all),
                 label = sprintf("%s %s%s", if (what == "ic50") "IC50" else if (what == "half_life") "half-life" else "half", sig2(r$estimate),
                                 per_unit(s$xy$x_unit)))
    }))
    # The dashed lines go under the curves and the dots, their labels over.
    p <- ggplot2::ggplot()
    marked <- !is.null(marks) && nrow(marks) > 0L
    if (marked) {
      named <- line_labels(marks, lines, pts, o)
      p <- p + ggplot2::geom_segment(data = marks, ggplot2::aes(x = x, xend = x, y = -Inf, yend = y, colour = series), linetype = "dashed", linewidth = 0.4) +
        named$paper
    }
    if (nrow(lines)) p <- p + ggplot2::geom_line(data = lines, ggplot2::aes(x = x, y = y, colour = series), linewidth = 0.7)
    p <- p + ggplot2::geom_point(data = pts, ggplot2::aes(x = x, y = value, fill = series), shape = 21, size = dot(o), stroke = 0.4,
                          position = ggplot2::position_jitter(width = 0, height = 0, seed = 1L)) +
      # One key for all, also where one has its dots alone: lines and dots would
      # have a key each.
      ggplot2::scale_colour_manual(values = colours, breaks = all, labels = over$labels, limits = if (length(silent)) all) +
      ggplot2::scale_fill_manual(values = colours, breaks = all, labels = over$labels)
    if (!is.null(over$guide)) p <- p + ggplot2::guides(colour = over$guide, fill = over$guide)
    if (marked) p <- p + named$words
    if (log_x) p <- p + ggplot2::scale_x_log10(labels = function(v) format(v, scientific = FALSE, drop0trailing = TRUE, trim = TRUE))
    # Why a series has no curve; the series that nls found none for say nothing.
    main <- number_word(intersect(c("ic50", "half_life", "half", "slope"), shown(model))[1L], model)
    shorter <- function(words) sub("^they", "the values", if (model == "saturating") sub("them", "the values", sub("^from .* the highest, ", "", words)) else
      sub("^(in .*) they go", "\\1 the values go", sub("^from the (lowest dose|first time) to the (highest|last) they", "the values", words)))
    whys <- vapply(silent, no_response_words, "", model = model)
    left <- vapply(split(names(silent), factor(whys, unique(whys))), join_and, "")
    untold <- if (length(silent)) paste(sprintf(" No curve and no %s%s: %s.", main, if (length(all) > 1L) paste(" for", left) else "",
      vapply(names(left), shorter, "")), collapse = "")
    cap <- if (!length(nms)) sprintf("Dots: %s at each %s.", if (identical(s$xy$repeat_is, "wells")) "every well" else plural(experiments, "experiment", "experiments"), if (log_x) "dose" else "value") else
      sprintf("Dots: %s at each %s. %s: %s.%s", if (identical(s$xy$repeat_is, "wells")) "every well" else plural(experiments, "experiment", "experiments"),
                   if (log_x) "dose" else "value", if (length(nms) > 1L) "Lines" else "Line",
                   paste(if (length(nms) > 1L) "each series' curve" else "the curve", if (identical(s$xy$repeat_is, "wells")) "through the wells' averages" else
                     if (identical(s$xy$combine, "one")) "through every value" else if (length(nms) > 1L) "from its experiments" else "from the experiments"),
                   # A line has no such point; a saturating curve, no IC50.
                   if (marked) sprintf(" Dashed: the %s%s.", number_word(intersect(c("ic50", "half_life", "half"), shown(model))[1L], model),
                                       if (model == "saturating" && any(params$guess == "highest")) ", a guess beyond the highest X" else "") else "")
    worded(p, s, words, paste0(cap, untold)) + over$theme + (if (length(all) < 2L) ggplot2::theme(legend.position = "none") else NULL)
  })

  figure_line <- function(d, l, s) figure_xy(s, function(s, words) {
    o <- s$options %||% list()
    grid <- data.frame(x = seq(min(d$x), max(d$x), length.out = 100L))
    pr <- stats::predict(l$model, newdata = grid, interval = "confidence")
    band <- data.frame(x = grid$x, fit = pr[, "fit"], low = pr[, "lwr"], high = pr[, "upr"])
    col <- sandhill_compare$colours_of(o, s$xy$series[[1L]]$name %||% "", NPG[2L])[[1L]]
    p <- ggplot2::ggplot() +
      ggplot2::geom_ribbon(data = band, ggplot2::aes(x = x, ymin = low, ymax = high), fill = col, alpha = 0.22) +
      ggplot2::geom_line(data = band, ggplot2::aes(x = x, y = fit), linewidth = 0.7) +
      ggplot2::geom_point(data = d, ggplot2::aes(x = x, y = value), shape = 21, fill = col, size = dot(o), stroke = 0.4)
    worded(p, s, words, sprintf("Dots: %s. Line: least squares. Band: the line's 95%% interval.", plural(nrow(d), s$xy$row_word %||% "row", s$xy$rows_word %||% "rows")))
  })

  figure_standard <- function(std, unk, fit, model, s, ends, at, dil, flat, unchecked, weights, blank) figure_xy(s, function(s, words) {
    o <- s$options %||% list()
    log_x <- model == "standard4"
    on <- if (log_x) std[std$x > 0, , drop = FALSE] else std
    rng <- range(on$x)
    grid <- if (log_x) 10^seq(log10(rng[1L]) - 0.2, log10(rng[2L]) + 0.2, length.out = 200L) else seq(rng[1L], rng[2L], length.out = 200L)
    curve <- data.frame(x = grid, y = models[[model]]$f(grid, fit$p))
    read <- unk[unk$status == "inside", , drop = FALSE]
    p <- ggplot2::ggplot() +
      ggplot2::geom_hline(yintercept = ends, linetype = "dashed", linewidth = 0.3, colour = "grey45") +
      ggplot2::geom_line(data = curve, ggplot2::aes(x = x, y = y), linewidth = 0.7) +
      ggplot2::geom_point(data = on, ggplot2::aes(x = x, y = value), shape = 21, fill = NPG[4L], size = dot(o), stroke = 0.4)
    # The ranges as far as the standards go.
    wide <- read[is.finite(read$low), , drop = FALSE]
    wide$from <- pmax(wide$low / dil, at[1L])
    wide$to <- pmin(wide$high / dil, at[2L])
    if (nrow(wide)) p <- p + ggplot2::geom_segment(data = wide, ggplot2::aes(x = from, xend = to, y = mean, yend = mean), linewidth = 0.5, colour = NPG[3L])
    if (nrow(read)) p <- p + ggplot2::geom_point(data = read, ggplot2::aes(x = plate, y = mean), shape = 24, fill = NPG[3L], size = dot(o), stroke = 0.4)
    if (log_x) p <- p + ggplot2::scale_x_log10(labels = function(v) format(v, scientific = FALSE, drop0trailing = TRUE, trim = TRUE))
    worded(p, s, words, paste0("Circles: standards, each well. ", if (nrow(read)) "Triangles: samples read off. ",
      if (nrow(wide)) sprintf("Lines through them: the 95%% range, where it may be more than %d%% off. ", KNOWN), "Dashed: the lowest and highest standard.", if (!is.null(weights)) paste0(" ", weights), if (!is.null(blank)) paste0(" ", blank),
      if (flat) " These standards can't tell a low amount from a high one: no sample was read off.",
      if (unchecked && nrow(read)) " With so few standards, how well the amounts are known can't be checked."))
  })

  list(run = run, fit_one = fit_one, fit_weighted = fit_weighted, fit_series = fit_series, fit_line = fit_line, no_signal = no_signal, value_se = value_se, read_back = read_back, read_error = read_error, read_cv = read_cv, surest = surest, unfitted = unfitted, no_response = no_response, goes_against = goes_against, typed_twice = typed_twice, copied = copied,
       suggest_standard = suggest_standard, models = models, compare_series = compare_series, reached = reached, named_rows = named_rows,
       place_labels = place_labels)
})


# Time to an event: Kaplan–Meier curves, the log-rank test, the median and
# the hazard ratio. The curves and their medians come from R's survival
# package (survfit), and so does Cox's hazard ratio (coxph); the log-rank
# test and Mantel–Haenszel's ratio are Sandhill's own, from the sums
# below. Checked against known answers (Freireich's 6-MP trial, survival's
# lung). Which value of the event column means it happened is always said
# by the person. One row is a person; Prism's layout (the time, then a
# column for each group holding the event's value) is read as one row a
# person. The hazard ratio is Cox's (Efron's ties), Mantel–Haenszel's in
# Change…; three groups or more are tested together, then each pair with
# Holm's. Gehan–Breslow–Wilcoxon and the test for trend are the log-rank
# test's sums with other weights or scores.
sandhill_survival <- local({
  `%||%` <- function(a, b) if (is.null(a) || length(a) == 0L) b else a
  NPG <- c("#E64B35", "#4DBBD5", "#00A087", "#3C5488", "#F39B7F", "#8491B4", "#91D1C2", "#DC0000", "#7E6148", "#B09C85")
  num <- sandhill_compare$num
  sig2 <- sandhill_compare$sig2
  pword <- sandhill_compare$pword
  check <- function(kind, level, text) data.frame(kind = kind, level = level, text = text, stringsAsFactors = FALSE)
  plural <- function(n, one, many) sprintf("%s %s", format(n, big.mark = ","), if (n == 1L) one else many)
  lower_first <- function(x) if (nchar(x %||% "") > 1L && !grepl("^[A-Z]{2}", x) && !grepl("^[A-Z][^a-z]", x))
    paste0(tolower(substr(x, 1L, 1L)), substr(x, 2L, nchar(x))) else x
  join_and <- function(x) if (length(x) <= 1L) paste(x) else paste(paste(x[-length(x)], collapse = ", "), "and", x[length(x)])
  upper_first <- function(x) paste0(toupper(substr(x, 1L, 1L)), substr(x, 2L, nchar(x)))
  named_rows <- sandhill_xy$named_rows

  need <- function() if (!requireNamespace("survival", quietly = TRUE))
    stop("Survival needs R's survival package: install the Statistics kit (on the R and Python page, or in Getting Ready).")
  # Formulas whose Surv and strata are survival's, without attaching it.
  fml <- function(rhs) stats::as.formula(paste("Surv(time, event) ~", rhs), env = new.env(parent = asNamespace("survival")))

  # The table as one row a person: the time, whether the event happened,
  # the group, and the stratum when asked. Prism's layout is the
  # time, then a column for each group holding the event's value or the
  # other; each filled cell is a person.
  read_people <- function(s) {
    t <- sandhill_compare$read_cells(s)
    sv <- s$survival
    ev <- trimws(as.character(sv$event_value %||% "1"))
    col <- function(i) if (is.null(i)) NULL else as.integer(i) + 1L
    tcol <- col(sv$time_column %||% 0L)
    ncol <- col(sv$names_column)
    names_all <- if (is.null(ncol)) paste("Row", seq_len(nrow(t))) else trimws(t[[ncol]])
    lines <- sandhill_compare$lines_of(t)
    if (identical(sv$layout, "prism")) {
      # The groups' columns: those named in the request, else every other.
      named <- unlist(sv[["groups"]])
      gcols <- if (length(named)) match(named, names(t)) else setdiff(seq_along(t), c(tcol, ncol))
      if (anyNA(gcols)) stop(sprintf("The table has no column %s.", paste(named[is.na(gcols)], collapse = ", ")))
      # A time in a row where no group has a value: a person whose event isn't said.
      marked <- Reduce(`|`, lapply(gcols, function(j) nzchar(trimws(t[[j]]))), logical(nrow(t)))
      none <- nzchar(trimws(t[[tcol]])) & !marked
      keep_row <- none | marked
      long <- do.call(rbind, lapply(gcols, function(j) {
        cells <- trimws(t[[j]])
        keep <- nzchar(cells)
        data.frame(row = names_all[keep], time_text = trimws(t[[tcol]])[keep], event_text = cells[keep],
                   group = rep(names(t)[j], sum(keep)), stratum = rep("", sum(keep)), line = which(keep), .line = lines[keep], stringsAsFactors = FALSE)
      }))
      long <- rbind(long, data.frame(row = names_all[none], time_text = trimws(t[[tcol]])[none], event_text = rep("", sum(none)),
                                     group = rep("", sum(none)), stratum = rep("", sum(none)), line = which(none), .line = lines[none], stringsAsFactors = FALSE))
    } else {
      ecol <- col(sv$event_column %||% 1L)
      gcol <- col(sv$group_column)
      scol <- col(sv$strata_column)
      keep <- keep_row <- nzchar(trimws(t[[tcol]])) | nzchar(trimws(t[[ecol]]))
      long <- data.frame(row = names_all[keep], time_text = trimws(t[[tcol]])[keep], event_text = trimws(t[[ecol]])[keep],
                         group = if (is.null(gcol)) rep("All", sum(keep)) else trimws(t[[gcol]])[keep],
                         stratum = if (is.null(scol)) rep("", sum(keep)) else trimws(t[[scol]])[keep], line = which(keep), .line = lines[keep], stringsAsFactors = FALSE)
    }
    long$time <- suppressWarnings(as.numeric(long$time_text))
    # A person is left out whole: their row, by its line and their time.
    long$.text <- long$time_text
    long <- sandhill_compare$leave_out(long, s, function(long, o) long$row == o$row, whole_row = TRUE)
    long <- sandhill_compare$read_cells_done(long)
    u <- long$used
    # What a person lacks, each said by the name of their row: the app says
    # it before it asks (survival::lacks), a script here.
    lacks <- function(bad, what, type) if (any(bad)) stop(sprintf("%s %s %s. Type %s, or leave the row%s out with a reason.",
      named_rows(long$row[bad]), if (sum(bad) == 1L) "has" else "have", what, type, if (sum(bad) == 1L) "" else "s"), call. = FALSE)
    lacks(u & !nzchar(long$time_text), "an event but no time", "the time")
    lacks(u & nzchar(long$time_text) & !is.finite(long$time), "a time that is not a number", "a number")
    lacks(u & is.finite(long$time) & long$time < 0, "a time below 0", "a time of 0 or more")
    lacks(u & !nzchar(long$event_text), "a time but no event", "the event's value")
    values <- unique(long$event_text[u])
    if (length(values) > 2L) stop(sprintf("The event column holds %s: it must hold two values, one for the event and one for none.",
                                          join_and(sprintf("“%s”", values))))
    lacks(u & !nzchar(long$group), "a time but no group", "the group")
    long$event <- long$event_text == ev
    # The rows with something in them and nobody to count.
    attr(long, "uncounted") <- names_all[!keep_row & !is.na(lines)]
    long
  }

  # The log-rank sums for k groups: each group's observed less expected
  # events, weighted at each time (1: log-rank; the number still followed:
  # Gehan–Breslow–Wilcoxon), and their hypergeometric covariance, inside
  # each stratum and added up. With weights of 1 the test of them gives what
  # survival's survdiff would, which Sandhill's own tests hold it to.
  sums <- function(time, event, group, levels, weight = "one", stratum = NULL) {
    k <- length(levels)
    U <- numeric(k); V <- matrix(0, k, k); O <- numeric(k); E <- numeric(k)
    strata <- if (is.null(stratum)) rep("", length(time)) else stratum
    for (st in unique(strata)) {
      inside <- strata == st
      ti <- time[inside]; ei <- event[inside]; gi <- match(group[inside], levels)
      for (tt in sort(unique(ti[ei]))) {
        at <- ti >= tt
        n_j <- tabulate(gi[at], k)
        n <- sum(n_j)
        died <- ti == tt & ei
        d_j <- tabulate(gi[died], k)
        d <- sum(d_j)
        w <- if (weight == "n") n else 1
        e_j <- d * n_j / n
        U <- U + w * (d_j - e_j)
        O <- O + d_j; E <- E + e_j
        if (n > 1) V <- V + w^2 * d * (n - d) / (n - 1) * (diag(n_j / n, k) - outer(n_j, n_j) / n^2)
      }
    }
    list(U = U, V = V, O = O, E = E)
  }
  chi_of <- function(sm) {
    k <- length(sm$U)
    if (k < 2L) return(c(statistic = NA_real_, df = NA_real_, p = NA_real_))
    keep <- seq_len(k - 1L)
    said <- NULL
    stat <- tryCatch(drop(t(sm$U[keep]) %*% solve(sm$V[keep, keep, drop = FALSE], sm$U[keep])), error = function(e) {
      said <<- conditionMessage(e)
      NA_real_
    })
    structure(c(statistic = stat, df = k - 1, p = stats::pchisq(stat, k - 1, lower.tail = FALSE)), said = said)
  }
  # The log-rank test for trend: the groups' scores (1, 2, 3… in their
  # order) times the log-rank sums, on 1 degree of freedom.
  trend_of <- function(sm, scores) {
    u <- sum(scores * sm$U)
    v <- drop(t(scores) %*% sm$V %*% scores)
    stat <- u^2 / v
    c(statistic = stat, df = 1, p = stats::pchisq(stat, 1, lower.tail = FALSE), direction = sign(u))
  }

  # One group's curve: survfit's steps with log intervals, as R prints.
  curve_of <- function(time, event) {
    f <- survival::survfit(survival::Surv(time, event) ~ 1, conf.type = "log")
    q <- summary(f)$table
    list(steps = data.frame(time = f$time, n_risk = f$n.risk, n_event = f$n.event, n_censor = f$n.censor, surv = f$surv,
                            low = f$lower, high = f$upper),
         median = unname(q[["median"]]), low = unname(q[["0.95LCL"]]), high = unname(q[["0.95UCL"]]))
  }
  at_risk <- function(time, at) vapply(at, function(a) sum(time >= a), numeric(1))
  surv_at <- function(steps, t) { i <- which(steps$time <= t); if (length(i)) steps$surv[max(i)] else 1 }

  # The hazard ratio of `of` against `against`: Cox's model (Efron's ties)
  # or Mantel–Haenszel's, exp((O - E) / V), as Prism shows it.
  # Inside each stratum when `by`: Cox's model with strata(), and
  # Mantel–Haenszel's on the stratified sums.
  hazard <- function(d, of, against, method = "cox", by = FALSE) {
    d <- d[d$group %in% c(of, against), , drop = FALSE]
    if (identical(method, "mantel_haenszel")) {
      sm <- sums(d$time, d$event, d$group, c(of, against), stratum = if (by) d$stratum else NULL)
      l <- (sm$O[1L] - sm$E[1L]) / sm$V[1L, 1L]
      z <- stats::qnorm(0.975) / sqrt(sm$V[1L, 1L])
      return(c(estimate = exp(l), low = exp(l - z), high = exp(l + z), p = NA_real_))
    }
    d$group <- factor(d$group, levels = c(against, of))
    # Without an answer there is no ratio, and what R said goes with it.
    said <- ""
    stopped <- function(e) { said <<- conditionMessage(e); NULL }
    m <- tryCatch(survival::coxph(fml(if (by) "group + strata(stratum)" else "group"), data = d, ties = "efron"),
                  error = stopped, warning = stopped)
    if (is.null(m)) return(structure(c(estimate = NA_real_, low = NA_real_, high = NA_real_, p = NA_real_), said = said))
    ci <- summary(m)$conf.int
    co <- summary(m)$coefficients
    c(estimate = ci[1L, "exp(coef)"], low = ci[1L, "lower .95"], high = ci[1L, "upper .95"], p = co[1L, "Pr(>|z|)"])
  }

  # In matched pairs (each stratum one person of each of two groups): how
  # many pairs had `of`'s person have the event first while the other was
  # still followed, and how many `against`'s. Cox's model by pair is their
  # ratio when no times tie.
  first_in_pair <- function(d, of, against) {
    n <- c(of = 0L, against = 0L)
    for (st in unique(d$stratum)) {
      u <- d[d$stratum == st, , drop = FALSE]
      a <- u[u$group == of, , drop = FALSE]; b <- u[u$group == against, , drop = FALSE]
      if (nrow(a) != 1L || nrow(b) != 1L) next
      if (a$event && (a$time < b$time || (a$time == b$time && !b$event))) n[["of"]] <- n[["of"]] + 1L
      else if (b$event && (b$time < a$time || (b$time == a$time && !a$event))) n[["against"]] <- n[["against"]] + 1L
    }
    n
  }
  # Every stratum one person of each of two groups: matched pairs.
  in_pairs <- function(d, groups) length(groups) == 2L && all(vapply(split(d$group, d$stratum), function(g)
    length(g) == 2L && setequal(g, groups), logical(1)))

  test_words <- c(logrank = "Log-rank", gehan = "Gehan–Breslow–Wilcoxon", stratified = "Log-rank, stratified", trend = "Log-rank for trend")

  run <- function(s) {
    need()
    sv <- s$survival
    long <- read_people(s)
    uncounted <- attr(long, "uncounted")
    used <- long[long$used, , drop = FALSE]
    groups <- unlist(sv[["groups"]]) %||% unique(used$group)
    groups <- groups[groups %in% used$group]
    k <- length(groups)
    test <- sv[["test"]] %||% "logrank"
    if (k < 3L && test == "trend") test <- "logrank"
    if (test == "stratified" && is.null(sv$strata_column)) test <- "logrank"
    method <- sv$hazard %||% "cox"
    time_unit <- sv$time_unit %||% ""
    tu <- if (nzchar(time_unit)) paste0(" ", time_unit) else ""
    # What happened and what a tick is, each a verb phrase: "relapsed",
    # "had not yet relapsed" (or "were still in remission").
    happened <- sv$event_word %||% "had the event"
    without <- sv$without_word %||% if (identical(happened, "had the event")) "had not had the event" else paste("had not yet", happened)
    # The same after how many it is said of: "1 person was still alive".
    still <- function(n) if (n == 1L) sub("^were ", "was ", without) else without
    person <- sv$person_word %||% "person"
    people <- sv$people_word %||% "people"
    events_word <- sv$events_word %||% "events"
    on_words <- isTRUE(sv$on_words)
    # A group named by a number alone ("1", "2") is said with its column's
    # name, else as a group: "Sex 1", "Group 1".
    group_word <- if (nzchar(sv$group_name %||% "")) sv$group_name else "Group"
    named <- function(g) if (grepl("^[0-9.]+$", g)) paste(group_word, g) else g
    who <- function(g, first = TRUE) if (on_words) paste(if (first) "People on" else "those on", lower_first(named(g))) else named(g)
    where <- function(g) paste(if (on_words) "on" else "in", lower_first(named(g)))
    versions <- c(R = as.character(getRversion()), survival = as.character(utils::packageVersion("survival")))
    if (requireNamespace("ggplot2", quietly = TRUE)) versions <- c(versions, ggplot2 = as.character(utils::packageVersion("ggplot2")))
    if (!is.null(s$sandhill)) versions <- c(versions, Sandhill = s$sandhill)
    out <- list(can_test = TRUE, why = "", comparisons = data.frame(), groups = data.frame(), spread = NULL,
                left_out_blocks = data.frame(), left_out = long[!long$used, c("row", "group", "reason")],
                versions = as.list(versions), figures = list())
    fail <- function(why) { out$can_test <- FALSE; out$why <- why; out$sentence <- why; out$checks <- check("survival", "warn", why)
                            out$methods <- ""; out$test <- ""; out$overall <- ""; out$survival <- list(groups = data.frame()); out }
    if (!nrow(used)) return(fail("The table has no rows with a time and an event."))
    if (!any(used$event)) return(fail(sprintf("No row says the event happened (“%s”): check which value means it.", sv$event_value %||% "1")))

    # Each group's curve, its median and its numbers still followed.
    curves <- lapply(groups, function(g) { u <- used[used$group == g, ]; curve_of(u$time, u$event) })
    names(curves) <- groups
    tab <- do.call(rbind, lapply(groups, function(g) {
      u <- used[used$group == g, ]
      cv <- curves[[g]]
      data.frame(group = g, n = nrow(u), events = sum(u$event), censored = sum(!u$event), median = cv$median, low = cv$low,
                 high = cv$high, last = max(u$time), stringsAsFactors = FALSE)
    }))
    breaks <- pretty(c(0, max(used$time)), n = 5L)
    breaks <- breaks[breaks <= max(used$time)]
    risk <- do.call(rbind, lapply(groups, function(g) data.frame(group = g, at = breaks, n = at_risk(used$time[used$group == g], breaks))))
    checks <- rbind(check("", "", "")[0L, ], sandhill_compare$copies_of_people(used, groups, person, named))
    # As the app's page says them (words::uncounted, words::at_zero).
    if (length(uncounted)) checks <- rbind(checks, check("uncounted", "warn", sprintf("%s %s no time and %s: not counted.", named_rows(uncounted),
      if (length(uncounted) == 1L) "has" else "have", if (identical(sv$layout, "prism")) "no 1 or 0" else paste("nothing under", sv$event_name %||% "the event"))))
    if (any(used$time == 0)) checks <- rbind(checks, check("zero", "ok", sprintf(paste(
      "A time of 0 counts (%s): an event then lowers the curve at its start, and a person last seen then is followed no further.",
      "Leave out any whose 0 stands for a time that is not known."), named_rows(used$row[used$time == 0]))))
    total_events <- sum(tab$events)

    # The tests: across the groups, then each pair (Holm's), and the hazard
    # ratio of each pair said so that it is 1 or more.
    strat <- if (test == "stratified") used$stratum else NULL
    overall <- NULL; pairs <- data.frame(); no_ratio <- list()
    test_name <- c(logrank = "log-rank", gehan = "Gehan–Breslow–Wilcoxon", stratified = "stratified log-rank", trend = "log-rank trend")[[test]]
    # A log-rank test with nothing to compare.
    tested <- function(x) if (is.finite(x[["p"]])) x else sandhill_stats$no_answer(paste(
      sprintf("The %s test can't be worked out for these times.", test_name),
      sprintf("Each time someone %s, everyone still followed did, or only one group was still followed, so there is nothing to compare.", happened),
      sandhill_stats$NOTHING, "Look whether the times are those of the event, and not the same for everyone."),
      attr(x, "said") %||% sprintf("p-value = %s", format(x[["p"]])))
    if (k >= 2L) {
      sm <- sums(used$time, used$event, used$group, groups, weight = if (test == "gehan") "n" else "one", stratum = strat)
      overall <- tested(if (test == "trend") trend_of(sm, seq_len(k)) else chi_of(sm))
      combos <- utils::combn(k, 2L)
      if (k == 2L || !identical(sv$three, "all")) pairs <- do.call(rbind, lapply(seq_len(ncol(combos)), function(j) {
        a <- groups[combos[1L, j]]; b <- groups[combos[2L, j]]
        u <- used[used$group %in% c(a, b), , drop = FALSE]
        st <- if (test == "stratified") u$stratum else NULL
        pt <- if (k == 2L) overall else chi_of(sums(u$time, u$event, u$group, c(a, b), weight = if (test == "gehan") "n" else "one", stratum = st))
        by <- test == "stratified"
        h <- hazard(u, b, a, "cox", by)
        if (is.finite(h[["estimate"]]) && h[["estimate"]] < 1) { tmp <- a; a <- b; b <- tmp }
        hr <- hazard(u, b, a, method, by)
        cox <- if (identical(method, "cox")) hr else hazard(u, b, a, "cox", by)
        if (!is.finite(hr[["estimate"]])) {
          # Said only of a ratio that would be shown; Mantel-Haenszel's is
          # offered where it can be worked out.
          none <- c(a, b)[vapply(c(a, b), function(g) !any(u$event[u$group == g]), logical(1))]
          other <- if (identical(method, "cox")) hazard(u, b, a, "mantel_haenszel", by)
          why <- if (length(none) == 2L) sprintf("no one %s or %s %s", where(a), where(b), happened) else
            if (!identical(method, "cox")) "these times leave nothing to compare" else
              if (length(none)) sprintf("no one %s %s, and Cox's model needs %s in both", where(none), happened, events_word) else
                "Cox's model could not be fitted to these times"
          no_ratio[[length(no_ratio) + 1L]] <<- list(r = attr(hr, "said") %||% "", why = why, pair = paste(named(b), "against", named(a)), text = paste0(
            sprintf("%s and %s have no hazard ratio: %s", named(a), named(b), why),
            sprintf(". The %s test does not need it", test_name),
            if (!is.null(other) && all(is.finite(other[c("estimate", "low", "high")]))) "; Mantel–Haenszel's ratio, in Change…, can be worked out here." else "."))
        }
        data.frame(group = b, against = a, statistic = pt[["statistic"]], p = pt[["p"]], hazard_ratio = hr[["estimate"]],
                   low = hr[["low"]], high = hr[["high"]], cox = cox[["estimate"]], stringsAsFactors = FALSE)
      }))
      if (nrow(pairs)) pairs$p_adjusted <- if (nrow(pairs) > 1L) stats::p.adjust(pairs$p, "holm") else pairs$p
    }

    # Checks, warnings first.
    for (one in no_ratio) checks <- rbind(checks, check("hazard", "warn", one$text))
    if (length(no_ratio)) out$r_words <- paste(unique(vapply(no_ratio, `[[`, "", "r")), collapse = "; ")
    rated <- k < 2L || (nrow(pairs) && any(is.finite(pairs$hazard_ratio)))
    if (total_events < 10L) checks <- rbind(checks, check("events", "warn", sprintf(
      "Only %s in all: %s rough with fewer than 10 events. Say the curves and the medians, and follow more %s.",
      plural(total_events, "event", events_word), if (rated) "the test and the hazard ratio are" else "the test is", people)))
    crossing <- NULL
    if (k >= 2L) for (j in seq_len(ncol(combos <- utils::combn(k, 2L)))) {
      a <- groups[combos[1L, j]]; b <- groups[combos[2L, j]]
      ta <- used$time[used$group == a]; tb <- used$time[used$group == b]
      ts <- sort(unique(c(curves[[a]]$steps$time, curves[[b]]$steps$time)))
      # Only where each group still follows at least a tenth of its people
      # (and 3): the tail is too unsure to call a crossing (proposal).
      ts <- ts[at_risk(ta, ts) >= max(3, 0.1 * length(ta)) & at_risk(tb, ts) >= max(3, 0.1 * length(tb))]
      if (!length(ts)) next
      diff <- vapply(ts, function(t) surv_at(curves[[a]]$steps, t) - surv_at(curves[[b]]$steps, t), numeric(1))
      if (max(diff) >= 0.05 && min(diff) <= -0.05) {
        at <- ts[which(diff[-1L] * diff[-length(diff)] < 0)[1L] + 1L] %||% ts[1L]
        crossing <- c(crossing, sprintf("%s and %s cross near %s%s", named(a), named(b), num(at), tu))
      }
    }
    if (length(crossing)) checks <- rbind(checks, check("cross", "warn", sprintf(
      "The curves cross (%s): one hazard ratio does not describe them, and the log-rank test can miss a difference that turns round. Say the medians; Gehan–Breslow–Wilcoxon in Change… weighs the early part more.",
      join_and(crossing))))
    if (k >= 2L) checks <- rbind(checks, check("events", "ok", sprintf("%s, %s: %s.", plural(total_events, sub("s$", "", events_word), events_word),
      join_and(sprintf("%d %s", tab$events, vapply(tab$group, where, ""))),
      if (total_events >= 10L) sprintf("enough for the test%s (a warning under 10 in all)", if (rated) " and the hazard ratio" else "") else "too few for a sure answer")))
    else checks <- rbind(checks, check("events", "ok", sprintf("%s of %s.", plural(total_events, sub("s$", "", events_word), events_word),
      plural(nrow(used), person, people))))
    for (i in seq_len(nrow(tab))) if (tab$censored[i] > 0L) checks <- rbind(checks, check("ticks", "ok", sprintf(
      "%s%s %s when last seen (%s until then.", plural(tab$censored[i], person, people),
      if (k > 1L) paste0(" ", where(tab$group[i])) else "", still(tab$censored[i]),
      if (tab$censored[i] == 1L) "the tick): they count" else "the ticks): each counts")))
    if (k >= 2L && !length(crossing)) checks <- rbind(checks, check("cross", "ok",
      if (length(no_ratio)) "No two curves cross." else
        if (k == 2L) "The curves do not cross, so one hazard ratio describes them." else "No two curves cross, so a hazard ratio describes each pair."))
    for (i in seq_len(nrow(tab))) {
      if (!is.finite(tab$median[i])) checks <- rbind(checks, check("median", "ok", sprintf(
        "%s has no median: %s %s in the %s%s followed.", if (k > 1L) named(tab$group[i]) else "The curve", if (tab$events[i]) "fewer than half" else "no one",
        happened, num(tab$last[i]), tu)))
      else if (!is.finite(tab$high[i])) checks <- rbind(checks, check("median", "ok", sprintf(
        "%s median has no upper limit: the top of its curve's 95%% interval stays above half through the %s%s followed.",
        if (k > 1L) paste0(named(tab$group[i]), "’s") else "The", num(tab$last[i]), tu)))
    }
    paired <- test == "stratified" && in_pairs(used, groups)
    strata_name <- sv$strata_name %||% "the stratum column"
    if (paired) {
      n_pairs <- length(unique(used$stratum))
      checks <- rbind(checks, check("strata", "ok", sprintf("%s, each with one %s %s and one %s (%s): compared inside each pair.",
        plural(n_pairs, "pair", "pairs"), person, where(groups[1L]), where(groups[2L]), strata_name)))
      pr <- pairs[1L, ]
      plain <- chi_of(sums(used$time, used$event, used$group, groups))
      ph <- hazard(used, pr$group, pr$against, method)
      checks <- rbind(checks, check("strata", "ok", sprintf(
        "Not counting the pairs, the log-rank test gives %s (%s) and the hazard ratio %s (%s to %s). The %s were matched in pairs, so the answer by pair is the one to report.",
        num(plain[["statistic"]]), pword(plain[["p"]]), sig2(ph[["estimate"]]), sig2(ph[["low"]]), sig2(ph[["high"]]), people)))
      fpr <- first_in_pair(used, pr$group, pr$against)
      silent <- n_pairs - sum(fpr)
      checks <- rbind(checks, check("strata", "ok", if (silent == 0L) sprintf(
        "Every pair says which %s first: in each, one %s while the other was still followed (%d %s, %d %s).",
        happened, happened, fpr[["of"]], where(pr$group), fpr[["against"]], where(pr$against)) else sprintf(
        "%s %s nothing about which %s first: one was last seen before the other %s.",
        plural(silent, "pair", "pairs"), if (silent == 1L) "says" else "say", happened, happened)))
    } else if (test == "stratified") checks <- rbind(checks, check("strata", "ok", sprintf("Compared inside each of %s (%s).",
      plural(length(unique(used$stratum)), "stratum", "strata"), strata_name)))
    else checks <- rbind(checks, check("people", "ok", sprintf("Each %s is one row%s.", person, if (k > 1L) " and one group: the groups share no one" else "")))

    # The tail: where the group followed longest has 5 or fewer left.
    longest <- tab$group[which.max(tab$last)]
    lt <- used$time[used$group == longest]
    tail_at <- breaks[at_risk(lt, breaks) <= 5 & breaks > 0]
    tail <- if (length(tail_at)) list(group = longest, at = tail_at[1L], n = at_risk(lt, tail_at[1L])) else NULL

    # The sentence. A group's own part: how many had the event by when the
    # last of them was followed, and the curve's median. With people last
    # seen early the curve comes to half before half of them had it, so the
    # median is never said as half of the group.
    by_last <- function(r) paste0(happened, if (nzchar(tu)) " by " else " by time ", num(r$last), tu)
    so_far <- function(r) paste(if (r$events || r$n == 1L) sprintf("%d of %d", r$events, r$n) else sprintf("none of the %d", r$n), by_last(r))
    each_group <- function(gs) paste(vapply(gs, function(g) {
      r <- tab[tab$group == g, ]
      paste0(where(g), ", ", so_far(r), if (is.finite(r$median)) sprintf(" (median %s%s)", num(r$median), tu) else if (r$events) ", fewer than half")
    }, ""), collapse = "; ")
    test_w <- c(logrank = "log-rank", gehan = "Gehan–Breslow–Wilcoxon", stratified = sprintf("log-rank stratified by %s", lower_first(sv$strata_name %||% "stratum")),
                trend = "log-rank for trend")[[test]]
    sentence <- if (k == 1L) {
      r <- tab[1L, ]
      paste0(sprintf("%d of %s %s", r$events, plural(r$n, person, people), by_last(r)),
             if (is.finite(r$median)) sprintf(": median %s%s (95%% interval %s to %s).", num(r$median), tu, num(r$low), if (is.finite(r$high)) num(r$high) else "not reached") else
               ", fewer than half, so there is no median.")
    } else if (k == 2L) {
      pr <- pairs[1L, ]
      if (paired && is.finite(pr$hazard_ratio)) {
        # Matched pairs: said inside each pair, with how many pairs
        # each way, which is what the ratio counts.
        fpr <- first_in_pair(used, pr$group, pr$against)
        sprintf("Inside each pair, the %s %s %s %s times as fast as the one %s (hazard ratio %s, 95%% interval %s to %s; %s, %s): in %d of the %d pairs the %s %s %s first, in %d the one %s.",
          person, where(pr$group), happened, sig2(pr$hazard_ratio), where(pr$against), sig2(pr$hazard_ratio), sig2(pr$low), sig2(pr$high), test_w,
          pword(pr$p), fpr[["of"]], length(unique(used$stratum)), person, where(pr$group), happened, fpr[["against"]], where(pr$against))
      } else {
        hr_txt <- if (is.finite(pr$hazard_ratio)) sprintf("%s %s %s times as fast as %s (hazard ratio %s, 95%% interval %s to %s; %s %s)",
          who(pr$group), happened, sig2(pr$hazard_ratio), who(pr$against, FALSE), sig2(pr$hazard_ratio), sig2(pr$low), sig2(pr$high), test_w, pword(pr$p))
          else sprintf("%s and %s compared by the %s test, %s", named(pr$group), named(pr$against), test_w, pword(pr$p))
        sprintf("%s. %s.", hr_txt, upper_first(each_group(c(pr$group, pr$against))))
      }
    } else {
      # The trend's sign: more events than expected in the later groups
      # means survival falls along the order.
      across <- if (test == "trend") sprintf("%s along the %d groups in their order (%s, chi-square %s, 1 df, %s)",
        if (overall[["p"]] >= 0.05) "Survival shows no clear trend" else if (overall[["direction"]] > 0) "Survival falls" else "Survival rises",
        k, test_w, num(overall[["statistic"]]), pword(overall[["p"]]))
        else sprintf("%s (%s across them, chi-square %s, %d df, %s)", if (overall[["p"]] < 0.05) sprintf("The %d groups differ", k) else
          sprintf("The %d groups cannot be told apart", k), test_w, num(overall[["statistic"]]), k - 1L, pword(overall[["p"]]))
      differ <- if (nrow(pairs)) pairs[pairs$p_adjusted < 0.05, , drop = FALSE] else pairs
      tail_s <- if (!nrow(pairs)) "" else if (!nrow(differ)) " No pair differs after Holm’s." else if (nrow(differ) == 1L)
        sprintf(" Of the pairs, only %s against %s differs (%s%s after Holm’s).", named(differ$group), named(differ$against),
                if (is.finite(differ$hazard_ratio)) sprintf("hazard ratio %s, ", sig2(differ$hazard_ratio)) else "", pword(differ$p_adjusted)) else
        sprintf(" %d of the %d pairs differ after Holm’s: %s.", nrow(differ), nrow(pairs),
                join_and(sprintf("%s against %s (%s)", vapply(differ$group, named, ""), vapply(differ$against, named, ""), pword(differ$p_adjusted))))
      paste0(across, ".", tail_s)
    }

    out$test <- test_words[[test]]
    out$sentence <- sentence
    out$overall <- if (k >= 3L) sprintf("Among the %d groups: chi-square (%s) = %s, %s.", k, if (test == "trend") "1" else k - 1L,
                                         num(overall[["statistic"]]), pword(overall[["p"]])) else ""
    out$checks <- checks[order(checks$level != "warn"), , drop = FALSE]
    out$survival <- list(groups = tab, pairs = pairs, at_risk = risk, test = test, hazard = method,
                         statistic = if (!is.null(overall)) overall[["statistic"]] else NA_real_,
                         df = if (!is.null(overall)) overall[["df"]] else NA_real_, p = if (!is.null(overall)) overall[["p"]] else NA_real_,
                         tail = tail, crossing = I(crossing %||% character()))
    hz <- if (identical(method, "cox")) "a Cox proportional hazards model (coxph, Efron's method for ties)" else
      "the Mantel–Haenszel method, exp((O − E) / V)"
    if (test == "stratified") hz <- sprintf("%s, stratified by %s", hz, lower_first(sv$strata_name %||% "stratum"))
    out$methods <- paste0(
      sprintf("%s %s followed for %s to %s%s (%s). ", upper_first(plural(nrow(used), person, people)), if (nrow(used) == 1L) "was" else "were", num(min(used$time)), num(max(used$time)), tu,
              plural(total_events, sub("s$", "", events_word), events_word)),
      "Survival was estimated by the Kaplan–Meier method, with 95% intervals on the log scale and medians read from the curves",
      if (k == 1L) "." else sprintf(", and compared %s by the %s test%s.",
        if (k > 2L) "across the groups" else "between the groups", test_w,
        if (k > 2L && nrow(pairs)) ", then between each pair with Holm's adjustment" else ""),
      if (k > 1L && rated) sprintf(" Hazard ratios with 95%% intervals came from %s%s.", hz, if (length(no_ratio))
        sprintf(", except for %s, which %s none", join_and(vapply(no_ratio, `[[`, "", "pair")), if (length(no_ratio) == 1L) "has" else "have") else "") else
        if (length(no_ratio)) sprintf(" No hazard ratio is given: %s.", paste(unique(vapply(no_ratio, `[[`, "", "why")), collapse = "; ")),
      sub("^(.)", " \\1", sandhill_compare$left_out_words(long, none = "", one = person, many = people)),
      # Cox's model by name only where the result holds a ratio of it, and
      # what Sandhill worked out itself as Sandhill's.
      sprintf(" Analysed with R's survival package (survfit%s)%s. ", if (nrow(pairs) && any(is.finite(pairs$cox))) ", coxph" else "",
              if (k == 1L) "" else sprintf("; the %s %s worked out by Sandhill's own R code",
                paste(c(paste(test_name, "test"), if (rated && !identical(method, "cox")) "and the Mantel–Haenszel hazard ratios"), collapse = " "),
                if (rated && !identical(method, "cox")) "were" else "was")),
      paste(sprintf("%s %s", names(versions), versions), collapse = "; "), ".")
    if (!is.null(s$output)) {
      dir.create(s$output, recursive = TRUE, showWarnings = FALSE)
      utils::write.table(long[, c("row", "time", "event", "group", "used", "reason")], file.path(s$output, "values.tsv"), sep = "\t",
                         row.names = FALSE, quote = FALSE)
      utils::write.table(tab, file.path(s$output, "groups.tsv"), sep = "\t", row.names = FALSE, quote = FALSE, na = "")
      if (nrow(pairs)) utils::write.table(pairs, file.path(s$output, "comparisons.tsv"), sep = "\t", row.names = FALSE, quote = FALSE, na = "")
    }
    if (!is.null(s$figure) && requireNamespace("ggplot2", quietly = TRUE)) {
      p <- sandhill_font$lettered(function() figure_curves(curves, used, groups, risk, s))
      sandhill_compare$draw(p, s$figure)
      out$drawn <- sandhill_compare$as_drawn(p)
      out$figures <- list(list(file = s$figure$relative %||% s$figure$file,
                               label = s$figure$label %||% if (k > 1L) paste(sv$event_name %||% "Survival", "by", lower_first(sv$group_name %||% "group")) else
                                 (sv$event_name %||% "Survival")))
    }
    out
  }

  # The least height, in inches, at which the figure's words are clear of
  # one another at `pt` points: the numbers of the curves' axis over one
  # another, and its `name` beside them, over the middle of the curves and
  # under the panel's letter (8 points, in the figure's corner): `least`, and
  # what the name alone needs, `named`.
  least_high <- function(both, name, pt) {
    panels <- range(both$layout$t[grepl("^panel", both$layout$name)])
    all <- seq_along(both$heights)
    high <- sandhill_compare$measured(vapply(all, function(i)
      if (i == panels[1L]) 0 else grid::convertHeight(both$heights[i], "bigpts", valueOnly = TRUE), numeric(1)))
    over <- sum(high[all < panels[1L]])
    under <- sum(high[all > panels[1L] & all < panels[2L]])
    # The height for a name that leaves the letter and the rows' title so much.
    clear <- function(letter, title) sum(high) + sandhill_compare$widths_of(name, pt) - 2 * min(over - letter, under - title)
    c(least = max(sum(high) + 6.6 * pt, clear(2.5 * 8, 1.5 * pt)), named = clear(14, 1.3 * pt)) / 72
  }

  # How the curves' axis and its name are written in `both`, the figure drawn
  # `high` inches high with `size` points of text, so that curves that are low
  # leave them whole: the name, `whole`, stays on one line beside the middle
  # of the curves (`up`, 0.5) where that is clear of the other words, else it
  # stands on up to three (`label`), beside the curves alone or from their top
  # down past the time axis (1), a little smaller (`size`) before it takes the
  # third. `numbers`: those that the axis writes; it keeps each of its ticks.
  # `was`: how they are in `both`, none for a first look. A name never gets
  # fewer lines or larger again, nor the axis more numbers: that would move the
  # other words too, and take the room away that it was given for.
  beside_curves <- function(both, whole, wide, high, size, small, was) {
    at <- both$layout
    panels <- range(at$t[grepl("^panel", at$name)])
    titles <- at$t[at$name == "title" & at$t > panels[1L]]
    # In points; the curves, at `free`, take what the others leave of `all`.
    taken <- function(sizes, to, free = 0L, all = 0) {
      got <- sandhill_compare$measured(vapply(seq_along(sizes), function(i) if (i == free) 0 else to(sizes[i], "bigpts", valueOnly = TRUE), 1))
      if (free > 0L) got[free] <- all - sum(got)
      got
    }
    tall <- taken(both$heights, grid::convertHeight, panels[1L], high * 72)
    across <- taken(both$widths, grid::convertWidth, at$l[grepl("^panel", at$name)][1L], wide * 72)
    curves <- tall[panels[1L]]
    # Nothing helps where the other words leave the curves no height at all.
    if (curves < small / 2) return(was %||% list(label = whole, lines = 1L, up = 0.5, size = size, numbers = c(0, 25, 50, 75, 100)))
    rows <- seq_along(tall)
    under <- sum(tall[rows > panels[1L] & rows < min(titles, panels[2L])])
    over <- sandhill_compare$measured(sandhill_compare$over_panel(both, across, tall))
    apart <- curves / 1.02 / 4
    numbers <- if (apart >= 0.85 * small) c(0, 25, 50, 75, 100) else if (2 * apart >= 0.85 * small) c(0, 50, 100) else c(0, 100)
    if (length(was$numbers) %in% seq_along(numbers)) numbers <- was$numbers
    least <- was$lines %||% 1L
    way <- list(label = whole, lines = 1L, up = 0.5, size = size, numbers = numbers)
    if (least == 1L && sandhill_compare$widths_of(whole, size) <= curves + 2 * min(over, under)) return(way)
    below <- curves + under
    fits <- function(label, lines, up, part) {
      if (part > 0.4 && part * size > (was$size %||% size) + 0.01) return(NULL)
      parts <- strsplit(label, "\n", fixed = TRUE)[[1L]]
      if (length(parts) %in% lines && max(sandhill_compare$widths_of(parts, part * size)) <= (if (up == 1) below else curves))
        utils::modifyList(way, list(label = label, lines = length(parts), up = up, size = part * size))
    }
    for (most in max(2L, least):3) for (part in seq(1, if (most == 2L) 0.85 else 0.4, -0.05)) for (lines in least:most) for (up in c(0.5, 1))
      # As even as they get: "Still in" over "remission (%)", never "(%)" alone.
      for (each in seq(0.5, 1, 0.05) * (if (up == 1) below else curves)) {
        found <- fits(sandhill_compare$folded(whole, each, part * size), lines, up, part)
        if (!is.null(found)) return(found)
      }
    # A name of many words: as many lines as it takes.
    fits(sandhill_compare$folded(whole, below, 0.4 * size), 1:99, 1, 0.4) %||% way
  }

  # What the time axis shows beyond its two ends, of its length.
  beyond <- c(0.02, 0.03)

  # The rows of numbers under the axis, so that each number is whole and
  # clear of the others and of its row's name: the
  # figure gives the room, and no number is smaller, shortened or left out
  # for it. The names stand before their rows; where the columns would then
  # be closer than their numbers or the axis's own are wide, each stands
  # over its row; and where that is not enough, every second column (or
  # third...) stands a line lower, with its time.
  # In points: `left`, what stands before the panel; `gap`, between a name
  # and the panel; `right`, the margin after it; `high`, a row; `least`, the
  # least that it takes; `at` and `name_at`, how far over the row's middle
  # each of its `lines` and its name are; `time_high`, what the times' other
  # lines take. `axis_wide`: what the other lines of the curves' axis's name do.
  rows_under <- function(groups, risk, breaks, limits, row_high, s, axis_wide = 0) {
    base <- s$options$text_size %||% 13
    small <- sandhill_compare$small_text(s)
    number <- s$figure$one_size %||% (0.7 * base)
    named <- s$figure$one_size %||% (0.8 * small)
    whole <- (s$figure$width %||% 5) * 72
    numbers <- sandhill_compare$widths_of(risk$label, number)
    numbers <- vapply(breaks, function(b) max(numbers[risk$at == b]), 1)
    # A column is as wide as its widest number, or its time on the axis.
    wide <- pmax(numbers, sandhill_compare$widths_of(format(breaks, scientific = FALSE, trim = TRUE), small))
    n <- length(breaks)
    span <- diff(limits) * (1 + sum(beyond))
    # Over the ends of the panel, `panel` points wide.
    before <- function(panel) numbers[1L] / 2 - beyond[1L] / (1 + sum(beyond)) * panel
    after <- function(panel) wide[n] / 2 - (limits[2L] * (1 + beyond[2L]) - breaks[n]) / span * panel
    axis <- sandhill_compare$along_x(s, 100, 1L, 0, 1L, 5)$left + axis_wide
    names_wide <- max(sandhill_compare$widths_of(groups, named)) + base / 2 + axis_wide
    place <- function(beside) {
      gap <- 6
      right <- base / 2
      left <- axis
      for (i in 1:3) {
        if (beside) left <- max(axis, names_wide + gap)
        panel <- whole - left - right
        if (beside) gap <- max(6, before(panel) + 0.4 * number)
        right <- max(base / 2, after(panel) + 2)
      }
      list(beside = beside, left = left, gap = gap, right = right, panel = panel)
    }
    clear <- function(p, lines) p$panel > 0 && all(vapply(seq_len(lines), function(l) {
      i <- seq(l, n, by = lines)
      if (l > n || length(i) < 2L) return(TRUE)
      a <- i[-length(i)]; b <- i[-1L]
      all((wide[a] + wide[b]) / 2 + 0.35 * small <= (breaks[b] - breaks[a]) / span * p$panel)
    }, NA))
    ways <- list(place(TRUE), place(FALSE))
    for (lines in seq_len(max(n, 1L))) {
      at <- Find(function(p) clear(p, lines), ways)
      if (!is.null(at)) break
    }
    if (is.null(at)) at <- ways[[2L]]
    line <- 1.15 * number
    at$lines <- lines
    at$time_high <- (lines - 1) * 1.1 * small
    if (at$beside) {
      at$least <- max(1.1 * named, (lines - 1) * line + 0.9 * number)
      at$high <- max(row_high, at$least)
      at$at <- ((lines + 1) / 2 - seq_len(lines)) * line
    } else {
      # A word longer than the room is never broken: the names are smaller.
      room <- whole - at$left - base / 2
      at$names <- sandhill_compare$folded(groups, room, named)
      at$name_size <- named * min(1, room / max(sandhill_compare$widths_of(at$names, named)))
      name <- max(1L, lengths(strsplit(at$names, "\n", fixed = TRUE))) * 1.15 * named
      gap <- 0.5 * named
      at$least <- at$high <- name + lines * line + gap
      at$name_at <- at$high / 2 - gap - name / 2
      at$at <- at$high / 2 - gap - name - (seq_len(lines) - 0.5) * line
    }
    at
  }

  # The figure: a stepped line for each group, a tick for each person last
  # seen without the event, and the numbers still followed under the axis.
  # `axis`: beside_curves's, once a figure drawn without it was too low.
  figure_curves <- function(curves, used, groups, risk, s) sandhill_compare$whole_words(s, function(s) curves_once(curves, used, groups, risk, s))
  curves_once <- function(curves, used, groups, risk, s, axis = NULL, tries = 5L) {
    asked <- s
    o <- s$options %||% list()
    sv <- s$survival
    k <- length(groups)
    breaks <- sort(unique(risk$at))
    limits <- c(0, max(c(unlist(lapply(curves, function(cv) cv$steps$time)), breaks)))
    risk$label <- format(risk$n, scientific = FALSE, trim = TRUE)
    # The rows under the axis, which give every number its place.
    row_high <- min(18.7, 2 * (o$text_size %||% 13))
    rows_of <- function(s) rows_under(groups, risk, breaks, limits, row_high, s, 1.1 * ((axis$lines %||% 1L) - 1L) * (axis$size %||% 0))
    # The names of the rows under the axis stand before the panel too.
    named <- function(s, rows) {
      if (k < 2L) return(list(labels = groups, lines = -1.4))
      before <- if (rows$beside) sandhill_compare$widths_of(groups, sandhill_compare$small_text(s)) + 0.5 * (s$options$text_size %||% 13)
      sandhill_compare$names_over(groups, s, max(before, rows$left), 5, all = TRUE)
    }
    # The names of the curves and the rows under the axis are as many as the
    # curves: with large text, all words are smaller where the curves would
    # keep less than a quarter of the figure's height.
    unit <- sv$time_unit %||% ""
    xl <- paste0(sv$time_name %||% "Time", if (nzchar(unit) && !grepl(unit, sv$time_name %||% "", ignore.case = TRUE)) paste0(" (", unit, ")") else "")
    # The curves' axis's name has its own way: beside_curves.
    words_of <- function(s) sandhill_compare$names_around(list(title = o$title, x = xl), s)
    around <- function(s, rows) {
      size <- s$options$text_size %||% 13
      named(s, rows)$lines + (if (isFALSE(o$caption)) 5.5 else 8.5) + (if (is.null(o$title)) 0 else 1.7) +
        (max(18, 0.9 * size) + rows$time_high) / size + words_of(s)$lines
    }
    s <- sandhill_compare$measured(sandhill_compare$leave_room(s, function(s) {
      rows <- rows_of(s)
      around(s, rows) + k * rows$high / (s$options$text_size %||% 13)
    }, 0.75, fits = function(s) !length(words_of(s)$cut)))
    size <- s$options$text_size %||% 13
    rows <- rows_of(s)
    # Words as small as they get, and still too many rows: closer together.
    rows$high <- max(rows$least, min(rows$high, (0.75 * 72 * (s$figure$height %||% 4) - size * around(s, rows)) / k))
    over <- named(s, rows)
    on <- words_of(s)
    colours <- sandhill_compare$colours_of(o, groups)
    steps <- do.call(rbind, lapply(groups, function(g) {
      st <- curves[[g]]$steps
      data.frame(time = c(0, st$time), surv = 100 * c(1, st$surv), group = g)
    }))
    ticks <- do.call(rbind, lapply(groups, function(g) {
      st <- curves[[g]]$steps
      at <- st$time[st$n_censor > 0]
      if (!length(at)) return(NULL)
      data.frame(time = at, surv = 100 * vapply(at, function(t) surv_at(st, t), numeric(1)), group = g)
    }))
    steps$group <- factor(steps$group, levels = groups)
    if (!is.null(ticks)) ticks$group <- factor(ticks$group, levels = groups)
    x_scale <- ggplot2::scale_x_continuous(breaks = breaks, limits = limits, expand = ggplot2::expansion(mult = beyond),
                                           guide = ggplot2::guide_axis(n.dodge = rows$lines))
    theme <- ggplot2::theme_classic(base_size = size) +
      ggplot2::theme(text = ggplot2::element_text(face = "plain", family = sandhill_font$family()), plot.title = ggplot2::element_text(face = "plain"),
                     plot.caption = ggplot2::element_text(hjust = 0.5, size = ggplot2::rel(0.75)),
                     legend.position = if (k > 1L) "top" else "none", legend.title = ggplot2::element_blank())
    if (rows$right > size / 2) theme <- theme + ggplot2::theme(plot.margin = ggplot2::margin(size / 2, rows$right, size / 2, size / 2))
    happened <- sv$event_word %||% "had the event"
    people <- sv$people_word %||% "people"
    cap <- paste0("Steps: Kaplan–Meier.", if (!is.null(ticks)) sprintf(" Ticks: %s who %s when last seen.", people,
                    sv$without_word %||% if (identical(happened, "had the event")) "had not had the event" else paste("had not yet", happened)),
                  sprintf(" Under the axis: the %s still followed.", people))
    caption <- if (!identical(s$figure$format, "object")) sandhill_compare$lines_under(c(if (!isFALSE(o$caption)) cap, sandhill_compare$said_small(on$cut)), s, 5)
    main <- ggplot2::ggplot() +
      ggplot2::geom_step(data = steps, ggplot2::aes(x = time, y = surv, colour = group), linewidth = 0.7) +
      ggplot2::scale_colour_manual(values = colours, breaks = groups, labels = over$labels) +
      ggplot2::scale_y_continuous(limits = c(0, 100), breaks = seq(0, 100, 25),
                                  labels = function(at) ifelse(at %in% (axis$numbers %||% at), at, ""), expand = ggplot2::expansion(mult = c(0, 0.02))) + x_scale
    if (!is.null(ticks)) main <- main + ggplot2::geom_point(data = ticks, ggplot2::aes(x = time, y = surv, colour = group), shape = 3, size = 1.8,
                                                            stroke = 0.6, show.legend = FALSE)
    name <- o$axis_name %||% paste0(sv$y_name %||% "Without the event", " (%)")
    main <- main + ggplot2::labs(x = on$x$labels, y = axis$label %||% name, title = on$title$labels) + theme + sandhill_compare$sized_names(on)
    if (!is.null(axis)) main <- main + ggplot2::theme(axis.title.y = ggplot2::element_text(size = axis$size, hjust = axis$up))
    if (!is.null(over$guide)) main <- main + ggplot2::guides(colour = over$guide) + over$theme
    # The numbers still followed: a block of their own under the axis,
    # its columns lined up with the axis's ticks. A number may be wider than
    # what is before its tick, so the panel does not cut them.
    around_rows <- if (rows$beside && rows$lines == 1L) 0.1 else 0
    risk$row <- k + 1 - match(risk$group, groups) + rows$at[(match(risk$at, breaks) - 1L) %% rows$lines + 1L] / rows$high
    risk$group <- factor(risk$group, levels = groups)
    under <- ggplot2::ggplot(risk, ggplot2::aes(x = at, y = row, label = label, colour = group)) +
      ggplot2::geom_text(size = size * 0.7 / ggplot2::.pt, show.legend = FALSE) +
      ggplot2::scale_colour_manual(values = colours) + x_scale +
      ggplot2::scale_y_continuous(breaks = rev(seq_len(k)), labels = if (rows$beside) groups else NULL, limits = c(0.5 - around_rows, k + 0.5 + around_rows),
                                  expand = ggplot2::expansion(0, 0)) +
      ggplot2::coord_cartesian(clip = "off") +
      ggplot2::labs(x = NULL, y = NULL, title = "Number at risk",
                    caption = if (length(caption)) paste(caption, collapse = "\n")) + theme +
      ggplot2::theme(axis.line = ggplot2::element_blank(), axis.ticks = ggplot2::element_blank(), axis.text.x = ggplot2::element_blank(),
                     axis.text.y = ggplot2::element_text(size = ggplot2::rel(0.8), colour = "black", margin = ggplot2::margin(r = rows$gap)),
                     plot.title = ggplot2::element_text(size = ggplot2::rel(0.75), hjust = 0), plot.title.position = "plot",
                     # Over the figure's whole width, to which it is wrapped:
                     # the groups' names leave the panel less.
                     plot.caption.position = "plot", legend.position = "none")
    if (!rows$beside) under <- under + ggplot2::geom_text(
      data = data.frame(row = rev(seq_len(k)) + rows$name_at / rows$high, name = rows$names), ggplot2::aes(x = -Inf, y = row, label = name),
      inherit.aes = FALSE, hjust = 0, vjust = 0.5, lineheight = 0.95, size = rows$name_size / ggplot2::.pt)
    if (!is.null(s$figure$one_size)) {
      main <- sandhill_one_size(main, s$figure$one_size)
      under <- sandhill_one_size(under, s$figure$one_size)
    }
    # ggplot2 gives the names beside the rows their room here, by the letters
    # of the page that it is on.
    laid <- function(p) if (nzchar(sandhill_font$measured_in())) sandhill_compare$measured(ggplot2::ggplotGrob(p)) else ggplot2::ggplotGrob(p)
    g1 <- laid(main)
    g2 <- laid(under)
    if (ncol(g1) != ncol(g2)) return(main)
    # ggplot2 before 3.5.0 keeps the names over the curves alone, where long
    # ones take twice the rows, and leave the curves no height.
    if (!is.null(over$guide) && utils::packageVersion("ggplot2") < "3.5.0") {
      names_at <- g1$layout$name == "guide-box"
      g1$layout$l[names_at] <- 1
      g1$layout$r[names_at] <- ncol(g1)
    }
    w <- grid::unit.pmax(g1$widths, g2$widths)
    g1$widths <- w; g2$widths <- w
    g2$heights[unique(g2$layout$t[grepl("^panel", g2$layout$name)])] <- grid::unit(k * rows$high, "pt")
    both <- rbind(g1, g2, size = "first")
    # A figure page gives each figure the height that its words need.
    if (is.null(s$figure$one_size) && tries > 0L) {
      now <- beside_curves(both, name, s$figure$width %||% 5, s$figure$height %||% 4, size, sandhill_compare$small_text(s), axis)
      as_drawn <- axis %||% list(label = name, lines = 1L, up = 0.5, size = size, numbers = seq(0, 100, 25))
      if (!isTRUE(all.equal(now, as_drawn))) return(curves_once(curves, used, groups, risk, asked, now, tries - 1L))
    }
    # The line under the figure, for a figure page's legend, and the height
    # that its words need there: each keeps the page's one size.
    attr(both, "sandhill_caption") <- cap
    both <- sandhill_compare$drawn_with(both, asked, s)
    attr(both, "sandhill_words") <- on
    if (!is.null(s$figure$one_size)) {
      attr(both, "sandhill_least") <- least_high(both, main$labels$y, s$figure$one_size)
      attr(both, "sandhill_framed") <- function(frame) {
        asked$figure[c("around", "wider")] <- NULL
        asked$figure$frame <- frame
        figure_curves(curves, used, groups, risk, asked)
      }
    }
    both
  }

  list(run = run, read_people = read_people, sums = sums, chi_of = chi_of, trend_of = trend_of, curve_of = curve_of, hazard = hazard,
       first_in_pair = first_in_pair, in_pairs = in_pairs, figure_curves = figure_curves)
})

# Counts: a table of how many fell in each box. Two by two: Fisher's exact
# test, the two shares with Wilson's intervals and their difference with
# Newcombe's (his method 10) first, the risk ratio (Katz's log interval)
# and the odds ratio (Fisher's conditional estimate and exact interval)
# after. Larger: chi-square, or Fisher's exact test across the table when
# a box expects fewer than 5, then each pair of rows by Fisher's with
# Holm's; the test for trend (R's prop.trend.test, Cochran–Armitage) for
# rows in an order, in Change…. What each count is is asked: counts of
# cells or fields from a few samples are not tested here. Checked against
# known answers.
sandhill_counts <- local({
  `%||%` <- function(a, b) if (is.null(a) || length(a) == 0L) b else a
  NPG <- c("#E64B35", "#4DBBD5", "#00A087", "#3C5488", "#F39B7F", "#8491B4", "#91D1C2", "#DC0000", "#7E6148", "#B09C85")
  num <- sandhill_compare$num
  sig2 <- sandhill_compare$sig2
  per_cent <- sandhill_compare$per_cent
  pct <- sandhill_compare$pct
  pword <- sandhill_compare$pword
  check <- function(kind, level, text) data.frame(kind = kind, level = level, text = text, stringsAsFactors = FALSE)
  plural <- function(n, one, many) sprintf("%s %s", format(n, big.mark = ","), if (n == 1L) one else many)
  lower_first <- function(x) if (nzchar(x %||% "") && !grepl("^[A-Z]{2}", x) && !grepl("^[A-Z][^a-z]", x))
    paste0(tolower(substr(x, 1L, 1L)), substr(x, 2L, nchar(x))) else x
  join_and <- function(x) if (length(x) <= 1L) paste(x) else paste(paste(x[-length(x)], collapse = ", "), "and", x[length(x)])

  # Wilson's interval for one share (R's prop.test without continuity
  # correction), and Newcombe's hybrid score interval for a difference of
  # two (his method 10).
  wilson <- function(x, n, level = 0.95) {
    if (n == 0) return(c(low = NA_real_, high = NA_real_))
    z <- stats::qnorm(1 - (1 - level) / 2)
    p <- x / n
    centre <- (p + z^2 / (2 * n)) / (1 + z^2 / n)
    half <- z * sqrt(p * (1 - p) / n + z^2 / (4 * n^2)) / (1 + z^2 / n)
    c(low = max(0, centre - half), high = min(1, centre + half))
  }
  newcombe <- function(x1, n1, x2, n2, level = 0.95) {
    p1 <- x1 / n1; p2 <- x2 / n2
    w1 <- wilson(x1, n1, level); w2 <- wilson(x2, n2, level)
    d <- p1 - p2
    c(difference = d, low = d - sqrt((p1 - w1[["low"]])^2 + (w2[["high"]] - p2)^2),
      high = d + sqrt((w1[["high"]] - p1)^2 + (p2 - w2[["low"]])^2))
  }
  # The risk ratio with Katz's interval on the log scale; with a 0 box,
  # 0.5 is added to each box first (as most programs do).
  risk_ratio <- function(x1, n1, x2, n2, level = 0.95) {
    z <- stats::qnorm(1 - (1 - level) / 2)
    if (x1 == 0 || x2 == 0) { x1 <- x1 + 0.5; x2 <- x2 + 0.5; n1 <- n1 + 1; n2 <- n2 + 1 }
    rr <- (x1 / n1) / (x2 / n2)
    se <- sqrt(1 / x1 - 1 / n1 + 1 / x2 - 1 / n2)
    c(estimate = rr, low = rr * exp(-z * se), high = rr * exp(z * se))
  }
  # Fisher's conditional odds ratio of a two-by-two table and its exact
  # interval, as R's fisher.test works them out but found to 1e-12: R
  # 4.6's own search stops early (the twins' lower limit 0.0033258, where
  # newer R and the exact answer give 0.0033172).
  odds_ratio <- function(m, level = 0.95) {
    x <- m[1L, 1L]; mm <- sum(m[, 1L]); n <- sum(m[, 2L]); k <- sum(m[1L, ])
    support <- max(0, k - n):min(k, mm)
    logdc <- stats::dhyper(support, mm, n, k, log = TRUE)
    dn <- function(ncp) { d <- logdc + log(ncp) * support; d <- exp(d - max(d)); d / sum(d) }
    upper <- function(ncp) sum(dn(ncp)[support >= x])
    lower <- function(ncp) sum(dn(ncp)[support <= x])
    alpha <- (1 - level) / 2
    # The root of f on (0, Inf), searched on the log scale.
    root <- function(f) exp(stats::uniroot(function(l) f(exp(l)), c(-50, 50), tol = 1e-13)$root)
    lo <- min(support); hi <- max(support)
    est <- if (x == lo) 0 else if (x == hi) Inf else root(function(t) sum(support * dn(t)) - x)
    low <- if (x == lo) 0 else root(function(t) upper(t) - alpha)
    high <- if (x == hi) Inf else root(function(t) lower(t) - alpha)
    c(estimate = est, low = low, high = high)
  }
  # Fisher's exact test across any table: exact when R can, else its
  # simulated p from 100,000 tables with a fixed seed (the session's own
  # random numbers untouched).
  fisher_any <- function(m) {
    f <- tryCatch(stats::fisher.test(m, workspace = 2e7), error = function(e) NULL)
    if (!is.null(f)) return(list(p = f$p.value, simulated = FALSE, test = f))
    seed <- get0(".Random.seed", envir = .GlobalEnv, inherits = FALSE)
    on.exit(if (is.null(seed)) rm(".Random.seed", envir = .GlobalEnv) else assign(".Random.seed", seed, envir = .GlobalEnv))
    set.seed(20261209L)
    f <- stats::fisher.test(m, simulate.p.value = TRUE, B = 1e5)
    list(p = f$p.value, simulated = TRUE, test = f)
  }

  # The table: counts with the rows' names in the first column and the
  # columns' names over them; or one row a person with a word in each of
  # two columns, counted here.
  read_counts <- function(s) {
    t <- sandhill_compare$read_cells(s)
    ct <- s$counts
    if (identical(ct$layout, "people")) {
      rc <- as.integer(ct$row_column) + 1L; cc <- as.integer(ct$column_column) + 1L
      r <- trimws(t[[rc]]); c <- trimws(t[[cc]])
      keep <- nzchar(r) & nzchar(c)
      rows <- unlist(ct[["rows"]]) %||% unique(r[keep]); cols <- unlist(ct[["columns"]]) %||% unique(c[keep])
      m <- table(factor(r[keep], levels = rows), factor(c[keep], levels = cols))
      return(matrix(as.numeric(m), nrow = length(rows), dimnames = list(rows, cols)))
    }
    names_col <- trimws(t[[1L]])
    cols <- unlist(ct[["columns"]]) %||% names(t)[-1L]
    missing <- setdiff(cols, names(t))
    if (length(missing)) stop(sprintf("The table has no column %s.", paste(missing, collapse = ", ")))
    keep <- nzchar(names_col)
    rows <- unlist(ct[["rows"]]) %||% names_col[keep]
    m <- vapply(cols, function(cn) {
      cells <- trimws(t[[cn]])[match(rows, names_col)]
      v <- suppressWarnings(as.numeric(cells))
      bad <- which(!nzchar(cells) | !is.finite(v) | v < 0 | v != round(v))
      if (length(bad)) stop(sprintf("%s, %s: “%s” is not a count. Type a whole number of 0 or more.", rows[bad[1L]], cn, cells[bad[1L]]))
      v
    }, numeric(length(rows)))
    matrix(m, nrow = length(rows), dimnames = list(rows, cols))
  }

  # A row's name said the second time: "KRAS mutant ... against wild-type"
  # when both rows start with the same word.
  short_names <- function(rows) {
    first <- sub(" .*$", "", rows)
    if (length(rows) > 1L && length(unique(first)) == 1L && all(grepl(" ", rows))) sub("^[^ ]+ ", "", rows) else rows
  }

  run <- function(s) {
    ct <- s$counts
    m <- read_counts(s)
    rows <- rownames(m); cols <- colnames(m)
    r <- nrow(m); cc <- ncol(m)
    each <- ct$each_is %||% "person"
    unit_one <- ct$count_word_one %||% "person"
    unit_many <- ct[["count_word"]] %||% "people"
    versions <- c(R = as.character(getRversion()))
    if (requireNamespace("ggplot2", quietly = TRUE)) versions <- c(versions, ggplot2 = as.character(utils::packageVersion("ggplot2")))
    if (!is.null(s$sandhill)) versions <- c(versions, Sandhill = s$sandhill)
    out <- list(can_test = TRUE, why = "", comparisons = data.frame(), groups = data.frame(), spread = NULL,
                left_out_blocks = data.frame(), left_out = data.frame(), versions = as.list(versions), figures = list(), overall = "")
    fail <- function(why) { out$can_test <- FALSE; out$why <- why; out$sentence <- why; out$checks <- check("counts", "warn", why)
                            out$methods <- ""; out$test <- ""; out$counts <- list(rows = data.frame()); out }
    if (identical(each, "cells")) return(fail(paste(
      "Counts of cells, fields or wells from a few samples are not separate: 400 cells from two cultures are two cultures.",
      "Give each sample its own row (its count in each column), and Sandhill makes a table of each sample's share for Groups side by side, which tests the samples.")))
    if (r < 2L || cc < 2L) return(fail("Counts need at least two rows and two columns."))
    n <- sum(m)
    if (any(rowSums(m) == 0)) return(fail(sprintf("%s has no counts.", join_and(rows[rowSums(m) == 0]))))
    expected <- outer(rowSums(m), colSums(m)) / n
    low_box <- which(expected == min(expected), arr.ind = TRUE)[1L, ]
    small <- any(expected < 5)
    control <- ct$control %||% rows[1L]
    if (!control %in% rows) control <- rows[1L]
    test <- ct[["test"]] %||% if (r == 2L && cc == 2L) "fisher" else if (small) "fisher" else "chisq"
    if (test == "trend" && !(cc == 2L && r >= 3L)) test <- if (small) "fisher" else "chisq"
    chi <- suppressWarnings(stats::chisq.test(m, correct = FALSE))
    fisher <- if (test %in% c("fisher") || (r == 2L && cc == 2L)) fisher_any(m) else NULL

    # Each row: its counts, total and shares with Wilson's intervals.
    tab <- do.call(rbind, lapply(seq_len(r), function(i) {
      do.call(rbind, lapply(seq_len(cc), function(j) {
        w <- wilson(m[i, j], sum(m[i, ]))
        data.frame(row = rows[i], column = cols[j], count = m[i, j], total = sum(m[i, ]), share = m[i, j] / sum(m[i, ]),
                   low = w[["low"]], high = w[["high"]], expected = expected[i, j], stringsAsFactors = FALSE)
      }))
    }))

    # Two by two: the shares first, each against the control row.
    measures <- data.frame()
    first <- cols[1L]
    if (r == 2L && cc == 2L) {
      of <- setdiff(rows, control)
      a <- m[of, 1L]; na <- sum(m[of, ]); b <- m[control, 1L]; nb <- sum(m[control, ])
      d <- newcombe(a, na, b, nb)
      rr <- risk_ratio(a, na, b, nb)
      # The odds of the first column in `of` over those in the control row.
      or <- odds_ratio(m[c(of, control), , drop = FALSE])
      measures <- data.frame(measure = c("difference", "risk_ratio", "odds_ratio"), of = of, against = control,
                             estimate = c(d[["difference"]], rr[["estimate"]], or[["estimate"]]), low = c(d[["low"]], rr[["low"]], or[["low"]]),
                             high = c(d[["high"]], rr[["high"]], or[["high"]]), p = fisher$p, stringsAsFactors = FALSE)
    }
    # Larger: each pair of rows, Fisher's with Holm's.
    pairs <- data.frame()
    if (r > 2L && !identical(ct$three, "all")) {
      combos <- utils::combn(r, 2L)
      pairs <- do.call(rbind, lapply(seq_len(ncol(combos)), function(j) {
        i1 <- combos[1L, j]; i2 <- combos[2L, j]
        sub <- m[c(i1, i2), , drop = FALSE]
        data.frame(row = rows[i2], against = rows[i1], share = m[i2, 1L] / sum(m[i2, ]), share_against = m[i1, 1L] / sum(m[i1, ]),
                   p = fisher_any(sub)$p, stringsAsFactors = FALSE)
      }))
      pairs$p_adjusted <- stats::p.adjust(pairs$p, "holm")
    }
    trend <- NULL
    if (cc == 2L && r >= 3L) {
      tr <- suppressWarnings(stats::prop.trend.test(m[, 1L], rowSums(m)))
      trend <- c(statistic = unname(tr$statistic), p = tr$p.value)
    }
    overall <- switch(test,
      fisher = c(statistic = NA_real_, df = NA_real_, p = fisher$p),
      chisq = c(statistic = unname(chi$statistic), df = unname(chi$parameter), p = chi$p.value),
      trend = c(statistic = trend[["statistic"]], df = 1, p = trend[["p"]]))

    # Checks, warnings first.
    checks <- check("", "", "")[0L, ]
    word_n <- plural(n, unit_one, unit_many)
    if (small && r * cc > 4L) checks <- rbind(checks, check("expected", "warn", sprintf(
      "%s, %s: %s expected if %s made no difference, under 5. Chi-square is then too rough, so %s (%s; chi-square would give %s, %s df, %s).",
      rows[low_box[1L]], lower_first(cols[low_box[2L]]), num(min(expected), 2L), lower_first(ct$rows_name %||% "the row"),
      if (test == "fisher") "Fisher’s exact test is used across the table" else "Fisher’s exact test is the better choice (in Change…)",
      pword(if (!is.null(fisher)) fisher$p else fisher_any(m)$p), num(chi$statistic), num(chi$parameter), pword(chi$p.value))))
    checks <- rbind(checks, check("each", "ok", sprintf("%s, each counted once (you said).", word_n)))
    if (r == 2L && cc == 2L) {
      checks <- rbind(checks, check("test", "ok", "Two rows and two columns: Fisher’s exact test needs no large counts, so small ones are fine."))
      checks <- rbind(checks, check("wilson", "ok", "The shares are said with Wilson’s intervals, which stay between 0 and 100% for small counts."))
      or_row <- measures[measures$measure == "odds_ratio", ]
      if (is.finite(or_row$high) && is.finite(or_row$low) && or_row$low > 0 && or_row$high / or_row$low > 20) checks <- rbind(checks, check("odds", "ok", sprintf(
        "The odds ratio’s interval is wide (%s to %s) because the counts are small: the difference in shares says the same more plainly.",
        sig2(or_row$low), sig2(or_row$high))))
    } else {
      if (!small) checks <- rbind(checks, check("expected", "ok", sprintf("Every box expects 5 or more (the fewest %s): chi-square fits.", num(min(expected), 2L))))
      if (nrow(pairs)) checks <- rbind(checks, check("pairs", "ok", sprintf("Each pair of %s compared by Fisher’s exact test, the %d p-values adjusted with Holm’s.",
                                                                         lower_first(ct$rows_plural %||% "rows"), nrow(pairs))))
      if (cc == 2L && r >= 3L && test != "trend") checks <- rbind(checks, check("trend", "ok", sprintf(
        "If the %s are in an order, Change… has a test for a trend.", lower_first(ct$rows_plural %||% "rows"))))
    }

    # The sentence.
    outcome <- ct$outcome %||% lower_first(first)
    test_w <- switch(test, fisher = "Fisher’s exact test", chisq = "chi-square", trend = "the test for trend")
    sentence <- if (r == 2L && cc == 2L) {
      of <- setdiff(rows, control)
      sn <- stats::setNames(short_names(rows), rows)
      a <- m[of, 1L]; na <- sum(m[of, ]); b <- m[control, 1L]; nb <- sum(m[control, ])
      dd <- measures[measures$measure == "difference", ]
      pts <- per_cent(abs(dd$estimate))
      sprintf("%d of %d %s %s %s (%s) against %d of %d %s (%s): %s (95%% interval %s to %s; Fisher’s exact test, %s).",
              a, na, of, unit_many, outcome, pct(a / na), b, nb, sn[[control]], pct(b / nb),
              if (pts == 0) "no difference in percentage points" else sprintf("%d percentage points %s", pts, if (dd$estimate < 0) "fewer" else "more"),
              per_cent(if (dd$estimate < 0) -dd$high else dd$low), per_cent(if (dd$estimate < 0) -dd$low else dd$high), pword(dd$p))
    } else if (cc == 2L) {
      sh <- m[, 1L] / rowSums(m)
      ord <- isTRUE(ct$ordered)
      mono <- all(diff(sh) <= 0) || all(diff(sh) >= 0)
      head_s <- if (ord && mono && sh[r] != sh[1L]) sprintf("The share that %s %s with the %s, from %s at %s to %s at %s", outcome,
        if (sh[r] < sh[1L]) "falls" else "rises", lower_first(ct$rows_name %||% "row"), pct(sh[1L]), lower_first(rows[1L]), pct(sh[r]), lower_first(rows[r]))
        else sprintf("The share that %s goes from %s (%s) to %s (%s)", outcome, pct(min(sh)), rows[which.min(sh)], pct(max(sh)), rows[which.max(sh)])
      across <- if (test == "trend") sprintf("the test for trend, %s", pword(overall[["p"]])) else
        sprintf("%s across the %d, %s", test_w, r, pword(overall[["p"]]))
      differ <- if (nrow(pairs)) pairs[pairs$p_adjusted < 0.05, , drop = FALSE] else pairs
      tail_s <- if (!nrow(pairs)) "" else if (!nrow(differ)) " No pair differs after Holm’s." else if (nrow(differ) == 1L)
        sprintf(" Of the pairs, only %s against %s differs (%s after Holm’s).", lower_first(differ$against), lower_first(differ$row), pword(differ$p_adjusted)) else
        sprintf(" %d of the %d pairs differ after Holm’s: %s.", nrow(differ), nrow(pairs),
                join_and(sprintf("%s against %s (%s)", differ$against, differ$row, pword(differ$p_adjusted))))
      paste0(head_s, " (", across, ").", tail_s)
    } else {
      sprintf("%s by %s across the %d %s and %d %s (%s%s, %s).", if (overall[["p"]] < 0.05) "The shares differ" else "The shares cannot be told apart",
              test_w, r, lower_first(ct$rows_plural %||% "rows"), cc, lower_first(ct$columns_plural %||% "columns"),
              if (test == "chisq") sprintf("chi-square %s, %s df", num(overall[["statistic"]]), num(overall[["df"]])) else "exact",
              "", pword(overall[["p"]]))
    }
    sentence <- sub(", , ", ", ", sentence)

    out$test <- c(fisher = "Fisher’s exact test", chisq = "Chi-square", trend = "Test for trend (Cochran–Armitage)")[[test]]
    out$sentence <- sentence
    out$checks <- checks[order(checks$level != "warn"), , drop = FALSE]
    out$counts <- list(rows = tab, measures = measures, pairs = pairs, test = test, statistic = overall[["statistic"]], df = overall[["df"]],
                       p = overall[["p"]], chisq = unname(chi$statistic), chisq_df = unname(chi$parameter), chisq_p = chi$p.value,
                       fisher_p = if (!is.null(fisher)) fisher$p else NA_real_, simulated = isTRUE(fisher$simulated),
                       trend = if (!is.null(trend)) trend[["statistic"]] else NA_real_, trend_p = if (!is.null(trend)) trend[["p"]] else NA_real_,
                       smallest_expected = min(expected), control = control, n = n)
    out$methods <- paste0(
      sprintf("%s were counted by %s and by %s. ", paste0(toupper(substr(word_n, 1L, 1L)), substr(word_n, 2L, nchar(word_n))),
              lower_first(ct$rows_name %||% "row"),
              if (cc == 2L) sprintf("whether they %s", outcome) else lower_first(ct$columns_name %||% "column")),
      if (r == 2L && cc == 2L) paste0("The two shares were compared by Fisher's exact test (two-sided); the shares are given with Wilson's 95% intervals, ",
        "their difference with Newcombe's hybrid score interval, the risk ratio with a 95% interval on the log scale, and the odds ratio as Fisher's conditional estimate with its exact interval.")
      else paste0(sprintf("The %s were compared across the table by %s", lower_first(ct$rows_plural %||% "rows"),
        switch(test, fisher = "Fisher's exact test", chisq = "Pearson's chi-square test", trend = "the chi-square test for trend in proportions (Cochran–Armitage)")),
        if (small && test == "fisher") ", used in place of chi-square because a box expected fewer than 5" else "",
        if (nrow(pairs)) ", then each pair by Fisher's exact test with Holm's adjustment" else "", "; shares are given with Wilson's 95% intervals."),
      if (isTRUE(fisher$simulated)) " Fisher's p was simulated from 100,000 tables." else "",
      " Analysed with R's stats package (fisher.test, chisq.test, prop.trend.test). ", paste(sprintf("%s %s", names(versions), versions), collapse = "; "), ".")
    if (!is.null(s$output)) {
      dir.create(s$output, recursive = TRUE, showWarnings = FALSE)
      utils::write.table(tab, file.path(s$output, "counts.tsv"), sep = "\t", row.names = FALSE, quote = FALSE, na = "")
      if (nrow(measures)) utils::write.table(measures, file.path(s$output, "comparisons.tsv"), sep = "\t", row.names = FALSE, quote = FALSE, na = "")
      if (nrow(pairs)) utils::write.table(pairs, file.path(s$output, "comparisons.tsv"), sep = "\t", row.names = FALSE, quote = FALSE, na = "")
    }
    if (!is.null(s$figure) && requireNamespace("ggplot2", quietly = TRUE)) {
      marks <- if (r == 2L) data.frame(a = 1L, b = 2L, label = pword(if (!is.null(fisher)) fisher$p else overall[["p"]])) else if (nrow(pairs)) {
        dp <- pairs[pairs$p_adjusted < 0.05, , drop = FALSE]
        if (nrow(dp)) data.frame(a = match(dp$against, rows), b = match(dp$row, rows), label = vapply(dp$p_adjusted, pword, "")) else NULL
      } else NULL
      p <- sandhill_font$lettered(function() figure_shares(m, marks, s))
      sandhill_compare$draw(p, s$figure)
      out$drawn <- sandhill_compare$as_drawn(p)
      out$figures <- list(list(file = s$figure$relative %||% s$figure$file,
                               label = s$figure$label %||% paste(first, "by", lower_first(ct$rows_name %||% "row"))))
    }
    out
  }

  # The figure: a bar for each row, stacked by column as shares of the
  # row, the counts written in; brackets over the pairs said to differ.
  figure_shares <- function(m, marks, s) sandhill_compare$whole_words(s, function(s) figure_shares_once(m, marks, s))
  figure_shares_once <- function(m, marks, s) {
    asked <- s
    o <- s$options %||% list()
    ct <- s$counts
    size <- o$text_size %||% 13
    rows <- rownames(m); cols <- colnames(m)
    fills <- sandhill_compare$colours_of(o, cols, c(NPG[2L], "#d9d9d9", NPG[c(3L, 4L, 5L, 6L)]))
    d <- do.call(rbind, lapply(seq_along(rows), function(i) data.frame(row = rows[i], column = cols, count = m[i, ],
                                                                       share = 100 * m[i, ] / sum(m[i, ]))))
    d$row <- factor(d$row, levels = rows)
    d$column <- factor(d$column, levels = rev(cols))
    word <- ct[["count_word"]] %||% "people"
    y_name <- o$axis_name %||% sprintf("%s (%%)", paste0(toupper(substr(word, 1L, 1L)), substr(word, 2L, nchar(word))))
    cap <- sprintf("Bars: the share of each %s’s %s. Written in: the counts.", lower_first(ct$rows_word %||% "row"), word)
    words_of <- function(s) {
      at <- sandhill_compare$along_x(s, 100, length(rows), 0.2, 1L, 4)
      under <- sandhill_compare$names_under(short_names(rows), s, at, 0.2, 1L, 0.3)
      size <- s$options$text_size %||% 13
      over <- sandhill_compare$names_over(cols, s, at$left, 4, under$margin)
      on <- sandhill_compare$names_around(list(title = o$title, y = y_name), s, under$free %||% Inf)
      caption <- sandhill_compare$lines_under(c(if (!isFALSE(o$caption)) cap, sandhill_compare$said_small(on$cut)), s, 5, under$margin)
      list(under = under, over = over, on = on, caption = caption,
           lines = 3.4 + 20 / size + under$lines + over$lines + on$lines + 0.9 * length(caption) + (if (is.null(o$title)) 0 else 1.7))
    }
    s <- sandhill_compare$leave_room(s, function(s) words_of(s)$lines, fits = function(s) !length(words_of(s)$on$cut))
    size <- s$options$text_size %||% 13
    around <- words_of(s)
    under <- around$under
    over <- around$over
    # The brackets over the bars, 9 % of them apart, and further where their
    # words are taller than that.
    pairs <- max(1L, NROW(marks))
    said <- s$figure$one_size %||% (size * 0.62)
    # The panel's true width and height, once a figure page has put it in place.
    panel <- s$figure$panel
    high <- if (is.null(panel)) max((s$figure$height %||% 4) * 72 - size * around$lines, 1.5 * size) else panel[2L] / 1.02
    line <- if (is.null(panel)) 1.35 else 1.4
    step <- max(9, 100 * min(line * said / high, 0.6 / pairs) / (1 - pairs * min(line * said / high, 0.6 / pairs)))
    tick <- if (is.null(panel)) 2.5 else min(2.5, 0.2 * step)
    if (!is.null(marks) && nrow(marks)) {
      marks <- sandhill_compare$for_page(marks, 1.02 * line * said * pairs / 0.6, s)
      marks$at <- (marks$a + marks$b) / 2
      if (!is.null(panel)) marks$at <- sandhill_compare$inside_panel(marks$at, sandhill_compare$widths_of(marks$label, said) * (length(rows) + 0.2) / panel[1L],
                                                                     length(rows), 0.2)
    }
    p <- ggplot2::ggplot(d, ggplot2::aes(x = row, y = share, fill = column)) +
      ggplot2::geom_col(width = 0.6, colour = "black", linewidth = 0.3) +
      ggplot2::geom_text(ggplot2::aes(label = ifelse(count > 0, count, "")), position = ggplot2::position_stack(vjust = 0.5),
                         size = size * 0.7 / ggplot2::.pt) +
      ggplot2::scale_fill_manual(values = fills, breaks = cols, labels = over$labels) +
      ggplot2::scale_x_discrete(labels = stats::setNames(under$labels, rows)) +
      ggplot2::scale_y_continuous(limits = c(0, 100 + step * pairs), breaks = seq(0, 100, 25),
                                  expand = ggplot2::expansion(mult = c(0, 0.02)))
    if (!is.null(marks) && nrow(marks)) for (j in seq_len(nrow(marks))) {
      y <- 104 + step * (j - 1L)
      p <- p + ggplot2::annotate("segment", x = marks$a[j], xend = marks$b[j], y = y, yend = y, linewidth = 0.3) +
        ggplot2::annotate("segment", x = c(marks$a[j], marks$b[j]), xend = c(marks$a[j], marks$b[j]), y = y, yend = y - tick, linewidth = 0.3) +
        ggplot2::annotate("text", x = marks$at[j], y = if (is.null(panel)) y + 1 else y, label = marks$label[j], vjust = if (is.null(panel)) 0 else -0.4,
                          size = size * 0.62 / ggplot2::.pt)
    }
    if (!is.null(over$guide)) p <- p + ggplot2::guides(fill = over$guide)
    p <- p + ggplot2::labs(x = NULL, y = around$on$y$labels, title = around$on$title$labels,
                      caption = if (length(around$caption)) paste(around$caption, collapse = "\n")) +
      ggplot2::theme_classic(base_size = size) +
      ggplot2::theme(text = ggplot2::element_text(face = "plain", family = sandhill_font$family()), plot.title = ggplot2::element_text(face = "plain"),
                     plot.caption = ggplot2::element_text(hjust = 0.5, size = ggplot2::rel(0.75)),
                     legend.position = "top", legend.title = ggplot2::element_blank()) + under$theme + over$theme + sandhill_compare$sized_names(around$on)
    p <- sandhill_compare$drawn_with(p, asked, s)
    attr(p, "sandhill_words") <- around$on
    sandhill_compare$marked_for_page(p, asked, list(marks), function(s) figure_shares(m, marks, s), under$over)
  }

  list(run = run, read_counts = read_counts, wilson = wilson, newcombe = newcombe, risk_ratio = risk_ratio, fisher_any = fisher_any,
       odds_ratio = odds_ratio)
})

# One size for every word of a figure (the figure page): the
# theme's text and every text layer. An element left blank stays blank.
sandhill_one_size <- function(p, pt) {
  if (!inherits(p, "ggplot")) return(p)
  th <- p$theme
  set <- list()
  for (nm in c("text", "axis.text", "axis.text.x", "axis.text.y", "axis.text.x.bottom", "axis.text.y.left", "axis.title",
               "axis.title.x", "axis.title.y", "legend.text", "legend.title", "strip.text", "strip.text.x", "strip.text.y",
               "plot.title", "plot.subtitle", "plot.caption")) {
    # Only an element set as text: one left out inherits its parent's
    # size, and one made blank stays blank.
    if (nm == "text" || inherits(th[[nm]], "element_text")) set[[nm]] <- ggplot2::element_text(size = pt)
  }
  p <- p + do.call(ggplot2::theme, set)
  for (i in seq_along(p$layers)) {
    if (inherits(p$layers[[i]]$geom, c("GeomText", "GeomLabel", "GeomTextRepel", "GeomLabelRepel")))
      p$layers[[i]]$aes_params$size <- pt / ggplot2::.pt
  }
  p
}

# The figure page: the session's figures put together on one page at a
# journal's width. Each is drawn again by its own request at its place's
# size, every word at one size (7 pt unless asked) and each letter at 8
# pt, plain (no text in a figure is bold); the lines under the figures
# become the page's legend. patchwork puts the panels together, in order,
# left to right, a wide one taking a row of its own; each row is as tall
# as its tallest panel.
sandhill_page <- local({
  `%||%` <- function(a, b) if (is.null(a) || length(a) == 0L) b else a
  page_depth <- 247   # Nature's page, in mm
  gap <- 4            # between columns, in mm: patchwork's own margins
  margins <- 11       # at the page's two edges, in points: patchwork's too
  # A figure of a table of its own, as survival's, for patchwork.
  framed <- function(p) {
    put <- patchwork::wrap_elements(full = p)
    for (what in c("sandhill_words", "sandhill_framed", "sandhill_least")) attr(put, what) <- attr(p, what)
    put
  }
  num <- function(x) format(round(x), big.mark = ",")

  # How large the panels of the page `pg` are, in points, at its `width` and
  # `height`: `panel`, the width and height inside each plot's axes (a figure
  # of several measures has more than one, as wide as each other), and `row`,
  # the height that each row of `at` gives its panels, and `whole`, the width
  # and the height of a figure that is put in as it is (NA for the others).
  # NULL where patchwork has put them together in some other way.
  panel_sizes <- function(pg, at, width, height) {
    points <- function(sizes, all, to) {
      free <- grid::unitType(sizes) == "null"
      got <- vapply(seq_along(sizes), function(i) if (free[i]) 0 else to(sizes[i], "bigpts", valueOnly = TRUE), numeric(1))
      got[free] <- as.numeric(sizes)[free] / sum(as.numeric(sizes)[free]) * max(0, all - sum(got))
      list(size = got, free = free)
    }
    sandhill_compare$measured({
      g <- patchwork::patchworkGrob(pg)
      l <- g$layout[grepl("^panel", g$layout$name) & g$layout$name != "panel-area", ]
      grobs <- g$grobs[match(row.names(l), row.names(g$layout))]
      o <- order(l$t, l$l)
      if (length(o) != length(at)) NULL else {
        across <- points(g$widths, width, grid::convertWidth)$size
        up <- points(g$heights, height, grid::convertHeight)$size
        panel <- t(vapply(o, function(i) {
          whole <- c(sum(across[l$l[i]:l$r[i]]), sum(up[l$t[i]:l$b[i]]))
          inner <- grobs[[i]]
          if (!inherits(inner, "gtable") || !startsWith(l$name[i], "panel;")) return(whole)
          w <- points(inner$widths, whole[1L], grid::convertWidth)
          h <- points(inner$heights, whole[2L], grid::convertHeight)
          c(min(w$size[w$free]), min(h$size[h$free]))
        }, numeric(2)))
        rows <- vapply(at, function(x) x[["row"]], integer(1))
        full <- g$layout[grepl("^full-", g$layout$name), ]
        whole <- t(vapply(o, function(i) {
          k <- which(full$t <= l$t[i] & full$b >= l$b[i] & full$l <= l$l[i] & full$r >= l$r[i])[1L]
          if (is.na(k)) c(NA_real_, NA_real_) else c(sum(across[full$l[k]:full$r[k]]), sum(up[full$t[k]:full$b[k]]))
        }, numeric(2)))
        list(panel = panel, whole = whole, row = vapply(seq_len(max(rows)), function(k) up[l$t[o[match(k, rows)]]], numeric(1)))
      }
    })
  }

  run <- function(page) sandhill_font$lettered(function() put_together(page))
  put_together <- function(page) {
    fail <- function(why, r_words = NULL) list(can_draw = FALSE, why = why, r_words = r_words %||% "", width_mm = 0, height_mm = 0, legend = "", methods = "",
                               panels = data.frame(), checks = data.frame(kind = "page", level = "warn", text = why), figures = list())
    if (!requireNamespace("patchwork", quietly = TRUE) || !requireNamespace("ggplot2", quietly = TRUE))
      return(fail("The figure page needs ggplot2 and patchwork, which come in the plots kit."))
    panels <- page$panels
    if (!length(panels)) return(fail("The page has no panels yet: add a figure."))
    width <- as.numeric(page$width_mm %||% 183)
    cols <- max(1L, min(3L, as.integer(page$columns %||% 2L)))
    pt <- as.numeric(page$text_pt %||% 7)
    letter_pt <- 8
    tags <- if (identical(page$letters, "upper")) LETTERS else letters
    if (length(panels) > length(tags)) return(fail(sprintf("A page holds at most %d panels.", length(tags))))
    cell <- (width - (cols - 1L) * gap) / cols
    # Where each panel goes: in order, left to right; a wide one takes a
    # row of its own.
    at <- vector("list", length(panels)); r <- 1L; k <- 1L
    for (i in seq_along(panels)) {
      wide <- isTRUE(panels[[i]]$wide) || cols == 1L
      if (wide && k > 1L) { r <- r + 1L; k <- 1L }
      at[[i]] <- c(row = r, from = if (wide) 1L else k, to = if (wide) cols else k)
      if (wide || k == cols) { r <- r + 1L; k <- 1L } else k <- k + 1L
    }
    # A column that no panel stands in takes no room: one panel alone has the
    # whole width. The numbers under survival's curves are set for that.
    filled <- max(vapply(at, function(x) x[["to"]], integer(1)))
    share <- (width - (filled - 1L) * gap) / filled
    plots <- vector("list", length(panels)); label <- character(length(panels)); caption <- character(length(panels))
    height <- named <- numeric(length(panels)); versions <- c(R = as.character(getRversion()))
    for (i in seq_along(panels)) {
      s <- panels[[i]]$spec
      w <- if (at[[i]][["to"]] > at[[i]][["from"]]) width else cell
      ratio <- if (is.numeric(s$figure$width) && isTRUE(s$figure$width > 0)) s$figure$height / s$figure$width else 0.8
      s$options$text_size <- pt
      s$output <- file.path(tempdir(), "sandhill-page", i)
      s$figure <- list(format = "object", width = (if (is.null(s$survival)) w else max(w, share)) / 25.4, height = w * ratio / 25.4, one_size = pt, label = s$figure$label,
                       frame = if (!is.null(s$survival)) margins)
      rm(list = ls(sandhill_compare$kept), envir = sandhill_compare$kept)
      res <- tryCatch(sandhill_compare$run(s), error = function(e) list(can_test = FALSE, why = "its table could not be worked out.",
                                                                        r_words = conditionMessage(e)))
      p <- get0("plot", envir = sandhill_compare$kept, inherits = FALSE)
      label[i] <- (res$figures[[1L]]$label %||% s$figure$label) %||% sprintf("Panel %s", tags[i])
      if (!isTRUE(res$can_test) || is.null(p))
        return(fail(sprintf("Panel %s (%s) can't be drawn: %s", tags[i], label[i], if (nzchar(res$why %||% "")) res$why else "its table can't be compared yet."),
                    res$r_words))
      versions <- c(versions, unlist(res$versions)[setdiff(names(unlist(res$versions)), names(versions))])
      cap <- attr(p, "sandhill_caption") %||% (if (inherits(p, "ggplot")) p$labels$caption) %||% ""
      caption[i] <- trimws(gsub("\\s*\n\\s*", " ", cap))
      plots[[i]] <- if (inherits(p, "ggplot")) p + ggplot2::labs(caption = NULL) else framed(p)
      # Taller where the words of the figure need it at the page's one size.
      least <- attr(p, "sandhill_least")
      height[i] <- max(w * ratio, 25.4 * (least[["least"]] %||% 0))
      named[i] <- 72 * (least[["named"]] %||% 0)
    }
    rows <- vapply(at, function(x) x[["row"]], integer(1))
    design <- do.call(c, lapply(at, function(x) patchwork::area(x[["row"]], x[["from"]], x[["row"]], x[["to"]])))
    # The page, with the measures of each figure in so many rows of panels
    # (`in_rows`), and what it is made of.
    laid_out <- function(in_rows) {
      row_h <- vapply(seq_len(max(rows)), function(k) max(height[rows == k]), numeric(1))
      total <- sum(row_h) + gap * (length(row_h) - 1L)
      joined <- function() patchwork::wrap_plots(plots, design = design, heights = row_h) +
        patchwork::plot_annotation(tag_levels = list(tags[seq_along(plots)])) &
        ggplot2::theme(plot.tag = ggplot2::element_text(size = letter_pt, face = "plain"))
      marks <- lapply(plots, attr, "sandhill_marks")
      for (i in which(in_rows > 1L)) {
        plots[[i]] <- marks[[i]]$again(NULL, in_rows[i]) + ggplot2::labs(caption = NULL)
        marks[[i]] <- attr(plots[[i]], "sandhill_marks")
      }
      pg <- joined()
      # The panels' axes stand in line, so how large a panel is shows only here,
      # from the names and numbers of all. The p-values over it are drawn again
      # for that, and a row is taller where theirs need it. That may change the
      # axes' numbers, so it is looked at again.
      draw_for <- function(i, panel) {
        plots[[i]] <<- marks[[i]]$again(panel) + ggplot2::labs(caption = NULL)
        marks[[i]] <<- attr(plots[[i]], "sandhill_marks")
      }
      marked <- which(lengths(marks) > 0L)
      # A figure put in whole gets less than its share where the others have
      # names and keys beside their panels: its title and its axes' names stand
      # on lines for the width that it has, and its row is taller where the name
      # beside its curves needs it.
      put_in <- which(!vapply(plots, function(p) is.null(attr(p, "sandhill_framed")), NA))
      frame <- ifelse(seq_along(plots) %in% put_in, margins, 0)
      planned <- vapply(at, function(x) 72 / 25.4 * max(if (x[["to"]] > x[["from"]]) width else cell, share), numeric(1))
      least_wide <- rep(Inf, length(plots))
      for (try in seq_len(if (length(marked) || length(put_in)) 8L else 0L)) {
        size <- panel_sizes(pg, at, width / 25.4 * 72, total / 25.4 * 72)
        if (is.null(size)) break
        least_wide <- pmin(least_wide, size$panel[, 1L])
        # A panel a little larger than they were drawn for leaves them more room.
        moved <- marked[vapply(marked, function(i) {
          more <- size$panel[i, ] - marks[[i]]$panel
          !length(more) || any(more < -0.5 | more > (if (try > 4L) Inf else if (marks[[i]]$narrow) 0.5 else 3))
        }, NA)]
        # Names that lean out of one panel take the others' width, which has them
        # lean less, and so on: then each is drawn for the narrowest it had.
        for (i in moved) draw_for(i, if (try > 4L) c(least_wide[i], size$panel[i, 2L]) else size$panel[i, ])
        for (i in put_in) if (abs((now <- max(0, planned[i] - size$whole[i, 1L])) - frame[i]) > 0.5) {
          frame[i] <- now
          was <- attr(plots[[i]], "sandhill_words")$lines
          plots[[i]] <- framed(attr(plots[[i]], "sandhill_framed")(now))
          more <- attr(plots[[i]], "sandhill_words")$lines
          if (!identical(more, was)) {
            named[i] <- 72 * attr(plots[[i]], "sandhill_least")[[if (more > was) "least" else "named"]]
            moved <- c(moved, i)
          }
        }
        short <- vapply(seq_along(plots), function(i) max(0, in_rows[i] * (marks[[i]]$least - size$panel[i, 2L]), named[i] - size$whole[i, 2L], na.rm = TRUE), numeric(1))
        grow <- vapply(seq_along(row_h), function(k) max(short[rows == k]), numeric(1))
        grow[grow < 0.5] <- 0
        if (!length(moved) && !any(grow > 0)) break
        if (any(grow > 0)) {
          row_h <- size$row + grow
          total <- total + sum(grow) / 72 * 25.4
          height <- height + grow[rows] / 72 * 25.4
          for (i in marked[grow[rows[marked]] > 0]) draw_for(i, size$panel[i, ] + c(0, grow[rows[i]] / in_rows[i]))
        }
        pg <- joined()
      }
      list(pg = pg, plots = plots, marks = marks, height = height, total = total)
    }
    in_rows <- rep(1L, length(plots))
    page_is <- laid_out(in_rows)
    # Where a figure's place is too narrow for its measures in one row, they
    # stand in two, and its row of the page is as high as they need: as in the
    # figure itself, unless a word is cut there too.
    cut_in <- function(m) isTRUE(m$narrow) || isTRUE(m$cut) || isTRUE(m$over)
    in_one <- page_is$marks
    two <- which(vapply(in_one, function(m) cut_in(m) && isTRUE(m$measures > 1L), NA))
    if (length(two)) {
      in_rows[two] <- 2L
      now <- laid_out(in_rows)
      still <- two[vapply(now$marks[two], cut_in, NA)]
      in_rows[still] <- 1L
      page_is <- if (!length(still)) now else if (any(in_rows > 1L)) laid_out(in_rows) else page_is
    }
    pg <- page_is$pg
    plots <- page_is$plots
    marks <- page_is$marks
    height <- page_is$height
    total <- page_is$total
    versions <- c(versions, patchwork = as.character(utils::packageVersion("patchwork")))
    if (!is.null(page$sandhill) && !"Sandhill" %in% names(versions)) versions <- c(versions, Sandhill = page$sandhill)
    figures <- list()
    if (!is.null(page$figure)) {
      f <- page$figure
      f$width <- width / 25.4
      f$height <- total / 25.4
      sandhill_compare$draw(pg, f)
      figures <- list(list(file = f$relative %||% f$file, label = f$label %||% "Figure page"))
    }
    checks <- data.frame(kind = character(), level = character(), text = character(), stringsAsFactors = FALSE)
    add <- function(kind, level, text) checks <<- rbind(checks, data.frame(kind = kind, level = level, text = text, stringsAsFactors = FALSE))
    # An axis's typed end cuts what lies outside it, as in the figure itself,
    # and the legend says so to its reader.
    ended <- which(vapply(plots, function(p) !is.null(attr(p, "sandhill_drawn")$ends), NA))
    size <- if (length(ended)) panel_sizes(pg, at, width / 25.4 * 72, total / 25.4 * 72)
    for (i in seq_along(plots)) {
      cut <- if (i %in% ended && !is.null(size)) sandhill_compare$cut_off(plots[[i]], NULL, size$panel[i, ])
      caption[i] <- trimws(paste(c(caption[i], sandhill_compare$cut_words(cut)), collapse = " "))
      for (said in sandhill_compare$as_drawn(plots[[i]], cut)) add("cut", "warn", sprintf("Panel %s: %s", tags[i], sub("^This axis", "its axis", said)))
    }
    # No height helps a panel narrower than a p-value or a measure's name,
    # whose edges cut them, or than its groups' names side by side.
    for (i in which(vapply(marks, function(m) isTRUE(m$narrow) || isTRUE(m$cut) || isTRUE(m$over), NA))) {
      m <- marks[[i]]
      ways <- c(if (at[[i]][["from"]] > 1L || at[[i]][["to"]] < cols) c("give it the whole width", "use fewer columns") else
                  c(if (width < 183) "make the page wider", if (pt > 5) "make the text smaller"),
                if (!m$cut && !m$over && !identical(panels[[i]]$spec$options$marks, "stars")) "mark it with stars")
      k <- length(ways)
      add("narrow", "warn", paste0(sprintf("Panel %s is too narrow for its %s", tags[i], sandhill_compare$too_narrow(m$narrow, m$cut, m$over)), if (k) ": ",
                                   paste(ways[-k], collapse = ", "), if (k > 1L) " or ", ways[k], "."))
    }
    for (i in which(in_rows > 1L)) {
      m <- in_one[[i]]
      add("rows", "ok", sprintf("Panel %s has its measures in two rows: one would be too narrow for its %s.", tags[i],
                                sandhill_compare$in_short(sandhill_compare$too_narrow(m$narrow, m$cut, m$over))))
    }
    if (total > page_depth) add("depth", "warn", sprintf(
      "The page is %s mm tall, more than a journal's page (%d mm): use three columns, fewer panels, or a panel across the width for a wide figure.",
      num(total), page_depth))
    if (pt < 5 || pt > 7) add("text", "warn", sprintf("Every word is %s pt: Nature asks 5 to 7 pt.", format(pt)))
    else add("text", "ok", sprintf("Every word is %s pt and each letter %d pt, in all %d panels: Nature asks 5 to 7 pt, its letters 8 pt.",
                                   format(pt), letter_pt, length(plots)))
    add("size", "ok", sprintf("%s by %s mm%s.", num(width), num(total), if (total <= page_depth) sprintf(", inside a page's %d mm", page_depth) else ""))
    add("again", "ok", "Each panel is drawn again from its table's latest result at its place's size; nothing is shrunk or stretched.")
    add("legend", "ok", "The lines under the figures are left off the page: Script and Methods… gives them as the figure's legend.")
    legend <- paste0(paste(sprintf("%s, %s.%s", tags[seq_along(plots)], label, ifelse(nzchar(caption), paste0(" ", sub("\\.\\s*$", "", caption)), "")),
                           collapse = "; "), ".", if (!is.null(sandhill_font$said())) paste0(" ", sandhill_font$said()))
    methods <- paste0(sprintf("The figure's %d panels were drawn by Sandhill at their sizes on a page %s mm wide and %s mm tall, every word at %s pt, and put together with patchwork. ",
                              length(plots), num(width), num(total), format(pt)),
                      paste(sprintf("%s %s", names(versions), versions), collapse = "; "), ".")
    list(can_draw = TRUE, why = "", width_mm = width, height_mm = total, legend = legend, methods = methods,
         panels = data.frame(letter = tags[seq_along(plots)], label = label, caption = caption, height_mm = height,
                             stringsAsFactors = FALSE),
         checks = checks[order(checks$level != "warn"), , drop = FALSE], figures = figures, versions = as.list(versions))
  }

  list(run = run)
})

# For scripts: a figure page, as Script and Methods… writes it:
# the page's request (each panel's own) read from its JSON.
figure_page <- function(page, file = NULL, dpi = 600) {
  if (is.character(page)) page <- jsonlite::fromJSON(page, simplifyVector = FALSE)
  if (!is.null(file)) page$figure <- list(file = file, format = tolower(tools::file_ext(file)), dpi = dpi)
  result <- sandhill_page$run(page)
  message(if (isTRUE(result$can_draw)) result$legend else result$why)
  invisible(result)
}

# For scripts: Compare Groups with named arguments, as Script and
# Methods… writes them. It writes into results/redrawn/ unless
# told otherwise, never over what Sandhill saved.
compare_groups <- function(table, groups = NULL, one_row_is = "sample", compare_with = NULL, compare_as = "differences",
                           test = NULL, comparisons = NULL, left_out = NULL, row_names = TRUE, values_name = NULL, unit = NULL,
                           kind = "dots", bar = "95% interval", marks = "p", colours = NULL, text_size = 13, axis = "even",
                           axis_name = NULL, title = NULL, caption = TRUE, join = TRUE, dot_size = "medium",
                           line_at = NULL, marks_below_0.05_only = FALSE, axis_from = NULL, axis_to = NULL,
                           order = "table", names = NULL, measures = NULL, group_column = NULL, block_column = NULL,
                           two_things = NULL, each_repeat_is = NULL, compare_inside = "rows", as_groups = NULL,
                           output = "results/redrawn",
                           file = NULL, width_mm = 89, height_mm = NULL, dpi = 600) {
  every <- identical(compare_with, "every pair")
  s <- list(table = table, groups = groups, row_names = row_names, one_row_is = one_row_is,
            compare = if (every) "every pair" else if (is.list(compare_with)) "pairs" else "control",
            control = if (is.character(compare_with) && !every) compare_with else NULL,
            pairs = if (is.list(compare_with)) compare_with else NULL, compare_as = compare_as,
            test = if (identical(test, "default")) NULL else test, correction = comparisons, left_out = left_out,
            values_name = values_name, unit = unit, output = output, measures = measures, group_column = group_column,
            block_column = block_column, repeat_is = each_repeat_is, inside = compare_inside, as_groups = as_groups,
            row_name = two_things[1L], column_name = two_things[2L],
            options = list(kind = kind, bar = switch(bar, "SD" = "sd", "SEM" = "sem", "ci"), marks = marks, colours = colours,
                           text_size = text_size, axis = axis, axis_name = axis_name, title = title, caption = caption, join = join,
                           dot_size = dot_size, line_at = line_at, significant_only = marks_below_0.05_only,
                           axis_from = axis_from, axis_to = axis_to, order = order, names = names))
  # Without a height, several measures stand in two rows, and the figure is as
  # high as they need, where one row would cut a p-value or a name.
  if (!is.null(file)) s$figure <- list(file = file, format = tolower(tools::file_ext(file)), width = width_mm / 25.4,
                                       height = (if (!is.null(height_mm)) height_mm else if (length(measures) > 1L) 80 else 70) / 25.4,
                                       grows = is.null(height_mm), dpi = dpi)
  result <- sandhill_compare$run(s)
  if (!result$can_test) message(result$why) else message(paste(c(result$sentence, result$drawn$rows), collapse = "\n"))
  invisible(result)
}

# For scripts: an X and Y table's line, curve or standard curve with named
# arguments, as Script and Methods… writes them. It writes into
# results/redrawn/ unless told otherwise, never over what Sandhill saved.
fit_xy <- function(table, kind = "curve", x_column = 0, names_column = NULL, header_lines = 1, series = NULL,
                   each_repeat_is = "experiment", curve = NULL, bottom_fixed_at = NULL, top_fixed_at = NULL, fit = "each",
                   compare = "ic50", correlation = "pearson", weights = "equal", dilution = NULL, x_name = NULL, x_unit = NULL, row_word = NULL, rows_word = NULL,
                   values_name = NULL, unit = NULL, left_out = NULL, colours = NULL, text_size = 13, title = NULL,
                   axis_name = NULL, caption = TRUE, dot_size = "medium", output = "results/redrawn", file = NULL,
                   width_mm = 120, height_mm = 90, dpi = 600) {
  s <- list(table = table, values_name = values_name, unit = unit, left_out = left_out, output = output,
            xy = list(kind = kind, x_column = x_column, names_column = names_column, header_lines = header_lines, series = series,
                      repeat_is = each_repeat_is, model = curve, fix_bottom = bottom_fixed_at, fix_top = top_fixed_at,
                      combine = fit, compare = compare, correlation = correlation, weights = weights, dilution = dilution, x_name = x_name, x_unit = x_unit,
                      row_word = row_word, rows_word = rows_word),
            options = list(colours = colours, text_size = text_size, title = title, axis_name = axis_name, caption = caption,
                           dot_size = dot_size))
  if (!is.null(file)) s$figure <- list(file = file, format = tolower(tools::file_ext(file)), width = width_mm / 25.4,
                                       height = height_mm / 25.4, dpi = dpi)
  result <- sandhill_compare$run(s)
  if (!result$can_test) message(result$why) else message(result$sentence)
  invisible(result)
}

# For scripts: a table of times to an event compared, with named arguments,
# as Script and Methods… writes them. It writes into
# results/redrawn/ unless told otherwise, never over what Sandhill saved.
compare_survival <- function(table, time_column = 0, event_column = 1, event_value = "1", group_column = NULL, names_column = NULL,
                             layout = "rows", groups = NULL, test = "logrank", hazard_ratio = "cox", three_or_more = "pairs",
                             strata_column = NULL, strata_name = NULL, time_name = NULL, time_unit = NULL, event_name = NULL,
                             event_word = NULL, without_word = NULL, events_word = NULL, person_word = NULL, people_word = NULL,
                             group_name = NULL, on_words = FALSE, y_name = NULL, left_out = NULL, colours = NULL, text_size = 13,
                             title = NULL, axis_name = NULL, caption = TRUE, output = "results/redrawn", file = NULL,
                             width_mm = 120, height_mm = 100, dpi = 600) {
  s <- list(table = table, left_out = left_out, output = output,
            survival = list(layout = layout, time_column = time_column, event_column = event_column, event_value = event_value,
                            group_column = group_column, names_column = names_column, groups = groups, test = test,
                            hazard = hazard_ratio, three = three_or_more, strata_column = strata_column, strata_name = strata_name,
                            time_name = time_name, time_unit = time_unit, event_name = event_name, event_word = event_word,
                            without_word = without_word, events_word = events_word, person_word = person_word, people_word = people_word,
                            group_name = group_name, on_words = on_words, y_name = y_name),
            options = list(colours = colours, text_size = text_size, title = title, axis_name = axis_name, caption = caption))
  if (!is.null(file)) s$figure <- list(file = file, format = tolower(tools::file_ext(file)), width = width_mm / 25.4,
                                       height = height_mm / 25.4, dpi = dpi)
  result <- sandhill_compare$run(s)
  if (!result$can_test) message(result$why) else message(result$sentence)
  invisible(result)
}

# For scripts: a table of counts tested, with named arguments, as Script
# and Methods… writes them.
test_counts <- function(table, layout = "counts", rows = NULL, columns = NULL, row_column = NULL, column_column = NULL,
                        each_count_is = "person", compare_with = NULL, test = NULL, three_or_more = "pairs", ordered = FALSE,
                        rows_name = NULL, rows_plural = NULL, rows_word = NULL, columns_name = NULL, columns_plural = NULL,
                        count_word = NULL, count_word_one = NULL, outcome = NULL, colours = NULL, text_size = 13, title = NULL,
                        axis_name = NULL, caption = TRUE, output = "results/redrawn", file = NULL, width_mm = 89, height_mm = 90, dpi = 600) {
  s <- list(table = table, output = output,
            counts = list(layout = layout, rows = rows, columns = columns, row_column = row_column, column_column = column_column,
                          each_is = each_count_is, control = compare_with, test = test, three = three_or_more, ordered = ordered,
                          rows_name = rows_name, rows_plural = rows_plural, rows_word = rows_word, columns_name = columns_name,
                          columns_plural = columns_plural, count_word = count_word, count_word_one = count_word_one, outcome = outcome),
            options = list(colours = colours, text_size = text_size, title = title, axis_name = axis_name, caption = caption))
  if (!is.null(file)) s$figure <- list(file = file, format = tolower(tools::file_ext(file)), width = width_mm / 25.4,
                                       height = height_mm / 25.4, dpi = dpi)
  result <- sandhill_compare$run(s)
  if (!result$can_test) message(result$why) else message(result$sentence)
  invisible(result)
}
