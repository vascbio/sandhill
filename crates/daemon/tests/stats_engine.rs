//! The statistics engine for groups (`assets/quick/stats.R`, phase 0 of
//! `docs/design/stats-graphs-plan.md`) against the answers written before
//! it (`tests/fixtures/stats-known-answers.json`), against the image
//! Guide's `compare.R` on the same tables, and run after run.
//!
//! Needs an isolated test Rscript in `SANDHILL_TEST_RSCRIPT` with
//! jsonlite; the comparison with `compare.R` also needs ggplot2, emmeans
//! and multcomp. Skips with a message when they are missing.

mod common;

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

const STATS: &str = include_str!("../assets/quick/stats.R");
const COMPARE: &str = include_str!("../assets/quick/images/compare.R");

/// Runs every known answer, then the same table twenty times after other
/// random numbers: one row per answer, and whether the runs agreed and
/// left the session's random numbers alone.
const KNOWN: &str = r##"
args <- commandArgs(TRUE)
fixture <- jsonlite::fromJSON(args[[1L]], simplifyVector = FALSE)
flip <- c(estimate = -1, statistic = -1, statistic_squared = 1, ci_low = -1, ci_high = -1)
answers <- list()
for (case in fixture$cases) {
  design <- case$design
  design$groups <- unlist(design$groups)
  result <- if (!is.null(case$p_values)) {
    list(adjusted = sandhill_stats$adjust(unlist(case$p_values), design$correction))
  } else if (!is.null(case$spread_limits)) {
    # Hartley's table: each row "k groups, d df".
    limits <- lapply(case$spread_limits, function(l) sandhill_stats$spread_limit(rep(l$df, l$groups)))
    list(limits = stats::setNames(unlist(limits), vapply(case$spread_limits, function(l)
      sprintf("%d groups, %d df", as.integer(l$groups), as.integer(l$df)), "")))
  } else sandhill_stats$compare_groups(lapply(case$data, unlist), design)
  for (a in case$answers) {
    field <- a$field
    got <- NA_real_
    if (!is.null(result$limits)) {
      got <- result$limits[[a$row]]
    } else if (!is.null(result$adjusted)) {
      got <- result$adjusted[as.integer(a$row)]
    } else if (a$row == "overall") {
      got <- result$overall[[field]][1L]
    } else if (a$row %in% result$groups$group) {
      got <- result$groups[[field]][result$groups$group == a$row]
    } else {
      cmp <- result$comparisons
      name <- if (field == "statistic_squared") "statistic" else field
      at <- match(a$row, cmp$comparison)
      sign <- 1
      if (is.na(at)) {
        # The source's "A - B" is the engine's "B - A" turned round.
        parts <- strsplit(a$row, " - ", fixed = TRUE)[[1L]]
        at <- match(paste(parts[2L], "-", parts[1L]), cmp$comparison)
        if (name %in% c("ci_low", "ci_high")) name <- setdiff(c("ci_low", "ci_high"), name)
        sign <- if (field %in% names(flip)) flip[[field]] else 1
      }
      if (!is.na(at)) got <- sign * cmp[[name]][at]
      if (field == "statistic_squared") got <- got^2
    }
    answers[[length(answers) + 1L]] <- list(case = case$id, row = a$row, field = field,
      printed = a$printed, got = got, tolerance = a$tolerance, below = isTRUE(a$below))
  }
}
recovery <- lapply(Filter(function(c) c$id == "dunnett-recovery-less", fixture$cases)[[1L]]$data, unlist)
untouched <- TRUE
runs <- vapply(1:20, function(i) {
  set.seed(i)
  invisible(stats::runif(7L * i))
  before <- .Random.seed
  r <- sandhill_stats$compare_groups(recovery, list(groups = c("b0", "b1", "b2", "b3"), compare = "control"))
  if (!identical(before, .Random.seed)) untouched <<- FALSE
  with(r$comparisons, c(p_adjusted, ci_low, ci_high))
}, numeric(9))
jsonlite::write_json(list(answers = answers,
  same_every_run = all(apply(runs, 1L, function(x) length(unique(x)) == 1L)), untouched = untouched),
  "known.json", auto_unbox = TRUE, digits = NA, na = "null")
"##;

