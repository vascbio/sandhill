//! RT-qPCR's Compare groups and figures in real R
//! (`docs/design/western-qpcr-plan.md`, sections 14 and 15;
//! `assets/quick/qpcr.R`): small made-up tables whose answers were worked
//! out beforehand, each sample one value, Holm across every comparison,
//! no fold change for a group where the target wasn't detected, and every
//! figure drawn with and without its options. Skips (and says so) without
//! R or the packages the step uses. Juanjose's own R packages are never
//! read: the user and site libraries (Homebrew's site library holds his
//! packages) point at an empty folder, so the packages come only from a
//! private test library named by `R_LIBS`, or from `SANDHILL_TEST_RSCRIPT`'s
//! own R.

use crate::common;

use sandhill_proto::skips;
use std::path::{Path, PathBuf};
use std::process::Command;

fn rscript() -> PathBuf {
    std::env::var_os("SANDHILL_TEST_RSCRIPT").map_or_else(
        || {
            if Path::new("/opt/homebrew/bin/Rscript").is_file() {
                PathBuf::from("/opt/homebrew/bin/Rscript")
            } else {
                PathBuf::from("Rscript")
            }
        },
        PathBuf::from,
    )
}

/// Runs `code` after the templates are defined, in `folder`; `None` with
/// a message when R or a package is missing.
pub fn run_r(folder: &Path, code: &str, test: &str) -> Option<String> {
    std::fs::write(folder.join("quick.R"), sandhill_daemon::quick::run::SCRIPT).unwrap();
    let empty = folder.join("no-user-library");
    std::fs::create_dir_all(&empty).unwrap();
    let script = format!(
        "missing <- Filter(function(p) !requireNamespace(p, quietly = TRUE), c(\"ggplot2\", \"jsonlite\"))\n\
         if (length(missing)) {{ cat('MISSING', paste(missing, collapse = ', '), '\\n'); quit(status = 0) }}\n\
         source('quick.R')\n{code}\ncat('DONE\\n')\n"
    );
    std::fs::write(folder.join("test.R"), script).unwrap();
    let out = match Command::new(rscript())
        .arg("--vanilla")
        .arg("test.R")
        .current_dir(folder)
        .env("R_PROFILE_USER", "/dev/null")
        .env("R_ENVIRON_USER", "/dev/null")
        .env("R_LIBS_USER", &empty)
        .env("R_LIBS_SITE", &empty)
        .output()
    {
        Ok(out) => out,
        Err(_) => {
            skips::test(skips::r());
            return None;
        }
    };
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr);
    if common::r_said_missing(&stdout) {
        return None;
    }
    assert!(
        out.status.success() && stdout.contains("DONE"),
        "{test} failed:\n{stdout}\n{stderr}"
    );
    Some(stdout)
}

/// Three groups of three samples; FKBP5 not detected in any Enza sample;
/// KLK3 in two groups only for the Welch test.
const SAMPLES: &str = "sample\tgroup\tblock\ttarget\twells_with_cq\twells\tmean_cq\tefficiency\trelative_log2\treference_genes
V1\tVehicle\t1\tKLK3\t3\t3\t24\t100\t-5.1\tGAPDH
V2\tVehicle\t2\tKLK3\t3\t3\t24\t100\t-4.9\tGAPDH
V3\tVehicle\t3\tKLK3\t3\t3\t24\t100\t-5.0\tGAPDH
R1\tR1881\t1\tKLK3\t3\t3\t19\t100\t0.05\tGAPDH
R2\tR1881\t2\tKLK3\t3\t3\t19\t100\t-0.1\tGAPDH
R3\tR1881\t3\tKLK3\t3\t3\t19\t100\t0.08\tGAPDH
V1\tVehicle\t1\tFKBP5\t3\t3\t27\t100\t-8.0\tGAPDH
V2\tVehicle\t2\tFKBP5\t3\t3\t27\t100\t-8.3\tGAPDH
V3\tVehicle\t3\tFKBP5\t3\t3\t27\t100\t-7.7\tGAPDH
R1\tR1881\t1\tFKBP5\t3\t3\t24\t100\t-4.8\tGAPDH
R2\tR1881\t2\tFKBP5\t3\t3\t24\t100\t-4.6\tGAPDH
R3\tR1881\t3\tFKBP5\t3\t3\t24\t100\t-5.0\tGAPDH
E1\tEnza\t1\tFKBP5\t0\t3\t\t100\t\tGAPDH
E2\tEnza\t2\tFKBP5\t0\t3\t\t100\t\tGAPDH
E3\tEnza\t3\tFKBP5\t0\t3\t\t100\t\tGAPDH
E1\tEnza\t1\tTMPRSS2\t3\t3\t22\t100\t-3.0\tGAPDH
E2\tEnza\t2\tTMPRSS2\t3\t3\t22\t100\t-2.7\tGAPDH
E3\tEnza\t3\tTMPRSS2\t3\t3\t22\t100\t-3.1\tGAPDH
V1\tVehicle\t1\tTMPRSS2\t3\t3\t23\t100\t-4.0\tGAPDH
V2\tVehicle\t2\tTMPRSS2\t3\t3\t23\t100\t-3.9\tGAPDH
V3\tVehicle\t3\tTMPRSS2\t3\t3\t23\t100\t-4.2\tGAPDH
R1\tR1881\t1\tTMPRSS2\t3\t3\t21\t100\t-1.0\tGAPDH
R2\tR1881\t2\tTMPRSS2\t3\t3\t21\t100\t-1.2\tGAPDH
R3\tR1881\t3\tTMPRSS2\t3\t3\t21\t100\t-0.9\tGAPDH
";

