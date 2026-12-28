# The gate for moving the image Guide's Compare groups onto the engine
# (docs/design/stats-graphs-plan.md, phase 2; Q1073, Q1085). Sourced after
# quick.R (with stats.R) and the image Guide's compare.R; writes every
# design's tests to the file named by `gate_out`.
#
# The data: 12 coverslips of 3 groups in 4 experiments (one of each group
# in each), 3 fields each, 2 shares of positive cells, and a second sample
# factor for the two-way test. Every number comes from the formulas below
# (no random numbers), so main's compare.R and the engine see the same.

gate_theme <- function(...) ggplot2::theme_classic()
gate_palette <- function(g) {
  levels <- levels(factor(g))
  stats::setNames(c("#E64B35", "#4DBBD5", "#00A087", "#3C5488")[seq_along(levels)], levels)
}

groups <- c("A", "B", "C")
design <- list()
fields <- "field,sample,measure,numerator,denominator,value,cells"
for (i in 1:12) {
  g <- groups[(i - 1L) %% 3L + 1L]
  block <- (i - 1L) %/% 3L + 1L
  design[[i]] <- list(sample = sprintf("S%02d", i), group = g, pair = sprintf("Block-%d", block),
                      second = if (block %% 2L == 1L) "X" else "Y")
  for (m in 1:2) {
    base <- c(A = 0.18, B = 0.34, C = 0.22)[[g]] + (m - 1) * c(A = 0.05, B = 0.21, C = 0.02)[[g]]
    for (fld in 1:3) {
      p <- base + 0.03 * sin(block * 1.7 + m) + 0.025 * cos(i * 2.3 + fld * 1.1 + m)
      num <- round(200 * p)
      fields <- c(fields, sprintf("F%02d-%d,%s,positive_%d,%d,200,%.6f,200", i, fld, design[[i]]$sample, m, num, num / 200))
    }
  }
}
writeLines(fields, "gate-fields.csv")
writeLines("field,sample,role,excluded", "gate-cells.csv")

run_design <- function(test, pairs = list(), samples = design) {
  dir.create("gate-plots", showWarnings = FALSE)
  out <- tempfile("gate-tables")
  dir.create(out)
  # The saved description follows the figure, including a comparison
  # with no brackets (rank sum) even when marks were requested.
  option <- switch(test,
    blocked = list(bar = "sd", marks = "stars"),
    paired = list(bar = "sem", marks = "none"),
    automatic = if (length(pairs)) list(significant_only = TRUE) else list(),
    rank_sum = list(significant_only = TRUE),
    list())
  request <- list(action = "compare_image_groups", samples = samples,
                  comparison = list(test = test, figure = option, reference = "A", pairs = pairs,
                                    pair_factor = if (test %in% c("paired", "blocked")) "pair" else NULL),
                  cells = "gate-cells.csv", fields = "gate-fields.csv", plots = "gate-plots", output = out,
                  prefix = paste0("gate-", test), labels = list(positive_1 = "Marker 1", positive_2 = "Marker 2"))
  r <- sandhill_image_compare(request, gate_theme, gate_palette, NULL)
  want <- switch(test,
    blocked = "their SD. Brackets show stars.",
    paired = "their SEM. No comparison brackets are shown.",
    automatic = if (length(pairs)) "Brackets show p-values only for comparisons below p = 0.05." else "Brackets show p-values.",
    rank_sum = "their 95% confidence intervals. No comparison brackets are shown.",
    "their 95% confidence intervals. Brackets show p-values.")
  if (!endsWith(r$plot_methods, want)) stop(test, ": ", r$plot_methods)
  t <- r$tests
  t$comparison <- gsub(" minus ", " - ", t$comparison)
  t[, c("measure", "test", "comparison", "p_value", "difference", "ci_low", "ci_high")]
}

two <- Filter(function(d) d$group %in% c("A", "B"), design)
gate <- list(
  automatic = run_design("automatic"),
  every_pair = run_design("automatic", list(c("A", "B"), c("A", "C"), c("B", "C"))),
  blocked = run_design("blocked"),
  two_groups = run_design("automatic", samples = two),
  paired = run_design("paired", samples = two),
  rank_sum = run_design("rank_sum", samples = two),
  two_way = run_design("two_way")
)
jsonlite::write_json(gate, gate_out, digits = NA, na = "null", auto_unbox = TRUE)