/// Each table through `compare.R` (each sample two fields whose pooled
/// value is the table's) and through the engine: one row per comparison.
const AGAINST: &str = r##"
args <- commandArgs(TRUE)
fixture <- jsonlite::fromJSON(args[[1L]], simplifyVector = FALSE)
theme <- function(legend = "bottom", ...) ggplot2::theme_classic() + ggplot2::theme(legend.position = legend)
palette <- function(groups) {
  lv <- if (is.factor(groups)) levels(groups) else unique(groups)
  stats::setNames(grDevices::hcl.colors(length(lv), "Dark 3"), lv)
}
through_compare <- function(v, groups, test, pairs, dir) {
  dir.create(dir)
  for (sub in c("plots", "out")) dir.create(file.path(dir, sub))
  sample <- if (!is.null(v$block)) paste0(v$group, "@", v$block) else paste0("s", seq_along(v$value))
  utils::write.csv(data.frame(field = c(paste0(sample, "-1"), paste0(sample, "-2")), sample = rep(sample, 2L),
    measure = "m1", numerator = rep(v$value, 2L), denominator = 1, value = rep(v$value, 2L), cells = 100),
    file.path(dir, "fields.csv"), row.names = FALSE)
  writeLines("field,sample,role,excluded", file.path(dir, "cells.csv"))
  design <- lapply(order(match(v$group, groups)), function(i) list(sample = sample[i], group = v$group[i],
    pair = if (is.null(v$block)) "" else v$block[i], second = ""))
  s <- list(samples = design, fields = file.path(dir, "fields.csv"), cells = file.path(dir, "cells.csv"),
            plots = file.path(dir, "plots"), output = file.path(dir, "out"), prefix = "t",
            labels = list(m1 = "Value"), comparison = list(test = test, pairs = pairs))
  suppressWarnings(sandhill_image_compare(s, theme, palette))$tests
}
cases <- list(
  list("welch-generated", c("y", "x"), "automatic", list(compare = "control")),
  list("paired-sleep", c("2", "1"), "paired", list(compare = "control", one_row_is = "experiment")),
  list("wilcoxon-signed-rank-hamilton", c("second", "first"), "rank_sum",
       list(compare = "control", one_row_is = "experiment", test = "wilcoxon")),
  list("mann-whitney-chorioamnion", c("early", "term"), "rank_sum", list(compare = "control", test = "mann_whitney")),
  list("dunnett-recovery-less", c("b0", "b1", "b2", "b3"), "automatic", list(compare = "control")),
  list("kruskal-mucociliary", c("1", "2", "3"), "automatic", list(compare = "control")),
  list("tukey-nist-handbook", c("1", "2", "3", "4"), "automatic", list(compare = "control")),
  list("tukey-nist-handbook", c("1", "2", "3", "4"), "tukey", list(compare = "every pair")),
  list("blocked-selfesteem", c("t1", "t2", "t3"), "blocked", list(compare = "control", one_row_is = "experiment")),
  list("friedman-rounding", c("Round Out", "Narrow Angle", "Wide Angle"), "blocked",
       list(compare = "control", one_row_is = "experiment")))
rows <- list()
for (i in seq_along(cases)) {
  k <- cases[[i]]
  v <- lapply(Filter(function(c) c$id == k[[1L]], fixture$cases)[[1L]]$data, unlist)
  groups <- k[[2L]]
  # emmeans names numbered groups "group2", and compare.R matches pairs by that name.
  pairs <- list()
  if (k[[3L]] == "tukey") for (b in 2:length(groups)) for (a in seq_len(b - 1L))
    pairs[[length(pairs) + 1L]] <- list(paste0("group", groups[a]), paste0("group", groups[b]))
  theirs <- through_compare(v, groups, if (k[[3L]] == "tukey") "automatic" else k[[3L]], pairs, paste0("case", i))
  mine <- sandhill_stats$compare_groups(v, c(k[[4L]], list(groups = groups)))
  overall <- theirs[theirs$comparison == "" & theirs$test != "No test", , drop = FALSE]
  if (nrow(overall) && nrow(mine$overall)) rows[[length(rows) + 1L]] <- list(case = k[[1L]],
    test = overall$test[1L], what = "p", theirs = overall$p_value[1L], mine = mine$overall$p[1L])
  for (j in which(theirs$comparison != "")) {
    label <- gsub("(^|- )group", "\\1", sub(" minus ", " - ", theirs$comparison[j]))
    at <- match(label, mine$comparisons$comparison)
    for (what in c("p", "difference", "ci_low", "ci_high")) {
      th <- theirs[[c(p = "p_value", difference = "difference", ci_low = "ci_low", ci_high = "ci_high")[[what]]]][j]
      mi <- mine$comparisons[[c(p = "p_adjusted", difference = "estimate", ci_low = "ci_low", ci_high = "ci_high")[[what]]]][at]
      if (is.finite(th)) rows[[length(rows) + 1L]] <- list(case = k[[1L]], test = theirs$test[j],
        what = paste(label, what), theirs = th, mine = if (is.na(at)) NA_real_ else mi)
    }
  }
}
jsonlite::write_json(rows, "against.json", auto_unbox = TRUE, digits = NA, na = "null")
"##;