const LOAD: &str = r#"
q <- function(request) sandhill_quick(request)
invisible(q(list(action = "load", file = "samples.tsv", name = "qpcr_samples")))
compare <- function(test = "automatic", pairs = list()) q(list(action = "qpcr_compare", table = "qpcr_samples",
  settings = list(output = "qpcr_fold_changes", file = file.path(getwd(), "results", "fold-changes.tsv"),
                  comparison = list(test = test, reference = "Vehicle", pairs = pairs, adjustment = "holm"),
                  group_levels = list("Vehicle", "R1881", "Enza"))))
row <- function(r, target, group) r$facts$rows[r$facts$rows$target == target & r$facts$rows$group == group, ]
"#;

#[test]
fn each_target_is_tested_sample_by_sample_with_holm_across_every_comparison() {
    let dir = common::tempdir().unwrap();
    std::fs::write(dir.path().join("samples.tsv"), SAMPLES).unwrap();
    let code = format!(
        "{LOAD}{}",
        r#"
r <- compare()
rows <- r$facts$rows
# KLK3 has two groups: Welch's t-test, worked out beforehand.
k <- row(r, "KLK3", "R1881")
stopifnot(nrow(k) == 1L, k$test == "Welch's t-test")
stopifnot(abs(k$doublings - 5.01) < 1e-9, abs(k$doublings_low - 4.7871911368) < 1e-8,
          abs(k$doublings_high - 5.2328088632) < 1e-8, abs(k$p - 3.998501e-07) / 3.998501e-07 < 1e-5)
# The fold change and its interval turned back with 2^x: wider above.
stopifnot(abs(k$fold_change - 2^5.01) < 1e-9, abs(k$fold_low - 2^4.7871911368) < 1e-6)
stopifnot(k$fold_high - k$fold_change > k$fold_change - k$fold_low)
# TMPRSS2 has three: ANOVA then each group against Vehicle (Dunnett's).
t <- rows[rows$target == "TMPRSS2", ]
stopifnot(nrow(t) == 2L, all(t$test == "ANOVA, Dunnett"), setequal(t$group, c("R1881", "Enza")))
stopifnot(abs(t$doublings[t$group == "R1881"] - (mean(c(-1.0, -1.2, -0.9)) - mean(c(-4.0, -3.9, -4.2)))) < 1e-9)
# FKBP5 wasn't detected in any Enza sample: no fold change for Enza, a warning.
f <- rows[rows$target == "FKBP5", ]
stopifnot(nrow(f) == 1L, f$group == "R1881")
texts <- vapply(r$facts$checks, function(c) c$text, character(1))
stopifnot(any(grepl("FKBP5 wasn't detected in any sample of Enza: no fold change is given for it.", texts, fixed = TRUE)))
# Holm across every comparison shown, all the targets together.
stopifnot(nrow(rows) == 4L, isTRUE(all.equal(rows$p_adjusted, stats::p.adjust(rows$p, "holm"))))
stopifnot(any(grepl("4 comparisons. Dunnett's test keeps the chance of a false alarm at 5% inside a target, its p the same on every run; Holm's adjustment keeps it at 5% across the 3 targets.", texts, fixed = TRUE)))
# Explore This Table's samples (Q1150): one row a sample, a column for
# each target, each value its fold of Vehicle's mean.
e <- read.delim("results/relative-expression.tsv", check.names = FALSE)
stopifnot(identical(names(e), c("Sample", "Group", "KLK3", "FKBP5", "TMPRSS2")), nrow(e) == 9L,
          identical(r$facts$explore_file, "relative-expression.tsv"),
          abs(mean(log2(e$KLK3[e$Group == "Vehicle"]))) < 1e-12,
          abs(log2(e$KLK3[e$Sample == "R1"]) - (0.05 - mean(c(-5.1, -4.9, -5.0)))) < 1e-12,
          all(is.na(e$FKBP5[e$Group == "Enza"])), length(r$facts$explore_colours) == 3L)
# Explore's engine on that table, as ratios, gives the Guide's numbers.
x <- sandhill_stats$compare_groups(list(value = e$TMPRSS2, group = e$Group, sample = e$Sample),
  list(groups = c("Vehicle", "R1881", "Enza"), control = "Vehicle", compare_as = "ratios", test = "anova"))
g <- rows[rows$target == "TMPRSS2", ]
for (grp in c("R1881", "Enza")) {
  y <- x$comparisons[x$comparisons$group == grp, ]
  stopifnot(abs(log2(y$estimate) - g$doublings[g$group == grp]) < 1e-9,
            abs(y$p_adjusted - g$p[g$group == grp]) < 1e-9)
}
stopifnot(any(grepl("3 samples in each group; the tests use 3 values a group, not 9 wells.", texts, fixed = TRUE)))
# Written for the person, every digit kept, and laid out for Prism.
written <- read.delim("results/fold-changes.tsv")
stopifnot(nrow(written) == 4L, abs(written$doublings[written$target == "KLK3"] - 5.01) < 1e-12)
prism <- read.csv("results/prism/KLK3.csv", check.names = FALSE)
stopifnot(identical(names(prism), c("Vehicle", "R1881")), abs(mean(log2(prism$Vehicle))) < 1e-12)
# The sentence and the methods.
stopifnot(startsWith(r$sentence, "KLK3 is 32 times Vehicle with R1881 (95% interval 28 to 38)"))
stopifnot(grepl("Welch's t-test for two groups", r$facts$methods, fixed = TRUE),
          grepl("with Dunnett's test, its p-values and intervals worked out exactly", r$facts$methods, fixed = TRUE),
          grepl("Holm's method across all 4 comparisons", r$facts$methods, fixed = TRUE))
cat("SENTENCE", r$sentence, "\n")
"#
    );
    let Some(out) = run_r(dir.path(), &code, "qpcr compare") else {
        return;
    };
    assert!(out.contains("SENTENCE KLK3 is 32 times Vehicle"), "{out}");
}

/// Dunnett's p is the same every time and the session's own random
/// numbers are untouched: worked out exactly on the engine, and where a
/// blot's blocks are uneven by a seeded multivariate t that puts the
/// session's random numbers back (stats-graphs-plan, phases 0 and 2).
#[test]
fn dunnetts_p_is_the_same_every_time_and_leaves_the_sessions_random_numbers() {
    let dir = common::tempdir().unwrap();
    std::fs::write(dir.path().join("samples.tsv"), SAMPLES).unwrap();
    let code = format!(
        "{LOAD}{}",
        r#"
set.seed(1); r1 <- compare()
set.seed(99); before <- .Random.seed; r2 <- compare()
stopifnot(identical(.Random.seed, before))
d1 <- r1$facts$rows[r1$facts$rows$target == "TMPRSS2", ]
d2 <- r2$facts$rows[r2$facts$rows$target == "TMPRSS2", ]
stopifnot(all(d1$test == "ANOVA, Dunnett"), identical(d1$p, d2$p),
          identical(d1$doublings_low, d2$doublings_low))
rm(".Random.seed", envir = .GlobalEnv); r3 <- compare()
stopifnot(!exists(".Random.seed", envir = .GlobalEnv, inherits = FALSE),
          identical(r3$facts$rows$p, r1$facts$rows$p))
"#
    );
    run_r(dir.path(), &code, "qpcr Dunnett seed");
}

#[test]
fn matched_samples_take_the_paired_test() {
    let dir = common::tempdir().unwrap();
    // Two groups matched by block: the paired t-test, worked beforehand.
    let table = "sample\tgroup\tblock\ttarget\trelative_log2
a1\tVehicle\tx\tKLK3\t-5.1
a2\tVehicle\ty\tKLK3\t-4.9
a3\tVehicle\tz\tKLK3\t-5.0
b1\tR1881\tx\tKLK3\t-4.0
b2\tR1881\ty\tKLK3\t-3.7
b3\tR1881\tz\tKLK3\t-4.1
";
    std::fs::write(dir.path().join("samples.tsv"), table).unwrap();
    let code = format!(
        "{LOAD}{}",
        r#"
r <- compare("paired")
k <- row(r, "KLK3", "R1881")
stopifnot(k$test == "Paired t-test", abs(k$doublings - 1.0666666667) < 1e-9,
          abs(k$doublings_low - 0.6872083633) < 1e-8, abs(k$p - 6.766632e-03) / 6.766632e-03 < 1e-5)
"#
    );
    run_r(dir.path(), &code, "qpcr paired");
}

#[test]
fn every_figure_is_drawn_with_and_without_its_options() {
    let dir = common::tempdir().unwrap();
    std::fs::write(dir.path().join("samples.tsv"), SAMPLES).unwrap();
    std::fs::write(
        dir.path().join("reference-genes.tsv"),
        "sample\tgroup\tgene\tmean_cq\twells\tused
V1\tVehicle\tGAPDH\t18.3\t3\ttrue
V2\tVehicle\tGAPDH\t18.4\t3\ttrue
R1\tR1881\tGAPDH\t18.2\t3\ttrue
R2\tR1881\tGAPDH\t18.5\t3\ttrue
V1\tVehicle\tTBP\t26.1\t3\ttrue
V2\tVehicle\tTBP\t26.0\t3\ttrue
R1\tR1881\tTBP\t26.2\t3\ttrue
R2\tR1881\tTBP\t26.1\t3\ttrue
",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("stability.tsv"),
        "gene\tmean_cq\tsamples\tm\tused\tmoves\nGAPDH\t18.3\t4\t0.31\ttrue\tfalse\nHPRT1\t24.9\t4\t0.27\ttrue\tfalse\nTBP\t26.1\t4\t0.21\ttrue\tfalse\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("two.tsv"),
        "gene\tmean_cq\tsamples\tm\tused\tmoves\nGAPDH\t18.3\t4\t0.2\ttrue\tfalse\nTBP\t26.1\t4\t0.2\ttrue\tfalse\n",
    )
    .unwrap();
    let code = format!(
        "{LOAD}{}",
        r##"
invisible(compare())
for (name in c("reference-genes", "stability", "two")) {
  invisible(q(list(action = "load", file = paste0(name, ".tsv"), name = paste0("t_", gsub("-", "_", name)))))
}
fig <- function(name) list(figure_directory = file.path(getwd(), "figures"), figure_prefix = "f", figure_name = name,
                           figure_label = name, figure_relative = "results/figures", figure_quiet = TRUE)
dir.create("figures")
s <- list(group_levels = list("Vehicle", "R1881", "Enza"), qpcr = list(reference = "Vehicle", tests = "qpcr_fold_changes"))
draw <- function(plot, table, settings, name) {
  r <- q(c(list(action = "plot", plot = plot, table = table, settings = settings), fig(name)))
  stopifnot(is.null(r$problem), file.exists(file.path("figures", paste0("f-", name, ".png"))))
  r
}
stopifnot(identical(draw("qpcr_by_group", "qpcr_samples", s, "dots")$facts$bars, FALSE))
caption <- function() gsub("\n", " ", ggplot2::last_plot()$labels$caption, fixed = TRUE)
stopifnot(grepl("Line: the geometric mean. Whisker: its 95% interval.", caption(), fixed = TRUE))
bars <- s; bars$efficiency_note <- "Efficiency: 100% assumed for KLK3."; bars$figure <- list(bars = TRUE, text_size = 18, title = "KLK3 and friends")
bars$colours <- list(scheme = "colour_blind", groups = list(list("R1881", "#123456")))
stopifnot(identical(draw("qpcr_by_group", "qpcr_samples", bars, "bars")$facts$bars, TRUE))
stopifnot(grepl("Column: the geometric mean. Whisker: its 95% interval.", caption(), fixed = TRUE))
stopifnot(grepl(bars$efficiency_note, caption(), fixed = TRUE))
draw("qpcr_fold_changes", "qpcr_fold_changes", bars, "forest")
stopifnot(grepl(bars$efficiency_note, caption(), fixed = TRUE))
stopifnot(ggplot2::last_plot()$labels$x == "Fold change against Vehicle")
# Two rows for Enza, each with its own reference, even though Vehicle
# is still the reference of the by-group figure.
qpcr_samples <- subset(qpcr_samples, target == "TMPRSS2")
all_pairs <- compare(pairs = list(c("Vehicle", "R1881"), c("Vehicle", "Enza"), c("R1881", "Enza")))
stopifnot(grepl("times R1881 with Enza", all_pairs$sentence, fixed = TRUE),
          grepl("ANOVA then the pairs chosen", all_pairs$facts$methods, fixed = TRUE),
          !grepl("each group against", all_pairs$facts$methods, fixed = TRUE))
draw("qpcr_fold_changes", "qpcr_fold_changes", s, "pairs")
forest <- ggplot2::last_plot()
stopifnot(forest$labels$x == "Fold change",
          setequal(levels(forest$data$row), paste("TMPRSS2 ·", c("R1881 against Vehicle", "Enza against Vehicle", "Enza against R1881"))))
single <- qpcr_samples[!duplicated(qpcr_samples$group), ]
draw("qpcr_by_group", "single", s, "single")
stopifnot(!grepl("Whisker", caption()))
draw("qpcr_reference_cq", "t_reference_genes", s, "cq")
draw("qpcr_stability", "t_stability", s, "m")
# With two reference genes geNorm's M has no figure of its own.
r <- q(c(list(action = "plot", plot = "qpcr_stability", table = "t_two", settings = s), fig("none")))
stopifnot(!file.exists(file.path("figures", "f-none.png")))
"##
    );
    run_r(dir.path(), &code, "qpcr figures");
}