fn has(rscript: &Path, packages: &[&str]) -> bool {
    let check = format!(
        "quit(status = if (all(vapply(c({}), requireNamespace, logical(1), quietly = TRUE))) 0 else 1)",
        packages
            .iter()
            .map(|p| format!("'{p}'"))
            .collect::<Vec<_>>()
            .join(",")
    );
    Command::new(rscript)
        .args(["--vanilla", "-e", &check])
        .status()
        .is_ok_and(|s| s.success())
}

fn run(rscript: &Path, dir: &Path, driver: &str, out: &str) -> Value {
    let script = dir.join("driver.R");
    fs::write(&script, [COMPARE, STATS, driver].join("\n")).unwrap();
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/stats-known-answers.json");
    let process = Command::new(rscript)
        .current_dir(dir)
        .arg("--vanilla")
        .arg(&script)
        .arg(&fixture)
        .output()
        .unwrap();
    assert!(
        process.status.success(),
        "{}",
        String::from_utf8_lossy(&process.stderr)
    );
    serde_json::from_slice(&fs::read(dir.join(out)).unwrap()).unwrap()
}

#[test]
fn the_engine_meets_the_known_answers_and_compare_r() {
    let Some(rscript) = std::env::var_os("SANDHILL_TEST_RSCRIPT") else {
        eprintln!(
            "skipping the statistics engine: choose an isolated test Rscript with SANDHILL_TEST_RSCRIPT"
        );
        return;
    };
    let rscript = Path::new(&rscript);
    if !has(rscript, &["jsonlite"]) {
        eprintln!("skipping the statistics engine: the test R lacks jsonlite");
        return;
    }
    let dir = common::tempdir().unwrap();

    let known = run(rscript, dir.path(), KNOWN, "known.json");
    let answers = known["answers"].as_array().unwrap();
    assert!(answers.len() > 100, "{} answers", answers.len());
    let missed: Vec<String> = answers
        .iter()
        .filter(|a| {
            let printed: f64 = a["printed"].as_str().unwrap().parse().unwrap();
            let Some(got) = a["got"].as_f64() else {
                return true;
            };
            if a["below"] == true {
                return got >= printed;
            }
            (got - printed).abs() > a["tolerance"].as_f64().unwrap() + 1e-12
        })
        .map(|a| {
            format!(
                "{} {} {}: printed {}, got {}",
                a["case"], a["row"], a["field"], a["printed"], a["got"]
            )
        })
        .collect();
    assert!(
        missed.is_empty(),
        "outside the tolerance:\n{}",
        missed.join("\n")
    );
    // The same p every run, and the session's random numbers left alone.
    assert_eq!(known["same_every_run"], true);
    assert_eq!(known["untouched"], true);

    if !has(rscript, &["ggplot2", "emmeans", "multcomp"]) {
        eprintln!(
            "skipping the comparison with compare.R: the test R lacks ggplot2, emmeans or multcomp"
        );
        return;
    }
    let rows = run(rscript, dir.path(), AGAINST, "against.json");
    let rows = rows.as_array().unwrap();
    assert!(rows.len() > 40, "{} rows", rows.len());
    for row in rows {
        let (theirs, mine) = (row["theirs"].as_f64().unwrap(), row["mine"].as_f64());
        let mine = mine.unwrap_or_else(|| panic!("no row in the engine for {row}"));
        // compare.R takes Dunnett's p and intervals from mvtnorm's random
        // method at its default error (0.001); the engine's are exact.
        // Everything else is the same arithmetic, digit for digit.
        let allowed = if row["test"] == "Dunnett" {
            if row["what"].as_str().unwrap().ends_with(" p") {
                1e-3
            } else {
                2e-3
            }
        } else {
            1e-9
        };
        assert!(
            (theirs - mine).abs() <= allowed,
            "{row}: compare.R {theirs}, the engine {mine}"
        );
    }
}