/// Reads where a figure's text stands: `inside` stops when any of it is cut
/// at the picture's edge, and `readable` when a group's name is missing,
/// not whole, or drawn over another under any of the figure's panels.
const GEOMETRY: &str = r##"
# Every text of the figure drawn last, at the size its file was saved: its
# label, turn and corners in points from the figure's lower left.
texts <- function(file, res = 200) {
  con <- file(file, "rb"); invisible(readBin(con, "raw", 16L))
  pixels <- readBin(con, "integer", 2L, endian = "big"); close(con)
  grDevices::png(tempfile(fileext = ".png"), width = pixels[1L], height = pixels[2L], res = res,
                 type = if (capabilities("cairo")) "cairo" else getOption("bitmapType"))
  on.exit(grDevices::dev.off())
  grid::grid.draw(ggplot2::ggplotGrob(ggplot2::last_plot())); grid::grid.force()
  all <- grid::grid.ls(viewports = TRUE, print = FALSE)
  out <- list()
  for (i in which(all$type == "grobListing")) {
    path <- if (nzchar(all$gPath[i])) paste(all$gPath[i], all$name[i], sep = "::") else all$name[i]
    g <- grid::grid.get(path, strict = TRUE)
    if (!inherits(g, "text")) next
    grid::upViewport(0L)
    if (all$vpPath[i] != "ROOT") grid::downViewport(sub("^ROOT::", "", all$vpPath[i]))
    label <- as.character(g$label); n <- length(label)
    if (!any(nzchar(label))) next
    at <- grid::deviceLoc(rep_len(g$x, n), rep_len(g$y, n))
    at <- 72 * cbind(as.numeric(at$x), as.numeric(at$y))
    for (k in seq_len(n)) {
      one <- grid::textGrob(label[k], gp = g$gp)
      w <- grid::convertWidth(grid::grobWidth(one), "bigpts", valueOnly = TRUE)
      h <- grid::convertHeight(grid::grobHeight(one), "bigpts", valueOnly = TRUE)
      just <- c(rep_len(grid::resolveHJust(g$just, g$hjust), n)[k], rep_len(grid::resolveVJust(g$just, g$vjust), n)[k])
      a <- rep_len(g$rot, n)[k] * pi / 180
      box <- cbind(c(0, 1, 1, 0) * w - just[1L] * w, c(0, 0, 1, 1) * h - just[2L] * h)
      out[[length(out) + 1L]] <- list(where = path, panel = all$vpPath[i], label = label[k], turn = a, at = at[k, ], box = box,
        corners = cbind(at[k, 1L] + box[, 1L] * cos(a) - box[, 2L] * sin(a), at[k, 2L] + box[, 1L] * sin(a) + box[, 2L] * cos(a)))
    }
  }
  list(size = pixels * 72 / res, texts = out)
}
# The groups' names under the figure's panels: all there, whole, none over
# another, and every text of the figure inside it.
# A label as one line again: broken after a space, or after _ or /.
whole <- function(t) gsub("\n", " ", gsub("([_/])\n", "\\1", t$label), fixed = TRUE)
inside <- function(file, res = 200) {
  drawn <- texts(file, res)
  for (t in drawn$texts) {
    kept <- all(t$corners >= -1) && all(t$corners[, 1L] <= drawn$size[1L] + 1) && all(t$corners[, 2L] <= drawn$size[2L] + 1)
    if (!kept) stop(basename(file), ": cut at the edge: ", whole(t))
  }
  drawn$texts
}
readable <- function(file, groups, panels, res = 200) {
  named <- Filter(function(t) grepl("axis-b|axis.text.x", paste(t$where, t$panel)) && whole(t) %in% groups, inside(file, res))
  if (length(named) != length(groups) * panels) stop(basename(file), ": ", length(named), " names of ", length(groups) * panels)
  for (i in seq_along(named)) for (j in seq_len(i - 1L)) {
    a <- named[[i]]; b <- named[[j]]
    stopifnot(identical(a$turn, b$turn))
    # Both in the names' own direction: along it and across it.
    turned <- function(t) { x <- t$at[1L] * cos(-t$turn) - t$at[2L] * sin(-t$turn); y <- t$at[1L] * sin(-t$turn) + t$at[2L] * cos(-t$turn)
                            list(x = range(x + t$box[, 1L]), y = range(y + t$box[, 2L])) }
    p <- turned(a); q <- turned(b)
    over <- min(p$x[2L], q$x[2L]) - max(p$x[1L], q$x[1L]) > 0 && min(p$y[2L], q$y[2L]) - max(p$y[1L], q$y[1L]) > 0
    if (over) stop(basename(file), ": over one another: ", whole(a), " and ", whole(b))
  }
  round(named[[1L]]$turn * 180 / pi)
}
"##;

/// Long group names ran into one another under the figures, or were cut at
/// the picture's edge (Juanjose, 2026-12-22). They stand at an angle, as
/// sample names do in the other Guides' figures, each one whole, at the
/// figure's own size, a paper's and a large text size, in a Western blot's
/// figure too; short names stay as they were.
#[test]
fn long_group_names_stay_whole_and_apart() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{GEOMETRY}{}",
        r##"
q <- function(request) sandhill_quick(request)
dir.create("figures")
draw <- function(plot, table, groups, name, figure = NULL, paper = NULL, measure = NULL) {
  s <- list(group_levels = as.list(groups), qpcr = list(reference = groups[1L]), figure = figure)
  if (!is.null(measure)) s$qpcr$measure <- measure
  r <- q(c(list(action = "plot", plot = plot, table = table, settings = s, figure_directory = file.path(getwd(), "figures"),
                figure_prefix = "f", figure_name = name, figure_label = name, figure_relative = "results/figures",
                figure_quiet = TRUE),
           if (!is.null(paper)) list(figure_width = paper[1L], figure_height = paper[2L], figure_dpi = 300)))
  if (!is.null(r$problem)) stop(r$problem$message)
  file.path("figures", paste0("f-", name, ".png"))
}
targets <- c("PTEN", "PTENP1")
make <- function(groups) {
  wells <- expand.grid(at = 1:3, g = seq_along(groups), t = seq_along(targets))
  up <- wells$g * (wells$t - 1.5) + c(-0.1, 0.05, 0.1)[wells$at]
  tab <- data.frame(sample = paste0("S", wells$g, wells$at), group = groups[wells$g], target = targets[wells$t],
                    gene = targets[wells$t], wells = 3L, relative_log2 = up, mean_cq = 20 - up)
  folds <- expand.grid(g = seq_along(groups)[-1L], t = seq_along(targets))
  folds <- data.frame(target = targets[folds$t], reference = groups[1L], group = groups[folds$g], doublings = folds$g - 1.5)
  folds$doublings_low <- folds$doublings - 0.4; folds$doublings_high <- folds$doublings + 0.4
  assign("made", tab, envir = .GlobalEnv); assign("folds", folds, envir = .GlobalEnv)
}
paper <- c(3.35, 2.5); small <- list(text_size = 7)
long <- list(
  c("siLUC", "siPTEN", "siPTENP1", "siPTEN + siPTENP1", "Untransfected"),
  c("DU145 siPTEN + siPTENP1 R1881 10 nM 48 h", "DU145 siPTEN + siPTENP1 vehicle 48 h", "DU145 siLUC vehicle 48 h"),
  # Alike but for their ends, with no place to break them.
  c("DU145_siPTEN_siPTENP1_vehicle_48h", "DU145_siPTEN_siPTENP1_R1881_48h"))
for (groups in long) {
  make(groups)
  stopifnot(
    readable(draw("qpcr_by_group", "made", groups, "own"), groups, 2L) == 45,
    readable(draw("qpcr_by_group", "made", groups, "large", list(text_size = 20)), groups, 2L) == 45,
    readable(draw("qpcr_by_group", "made", groups, "paper", small, paper), groups, 2L, 300) == 45,
    readable(draw("qpcr_by_group", "made", groups, "blot", measure = "Band ÷ total protein"), groups, 2L) == 45,
    readable(draw("qpcr_reference_cq", "made", groups, "cq"), groups, 2L) == 45)
  for (at in c("own", "large", "paper")) {
    file <- draw("qpcr_fold_changes", "folds", groups, paste0("folds-", at), switch(at, large = list(text_size = 20), paper = small),
                 if (at == "paper") paper)
    said <- vapply(inside(file, if (at == "paper") 300 else 200), whole, "")
    stopifnot(paste(rep(targets, each = length(groups) - 1L), "·", groups[-1L]) %in% said,
              paste("Fold change against", groups[1L]) %in% said)
  }
}
short <- c("Vehicle", "R1881", "Enza")
make(short)
for (plot in c("qpcr_by_group", "qpcr_reference_cq")) {
  file <- draw(plot, "made", short, paste0("short-", plot))
  stopifnot(readable(file, short, 2L) == 0, texts(file)$size == c(1600, 1200) * 72 / 200)
}
stopifnot(is.null(grDevices::dev.list()))
"##
    );
    run_r(dir.path(), &code, "qpcr long group names");
}

/// The note under a figure by group was cut off at its left with one or two
/// targets and the fixed point, in the saved figure too (Juanjose,
/// 2026-12-22): it takes another line where one is too narrow for it, at the
/// figure's own size, a paper's and a large text size, and stays on one
/// where it fits.
#[test]
fn the_note_under_a_figure_by_group_stays_inside_it() {
    let dir = common::tempdir().unwrap();
    let code = format!(
        "{GEOMETRY}{}",
        r##"
q <- function(request) sandhill_quick(request)
dir.create("figures")
note <- function(targets, groups, name, fixed = TRUE, figure = NULL, paper = NULL, bars = FALSE) {
  tab <- expand.grid(block = 1:3, g = seq_along(groups), t = seq_len(targets))
  tab <- data.frame(sample = paste0("S", tab$g, tab$block), group = groups[tab$g], block = tab$block, blot = paste("blot", tab$block),
                    target = c("PSA", "FKBP5", "NKX3-1")[tab$t], relative_log2 = 2 * tab$g + tab$block + 0.1 * (tab$g * tab$block) %% 3)
  assign("made", tab, envir = .GlobalEnv)
  figure <- c(figure, if (bars) list(bars = TRUE))
  r <- q(c(list(action = "plot", plot = "qpcr_by_group", table = "made",
                settings = list(group_levels = as.list(groups), figure = figure,
                                qpcr = list(reference = groups[1L], measure = "Band ÷ total protein", fixed = fixed)),
                figure_directory = file.path(getwd(), "figures"), figure_prefix = "f", figure_name = name, figure_label = name,
                figure_relative = "results/figures", figure_quiet = TRUE),
           if (!is.null(paper)) list(figure_width = paper[1L], figure_height = paper[2L], figure_dpi = 300)))
  if (!is.null(r$problem)) stop(r$problem$message)
  want <- paste0("Dots: 3 experiments. ", if (bars) "Column" else "Line", ": the geometric mean. Whisker: its 95% interval.",
                 if (fixed) paste0(" On each blot the geometric mean of ", groups[1L], " is fixed at 1."))
  drawn <- inside(file.path("figures", paste0("f-", name, ".png")), if (is.null(paper)) 200 else 300)
  said <- Filter(function(t) whole(t) == want, drawn)
  if (length(said) != 1L) stop(name, ": the note isn't whole")
  lengths(strsplit(said[[1L]]$label, "\n", fixed = TRUE))
}
short <- c("Vehicle", "R1881", "Enza")
long <- c("DU145 siPTEN + siPTENP1 vehicle 48 h", "R1881")
small <- list(text_size = 7); large <- list(text_size = 20); paper <- c(3.35, 2.5)
for (targets in 1:3) for (groups in list(short, long)) for (bars in c(FALSE, TRUE)) {
  note(targets, groups, "own", bars = bars)
  note(targets, groups, "large", figure = large, bars = bars)
  note(targets, groups, "paper", figure = small, paper = paper, bars = bars)
  note(targets, groups, "plain-large", fixed = FALSE, figure = large, bars = bars)
  note(targets, groups, "plain-paper", fixed = FALSE, figure = small, paper = paper, bars = bars)
}
# On one line where it fits.
stopifnot(note(1L, short, "fits", fixed = FALSE) == 1, note(3L, short, "fits") == 1, note(1L, short, "folded") == 2)
stopifnot(is.null(grDevices::dev.list()))
"##
    );
    run_r(dir.path(), &code, "qpcr figure note");
}

/// A Western blot's samples (`results/blots/samples.tsv`, phase 4): three
/// blots, each one experiment holding every group, with its own level
/// (0, +3 and -2 doublings). Worked out beforehand: within each blot
/// R1881 is 2.9, 3.0 and 3.1 above Vehicle, Enza 1.0, 1.1 and 1.1.
const BLOT_SAMPLES: &str = "sample\tgroup\tblock\tblot\ttarget\trelative_log2\tlanes\tdivided_by
V1\tVehicle\t1\tblot 1\tPSA\t-5.0\t1\ttotal protein
R1\tR1881\t1\tblot 1\tPSA\t-2.1\t1\ttotal protein
E1\tEnza\t1\tblot 1\tPSA\t-4.0\t1\ttotal protein
V2\tVehicle\t2\tblot 2\tPSA\t-2.0\t1\ttotal protein
R2\tR1881\t2\tblot 2\tPSA\t1.0\t1\ttotal protein
E2\tEnza\t2\tblot 2\tPSA\t-0.9\t1\ttotal protein
V3\tVehicle\t3\tblot 3\tPSA\t-7.1\t2\ttotal protein
R3\tR1881\t3\tblot 3\tPSA\t-4.0\t2\ttotal protein
E3\tEnza\t3\tblot 3\tPSA\t-6.0\t2\ttotal protein
";

const BLOT_LOAD: &str = r#"
q <- function(request) sandhill_quick(request)
invisible(q(list(action = "load", file = "samples.tsv", name = "blot_samples")))
compare <- function(test = "automatic", table = "blot_samples") q(list(action = "qpcr_compare", table = table,
  settings = list(output = "blot_compare", file = file.path(getwd(), "results", "compare.tsv"), blots = TRUE,
                  comparison = list(test = test, reference = "Vehicle", pairs = list(), adjustment = "holm"),
                  group_levels = list("Vehicle", "R1881", "Enza"))))
row <- function(r, group) r$facts$rows[r$facts$rows$group == group, ]
texts <- function(r) vapply(r$facts$checks, function(c) c$text, character(1))
"#;

#[test]
fn blots_are_blocks_and_the_fixed_point_tests_against_one() {
    let dir = common::tempdir().unwrap();
    std::fs::write(dir.path().join("samples.tsv"), BLOT_SAMPLES).unwrap();
    // The same blots without Enza on blot 3, and with Vehicle and R1881 only.
    let missing: String = BLOT_SAMPLES
        .lines()
        .filter(|l| !l.starts_with("E3"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(dir.path().join("missing.tsv"), missing).unwrap();
    let two: String = BLOT_SAMPLES
        .lines()
        .filter(|l| !l.starts_with('E'))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(dir.path().join("two.tsv"), two).unwrap();
    // R1881 exactly three doublings above Vehicle on every blot; then
    // Vehicle and R1881 alone.
    let even = BLOT_SAMPLES
        .replace("\t-2.1\t", "\t-2.0\t")
        .replace("\t-4.0\t2\t", "\t-4.1\t2\t");
    std::fs::write(dir.path().join("even.tsv"), &even).unwrap();
    let even_two: String = even
        .lines()
        .filter(|l| !l.starts_with('E'))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(dir.path().join("even_two.tsv"), even_two).unwrap();
    let code = format!(
        "{BLOT_LOAD}{}",
        r#"
# Each blot a block: the blot's own level is taken out, so the estimates
# are the means of the differences within the blots.
b <- compare("blocked")
stopifnot(all(b$facts$rows$test == "Blocked ANOVA, Dunnett"))
stopifnot(abs(row(b, "R1881")$doublings - 3.0) < 1e-9, abs(row(b, "Enza")$doublings - 3.2 / 3) < 1e-9)
fit <- stats::lm(relative_log2 ~ factor(block) + factor(group, levels = c("Vehicle", "R1881", "Enza")),
                 data = read.delim("samples.tsv"))
stopifnot(abs(stats::coef(fit)[[4L]] - 3.0) < 1e-9)
# Left as they are, the blots' levels swamp the difference: Dunnett's
# interval is far wider than the blocked one.
a <- compare("automatic")
stopifnot(diff(c(row(a, "R1881")$doublings_low, row(a, "R1881")$doublings_high)) >
          10 * diff(c(row(b, "R1881")$doublings_low, row(b, "R1881")$doublings_high)))
# The fixed point: each blot divided by its Vehicle lane, each group's
# log ratios tested against 0 (one-sample t-test).
f <- compare("fixed")
r <- row(f, "R1881")
stopifnot(r$test == "One-sample t-test (fixed point)", abs(r$doublings - 3.0) < 1e-9)
half <- stats::qt(0.975, 2) * 0.1 / sqrt(3)
stopifnot(abs(r$doublings_low - (3 - half)) < 1e-9, abs(r$doublings_high - (3 + half)) < 1e-9)
stopifnot(abs(r$p - stats::t.test(c(2.9, 3.0, 3.1))$p.value) < 1e-12)
stopifnot(any(grepl("each blot is divided by the geometric mean of its Vehicle samples, so the geometric mean for Vehicle is 1 on every blot", texts(f), fixed = TRUE)))
stopifnot(grepl("the fixed point", f$facts$methods, fixed = TRUE))
# A blot's words: experiments and lanes, the p in the sentence.
stopifnot(any(grepl("Each group has 3 experiments; the tests use 3 values a group, not 4 lanes.", texts(b), fixed = TRUE)))
stopifnot(startsWith(b$sentence, "PSA is 8.0 times Vehicle with R1881 (95% interval"),
          grepl(", p ", b$sentence, fixed = TRUE),
          endsWith(b$sentence, "3 experiments in each group; each group against Vehicle, on log2 values."))
stopifnot(grepl("Each protein's band ÷ loading control was compared", b$facts$methods, fixed = TRUE),
          grepl("lanes of one sample averaged first", b$facts$methods, fixed = TRUE))
stopifnot(file.exists("results/compare.tsv"), file.exists("results/prism/PSA.csv"))
# A group missing from one blot can't be compared through blocks.
invisible(q(list(action = "load", file = "missing.tsv", name = "blot_missing")))
m <- compare("blocked", "blot_missing")
stopifnot(all(m$facts$rows$test == "No test"))
stopifnot(any(grepl("needs every group", texts(m), fixed = TRUE)))
# Two groups in blocks: the blocked model, which with one sample of each
# on every blot is the paired t-test.
invisible(q(list(action = "load", file = "two.tsv", name = "blot_two")))
t2 <- compare("blocked", "blot_two")
p <- stats::t.test(c(-2.1, 1.0, -4.0), c(-5.0, -2.0, -7.1), paired = TRUE)
stopifnot(abs(row(t2, "R1881")$p - p$p.value) < 1e-9,
          abs(row(t2, "R1881")$doublings_low - p$conf.int[1L]) < 1e-9)
# Blots that all give the same ratio leave nothing to test it against: said
# in plain words with R's own beside them, and no p or interval, while the
# other group keeps its test (Juanjose, 2026-12-27).
invisible(q(list(action = "load", file = "even.tsv", name = "blot_even")))
e <- compare("fixed", "blot_even")
said <- paste("PSA: The test of R1881 against the fixed point can't be worked out for these values. Every blot gives the same ratio, so there is",
              "no scatter to hold a difference against. No p-value or interval was calculated, and no other test was used instead. Look whether",
              "some values were copied or worked out from others, and enter them as they were measured, with all their decimals.")
stopifnot(said %in% texts(e), identical(e$facts$r_words, stats::setNames(list("data are essentially constant"), said)))
stopifnot(row(e, "R1881")$test == "No test", is.na(row(e, "R1881")$p), is.na(row(e, "R1881")$doublings_low), abs(row(e, "R1881")$doublings - 3) < 1e-9,
          is.finite(row(e, "Enza")$p), is.null(f$facts$r_words))
invisible(q(list(action = "load", file = "even_two.tsv", name = "blot_even_two")))
e <- compare("blocked", "blot_even_two")
stopifnot(row(e, "R1881")$test == "No test", is.na(row(e, "R1881")$p),
          any(startsWith(texts(e), "PSA: The ANOVA can't be worked out for these values. Every experiment changes in exactly the same way, so")),
          grepl("^lm\\(value ~ group \\+ block\\): Residual standard error: [0-9.e-]+ on [0-9]+ degrees? of freedom", unlist(e$facts$r_words, use.names = FALSE)))
"#
    );
    run_r(dir.path(), &code, "blots compare");
}

#[test]
fn a_blots_figures_are_drawn_with_each_blot_on_one_scale() {
    let dir = common::tempdir().unwrap();
    std::fs::write(dir.path().join("samples.tsv"), BLOT_SAMPLES).unwrap();
    std::fs::write(
        dir.path().join("loading.tsv"),
        "membrane\tlane\tsample\tgroup\ttotal\ttotal_share\thousekeeping\thousekeeping_volume\thousekeeping_share\thousekeeping_saturated\tflattened
1\t2\tV1\tVehicle\t38498\t0.92\tGAPDH\t3900\t0.95\tfalse\tfalse
1\t3\tR1\tR1881\t37587\t0.90\tGAPDH\t3550\t0.86\tfalse\tfalse
1\t4\tE1\tEnza\t39212\t0.94\tGAPDH\t3800\t0.92\tfalse\tfalse
1\t5\tV2\tVehicle\t46692\t1.12\tGAPDH\t4300\t1.05\ttrue\ttrue
1\t6\tR2\tR1881\t47209\t1.13\tGAPDH\t4200\t1.02\ttrue\ttrue
1\t7\tE2\tEnza\t46892\t1.13\tGAPDH\t4400\t1.07\ttrue\ttrue
1\t8\tV3\tVehicle\t38581\t0.92\tGAPDH\t3850\t0.94\tfalse\tfalse
",
    )
    .unwrap();
    let code = format!(
        "{BLOT_LOAD}{}",
        r##"
invisible(compare("blocked"))
invisible(q(list(action = "load", file = "loading.tsv", name = "blot_loading")))
fig <- function(name) list(figure_directory = file.path(getwd(), "figures"), figure_prefix = "f", figure_name = name,
                           figure_label = name, figure_relative = "results/figures", figure_quiet = TRUE)
dir.create("figures")
s <- list(group_levels = list("Vehicle", "R1881", "Enza"),
          qpcr = list(reference = "Vehicle", tests = "blot_compare", measure = "Band ÷ total protein"))
draw <- function(plot, table, settings, name) {
  r <- q(c(list(action = "plot", plot = plot, table = table, settings = settings), fig(name)))
  stopifnot(is.null(r$problem), file.exists(file.path("figures", paste0("f-", name, ".png"))))
  r
}
draw("qpcr_by_group", "blot_samples", s, "by-group")
fixed <- s; fixed$qpcr$fixed <- TRUE
draw("qpcr_by_group", "blot_samples", fixed, "fixed")
l <- draw("blot_loading", "blot_loading", s, "loading")
stopifnot(l$facts$control == "Total protein", l$facts$lanes == 7L, abs(l$facts$spread - 0.13) < 1e-9)
h <- draw("blot_housekeeping", "blot_loading", s, "housekeeping")
stopifnot(h$facts$control == "GAPDH", identical(as.integer(unlist(h$facts$flattened)), 5:7))
"##
    );
    run_r(dir.path(), &code, "blots figures");
}

/// Phase 5 (Q1162): Normalise's third figure, each antibody against the
/// amount loaded in the dilution series, from the table the daemon writes:
/// PSA in step over the whole series, GAPDH topping out above 10 µg.
#[test]
fn the_linear_range_is_drawn_from_the_series() {
    let dir = common::tempdir().unwrap();
    let mut table = String::from(
        "protein\tpicture\tmembrane\tlane\tload_ug\tsignal\tin_range\trange_low\trange_high\tr2\tslope\tsamples_ug\n",
    );
    for (lane, load) in [(11, 40.0), (12, 20.0), (13, 10.0), (14, 5.0), (15, 2.5)] {
        table.push_str(&format!(
            "PSA\tp1\t1\t{lane}\t{load}\t{}\tyes\t2.5\t40\t0.999\t1\t20\n",
            1000.0 * load
        ));
        let gapdh = if load <= 10.0 {
            900.0 * load
        } else {
            9000.0 + 60.0 * (load - 10.0)
        };
        table.push_str(&format!(
            "GAPDH\tp2\t1\t{lane}\t{load}\t{gapdh}\t{}\t2.5\t10\t0.999\t1\t20\n",
            if load <= 10.0 { "yes" } else { "no" }
        ));
    }
    std::fs::write(dir.path().join("linear-range.tsv"), table).unwrap();
    // BLOT_LOAD reads the blot's samples first.
    std::fs::write(dir.path().join("samples.tsv"), BLOT_SAMPLES).unwrap();
    let code = format!(
        "{BLOT_LOAD}{}",
        r##"
invisible(q(list(action = "load", file = "linear-range.tsv", name = "blot_linear_range")))
fig <- function(name) list(figure_directory = file.path(getwd(), "figures"), figure_prefix = "f", figure_name = name,
                           figure_label = name, figure_relative = "results/figures", figure_quiet = TRUE)
dir.create("figures")
r <- q(c(list(action = "plot", plot = "blot_linear", table = "blot_linear_range", settings = list()), fig("linear")))
stopifnot(is.null(r$problem), file.exists(file.path("figures", "f-linear.png")))
stopifnot(identical(as.character(unlist(r$facts$proteins)), c("PSA", "GAPDH")))
stopifnot(identical(as.character(unlist(r$facts$ranges)), c("in range 2.5 to 40 \u00b5g", "in range 2.5 to 10 \u00b5g")))
"##
    );
    run_r(dir.path(), &code, "the linear range");
}
