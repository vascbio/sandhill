//! Phase 3 of the statistics engine (`docs/design/stats-graphs-plan.md`):
//! X and Y, run in a real R. A line and a correlation, dose and response
//! and the other curves, and a standard curve with unknowns read off.
//!
//! The known answers (`tests/fixtures/stats-phase3-answers.json`) were
//! written before the engine: NIST's Norris and Misra1d with their
//! certified values, Anscombe's four sets, and PC-3 with thioguanine from
//! nplr's NCI-60 example, with drc's least-squares fits recorded in the
//! checks' own R (drc and nplr never ship). Skips with a message unless
//! `SANDHILL_TEST_RSCRIPT` names an isolated R with jsonlite (ggplot2 for
//! the figures).

use crate::common;

use std::path::Path;
use std::process::Command;

#[track_caller]
fn rscript() -> Option<std::path::PathBuf> {
    common::test_rscript().filter(|r| common::r_has(r, &["jsonlite", "ggplot2"]))
}

/// Runs `code` after sourcing the engine in `folder`; it prints DONE.
fn r_code(rscript: &Path, folder: &Path, code: &str) -> String {
    std::fs::write(
        folder.join("stats.R"),
        sandhill_daemon::quick::compare_script::STATS_R,
    )
    .unwrap();
    std::fs::write(
        folder.join("test.R"),
        format!("source('stats.R')\n{code}\ncat('DONE\\n')\n"),
    )
    .unwrap();
    let out = Command::new(rscript)
        .args(["--vanilla", "test.R"])
        .current_dir(folder)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success() && stdout.contains("DONE"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    stdout
}

fn fixture() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/stats-phase3-answers.json")
        .display()
        .to_string()
}

#[test]
fn x_and_y_meet_the_known_answers() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = format!(
        r#"
k <- jsonlite::fromJSON('{fixture}', simplifyVector = TRUE)
xy <- sandhill_xy
close <- function(a, b, rel) stopifnot(abs(a - b) <= rel * abs(b))
# NIST's Norris: a straight line, certified to 15 digits.
n <- k$norris; l <- xy$fit_line(n$x, n$y, as.character(seq_along(n$x)))
stopifnot(abs(l$slope - n$slope) < n$tolerance, abs(l$intercept - n$intercept) < n$tolerance,
          abs(l$r_squared - n$r_squared) < n$tolerance)
# Anscombe's four sets: one line, one r; the second bends and the fourth
# is one point alone, which the checks say.
a <- k$anscombe$sets
for (i in 1:4) {{
  l <- xy$fit_line(a$x[[i]], a$y[[i]], as.character(1:11))
  stopifnot(abs(l$intercept - k$anscombe$intercept) < k$anscombe$tolerance, abs(l$slope - k$anscombe$slope) < k$anscombe$tolerance,
            abs(l$r - k$anscombe$r) < k$anscombe$tolerance)
  if (i == 2L) stopifnot(l$bend_p < 0.05)
  if (i == 4L) stopifnot(identical(l$loo_undefined, "8"))
}}
# NIST's Misra1d: a saturating curve, y = b1 b2 x / (1 + b2 x), is the
# engine's top x / (half + x) with top = b1 and half = 1 / b2.
m <- k$misra1d; f <- xy$fit_one("saturating", m$x, m$y)
close(f$p$top, m$b1, m$relative_tolerance); close(1 / f$p$half, m$b2, m$relative_tolerance)
# PC-3 with thioguanine: drc's four-number fit by least squares.
pc <- k$pc3
f4 <- xy$fit_one("dose4", pc$conc, pc$response)
close(f4$p$bottom, pc$drc_ll4$c, pc$drc_relative_tolerance); close(f4$p$top, pc$drc_ll4$d, pc$drc_relative_tolerance)
close(10^f4$p$lic, pc$drc_ll4$e, pc$drc_relative_tolerance); close(f4$p$slope, pc$drc_ll4$b, pc$drc_relative_tolerance)
# The five-number fit is flat: no larger an error than drc's, its numbers
# within 1%; nplr's weighted IC50 (where the response is 0.5) within 10%.
f5 <- xy$fit_one("dose5", pc$conc, pc$response)
stopifnot(f5$sse <= pc$drc_ll5_sse * (1 + 1e-9))
close(10^f5$p$lic, pc$drc_ll5$e, pc$ll5_relative_tolerance); close(f5$p$slope, pc$drc_ll5$b, pc$ll5_relative_tolerance)
close(f5$p$asym, pc$drc_ll5$f, pc$ll5_relative_tolerance)
at_half <- 10^stats::uniroot(function(lx) xy$models$dose5$f(10^lx, f5$p) - 0.5, c(-9, -4), tol = 1e-12)$root
close(at_half, pc$nplr_ic50_at_half, pc$nplr_relative_tolerance)
# Curves made from known numbers come back exactly.
kf <- k$known_four; f <- xy$fit_one("dose4", kf$conc, kf$response)
close(f$p$bottom, kf$bottom, kf$relative_tolerance); close(f$p$top, kf$top, kf$relative_tolerance)
close(10^f$p$lic, kf$ic50, kf$relative_tolerance); close(f$p$slope, kf$slope, kf$relative_tolerance)
kd <- k$known_decay; f <- xy$fit_one("decay", kd$time, kd$response, list(top = 100))
close(f$p$bottom, kd$floor, kd$relative_tolerance); close(log(2) / f$p$rate, kd$half_life, kd$relative_tolerance)
"#,
        fixture = fixture()
    );
    r_code(&rscript, dir.path(), &code);
}

/// Docetaxel on two cell lines, 3 experiments with both in each: a curve
/// for each experiment, the IC50s put together on the log scale, the two
/// compared inside each experiment (Q1175); an end the doses do not reach
/// is fitted anyway and said to be a guess, never fixed by itself (Q1174).
#[test]
fn curves_are_fitted_to_each_experiment_and_compared() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = r#"
f4 <- function(x, b, t, e, s) b + (t - b) / (1 + (x / e)^s)
doses <- c(0.1, 0.3, 1, 3, 10, 30, 100, 300)
shift <- c(0.85, 1.12, 1.05)
noise <- function(i, j) 2.5 * sin(i * 1.7 + j * 2.3)
cols <- list()
for (j in 1:3) cols[[paste("PC-3", j)]] <- round(f4(doses, 18, 100, 3 * shift[j], 1.2) + noise(seq_along(doses), j), 1)
for (j in 1:3) cols[[paste("DU145", j)]] <- round(f4(doses, 10, 100, 40 * shift[j], 0.9) + noise(seq_along(doses), j + 3), 1)
lines <- c(paste(c("", "PC-3", "", "", "DU145", "", ""), collapse = "\t"),
           paste(c("Docetaxel (nM)", rep(c("Exp 1", "Exp 2", "Exp 3"), 2)), collapse = "\t"),
           vapply(seq_along(doses), function(i) paste(c(doses[i], vapply(cols, function(v) v[i], 0)), collapse = "\t"), ""))
writeLines(lines, "doc.tsv")
s <- list(table = "doc.tsv", values_name = "Viability", unit = "%",
          xy = list(kind = "curve", header_lines = 2L, x_column = 0L, model = "dose4", repeat_is = "experiment",
                    x_name = "Docetaxel", x_unit = "nM",
                    series = list(list(name = "PC-3", columns = 1:3, reps = c("Exp 1", "Exp 2", "Exp 3")),
                                  list(name = "DU145", columns = 4:6, reps = c("Exp 1", "Exp 2", "Exp 3")))),
          output = "out", figure = list(file = file.path(getwd(), "fig.png"), width = 6, height = 4.5, dpi = 100))
r <- sandhill_compare$run(s)
stopifnot(isTRUE(r$can_test), r$xy$kind == "curve", r$xy$n == 3L)
# Each experiment's curve, then the IC50s together on the log scale.
each <- function(nm) vapply(1:3, function(j) sandhill_xy$fit_one("dose4", doses, cols[[paste(nm, j)]])$p$lic, 0)
pc <- each("PC-3"); du <- each("DU145")
ic <- r$xy$params[r$xy$params$series == "PC-3" & r$xy$params$parameter == "ic50", ]
stopifnot(abs(log10(ic$estimate) - mean(pc)) < 1e-6,
          abs(log10(ic$high) - (mean(pc) + qt(0.975, 2) * sd(pc) / sqrt(3))) < 1e-6)
# Compared inside each experiment: a paired t-test on the log IC50s.
tt <- t.test(du, pc, paired = TRUE)
c1 <- r$xy$comparisons[1L, ]
pword <- environment(sandhill_xy$run)$pword
stopifnot(c1$series == "DU145", c1$against == "PC-3", isTRUE(c1$paired), abs(log10(c1$ratio) - unname(tt$estimate)) < 1e-6,
          abs(c1$p - tt$p.value) < 1e-9, abs(log10(c1$low) - tt$conf.int[1L]) < 1e-6)
# DU145 is still falling at 300 nM: its bottom a guess, said, never fixed.
stopifnot(identical(as.character(r$xy$guesses), "DU145"), any(grepl("DU145 is still falling at 300 nM, your highest dose: its bottom is a guess",
          r$checks$text, fixed = TRUE)), any(grepl("PC-3's curve is flat at both ends", r$checks$text, fixed = TRUE)))
stopifnot(startsWith(r$sentence, "DU145 needs"), grepl("DU145 is still falling at 300 nM, so its bottom and its IC50 are a guess: see the warning.", r$sentence, fixed = TRUE))
# Fixed at 0 when asked: the bottom is no longer a guess.
s$xy$fix_bottom <- 0
r0 <- sandhill_compare$run(s)
b0 <- r0$xy$params[r0$xy$params$series == "DU145" & r0$xy$params$parameter == "bottom", ]
stopifnot(b0$estimate == 0, isTRUE(b0$fixed), !"DU145" %in% r0$xy$guesses, grepl("The bottom was fixed at 0", r0$methods, fixed = TRUE))
# Every number compared: top, bottom and slope as differences beside the IC50s.
s$xy$fix_bottom <- NULL; s$xy$compare <- "all"
ra <- sandhill_compare$run(s)
stopifnot(setequal(ra$xy$comparisons$parameter, c("ic50", "top", "bottom", "slope")),
          all(is.finite(ra$xy$comparisons$difference[ra$xy$comparisons$parameter != "ic50"])),
          identical(ra$xy$comparisons$p_adjusted, p.adjust(ra$xy$comparisons$p, "holm")),
          abs(ra$xy$comparisons$p_adjusted[1L] - 4 * tt$p.value) < 1e-9, which.min(ra$xy$comparisons$p) == 1L,
          grepl(sprintf("3 experiments, %s after Holm’s): IC50", pword(4 * tt$p.value)), ra$sentence, fixed = TRUE),
          grepl(" were compared inside each experiment (paired t-tests, the IC50s on log10), the IC50s as ratios and the others as differences, with 95% intervals, with Holm's adjustment.", ra$methods, fixed = TRUE),
          !grepl("Holm", paste(r$sentence, r$methods)), grepl(sprintf("3 experiments, %s): IC50", pword(tt$p.value)), r$sentence, fixed = TRUE))
# The Methods and the note name each number that was compared and no other:
# not a bottom that was fixed.
many <- c(ic50 = "IC50s", half_life = "half-lives", top = "tops", bottom = "bottoms", slope = "slopes", floor = "floors", start = "starts")
named <- function(r, what) {
  line <- sub("^.*\\. ([^.]+) were compared .*$", "\\1", r$methods)
  note <- sub("^.*: the (.+) compared .*$", "\\1", grep("each with every series", r$checks$text, value = TRUE))
  for (text in c(line, note)) stopifnot(setequal(names(many)[vapply(many, grepl, NA, text, ignore.case = TRUE)], what))
}
named(r, "ic50"); named(ra, c("ic50", "top", "bottom", "slope"))
s$xy$fix_bottom <- 0; named(sandhill_compare$run(s), c("ic50", "top", "slope")); s$xy$fix_bottom <- NULL
s$xy$compare <- NULL
# Three lines, every number: the sentence gives each line's IC50 with its own
# p, then names each other number that differs after Holm's, as t.test and
# p.adjust find them, and none that doesn't.
ends <- list("PC-3" = c(18, 3), "DU145" = c(40, 12), "22Rv1" = c(18.4, 3.02))
near <- function(j, k) 0.5 * sin(seq_along(doses) * 1.7 + (3 * k + j) * 2.3)
l3 <- unlist(lapply(1:3, function(k) lapply(1:3, function(j) round(f4(doses, ends[[k]][1L], 100, ends[[k]][2L] * shift[j], 1.2) + near(j, k), 1))), recursive = FALSE)
writeLines(c(paste(c("Docetaxel (nM)", rep(c("Exp 1", "Exp 2", "Exp 3"), 3)), collapse = "\t"),
             vapply(seq_along(doses), function(i) paste(c(doses[i], vapply(l3, `[`, 0, i)), collapse = "\t"), "")), "three.tsv")
s3 <- s; s3$table <- "three.tsv"; s3$xy$header_lines <- 1L; s3$xy$compare <- "all"
s3$xy$series <- lapply(1:3, function(k) list(name = names(ends)[k], columns = 3L * (k - 1L) + 1:3, reps = c("Exp 1", "Exp 2", "Exp 3")))
own <- lapply(l3, function(v) sandhill_xy$fit_one("dose4", doses, v)$p)
number <- c(ic50 = "lic", top = "top", bottom = "bottom", slope = "slope")
of <- function(k, w) vapply(own[3L * (k - 1L) + 1:3], function(p) p[[number[[w]]]], 0)
ps <- unlist(lapply(2:3, function(k) vapply(names(number), function(w) t.test(of(k, w), of(1L, w), paired = TRUE)$p.value, 0)))
adj <- p.adjust(ps, "holm")
t3 <- sandhill_compare$run(s3); text <- t3$sentence
rest <- which(names(ps) != "ic50" & adj < 0.05)
stopifnot(max(abs(t3$xy$comparisons$p_adjusted - adj)) < 1e-6, length(rest) > 0L, length(rest) < 6L,
          grepl("for each of PC-3, DU145 and 22Rv1. ", t3$methods, fixed = TRUE), grepl("Of the other curves' tops, bottoms and slopes, ", text, fixed = TRUE))
for (k in 2:3) stopifnot(grepl(sprintf("%s needs [0-9.]+ times PC-3's[^(]* \\(95%% interval [0-9.]+ to [0-9.]+, 3 experiments, %s after Holm’s\\): IC50", names(ends)[k],
                                       sub(".", "\\.", pword(adj[4L * (k - 2L) + 1L]), fixed = TRUE)), text))
for (i in which(names(ps) != "ic50")) {
  it <- sprintf("%s's %s (", names(ends)[2L + (i > 4L)], names(ps)[i])
  stopifnot(grepl(it, text, fixed = TRUE) == (i %in% rest))
}
named(t3, names(number))
# "Cannot be told" stands for the IC50s alone where p says so.
stopifnot(lengths(regmatches(text, gregexpr("By this test it cannot be told from PC-3's.", text, fixed = TRUE))) == sum(adj[c(1L, 5L)] >= 0.05), any(adj[c(1L, 5L)] >= 0.05))
# Nothing compared: every curve's own IC50 by its name, and no other's words.
s3$xy$compare <- "none"; t0 <- sandhill_compare$run(s3)
ics <- t0$xy$params[t0$xy$params$parameter == "ic50", ]
stopifnot(!nrow(t0$xy$comparisons), nrow(ics) == 3L, grepl("the IC50s. They are not compared.", t0$sentence, fixed = TRUE), !grepl("compared", t0$methods))
for (i in 1:3) stopifnot(grepl(sprintf("%s nM for %s (95%% interval %s to %s", format(signif(ics$estimate[i], 2), nsmall = if (ics$estimate[i] < 10) 1L else 0L), ics$series[i],
                                       format(signif(ics$low[i], 2), nsmall = if (ics$low[i] < 10) 1L else 0L), ""), t0$sentence, fixed = TRUE))
# Five: the rest of the IC50s are counted, those that differ named.
s3$xy$compare <- NULL
s3$xy$series <- c(s3$xy$series, list(list(name = "LNCaP", columns = 4:6, reps = c("Exp 1", "Exp 2", "Exp 3")), list(name = "C4-2", columns = 7:9, reps = c("Exp 1", "Exp 2", "Exp 3"))))
t5 <- sandhill_compare$run(s3); a5 <- p.adjust(ps[c(1L, 5L, 1L, 5L)], "holm"); d5 <- which(a5[-1L] < 0.05)
stopifnot(length(d5) %in% 1:2, grepl(sprintf(" %d of the other 3 IC50s ", length(d5)), t5$sentence, fixed = TRUE),
          identical(vapply(c("22Rv1", "LNCaP", "C4-2"), function(w) grepl(paste0(w, " ("), t5$sentence, fixed = TRUE), NA, USE.NAMES = FALSE), 1:3 %in% d5))
# One curve through every value: still three experiments behind it.
s$xy$fix_bottom <- NULL; s$xy$combine <- "one"
whole <- s; s$xy$series <- s$xy$series[1L]; s$figure$format <- "object"
one <- sandhill_compare$run(s)
s <- whole
stopifnot(one$xy$n == 1L, grepl(", 3 experiments): the IC50.", one$sentence, fixed = TRUE),
          grepl(" in 3 independent experiments. ", one$methods, fixed = TRUE),
          grepl("(R's nls) to every experiment's values at once with 95% intervals from the fit.", one$methods, fixed = TRUE),
          startsWith(ggplot2::ggplot_build(sandhill_compare$kept$plot)$plot$labels$caption, "Dots: 3 experiments at each dose."))
# One for each series: their ratio, and no test to speak of.
s$figure$format <- "object"
said <- function(r) paste(c(r$sentence, r$checks$text, r$methods, ggplot2::ggplot_build(sandhill_compare$kept$plot)$plot$labels$caption), collapse = "\n")
two <- sandhill_compare$run(s); words <- said(two)
stopifnot(startsWith(two$sentence, "DU145 needs 13 times PC-3's docetaxel for half its effect: IC50 "), !anyNA(two$xy$comparisons$ratio),
          grepl("One curve through every value for each series: the IC50s are compared as a ratio alone, without an interval or a test.", words, fixed = TRUE),
          grepl("IC50s were compared as ratios, without a test.", words, fixed = TRUE), grepl("curve through every\\s+value", words),
          !grepl("NA|Welch|separate experiments|1 experiment", words, ignore.case = FALSE))
s$xy$combine <- NULL; s$xy$repeat_is <- "wells"
words <- said(sandhill_compare$run(s))
stopifnot(grepl("The wells are of one experiment: the IC50s are compared as a ratio alone", words, fixed = TRUE), !grepl("NA|Welch|separate experiments", words))
s <- whole
s$xy$combine <- NULL
# Each repeat a separate experiment: Welch's test, and said so.
s$xy$fix_bottom <- NULL; s$xy$repeat_is <- "separate"
rs <- sandhill_compare$run(s); words <- said(rs)
stopifnot(!any(rs$xy$comparisons$paired), abs(rs$xy$comparisons$p[1L] - t.test(du, pc)$p.value) < 1e-9,
          grepl("IC50s were compared between separate experiments (Welch's t-test on log10 IC50), as ratios", words, fixed = TRUE),
          grepl("the IC50s compared as separate experiments (Welch's test on their logarithms).", words, fixed = TRUE),
          !grepl("inside each experiment|paired", words))
# A third cell line measured in experiments of its own: each comparison is
# said as it was tested.
s$xy$repeat_is <- "experiment"
s$xy$series[[3L]] <- list(name = "22Rv1", columns = 4:6, reps = c("Exp 4", "Exp 5", "Exp 6"))
r3 <- sandhill_compare$run(s); words <- said(r3)
stopifnot(identical(r3$xy$comparisons$paired, c(TRUE, FALSE)),
          abs(r3$xy$comparisons$p[1L] - tt$p.value) < 1e-9, abs(r3$xy$comparisons$p[2L] - t.test(du, pc)$p.value) < 1e-9,
          grepl("IC50s were compared inside each experiment (paired t-test on log10 IC50) for DU145, between separate experiments (Welch's t-test on log10 IC50) for 22Rv1, as ratios", words, fixed = TRUE),
          grepl("Compared with PC-3: DU145 inside each experiment (a paired test on their logarithms); 22Rv1 as separate experiments (Welch's test on their logarithms).", words, fixed = TRUE))
# Holm's over the two tests, in the numbers, the sentence and the methods.
raw <- c(tt$p.value, t.test(du, pc)$p.value); both <- p.adjust(raw, "holm")
stopifnot(max(abs(r3$xy$comparisons$p_adjusted - both)) < 1e-9, any(both > raw),
          grepl(sprintf("3 experiments, %s after Holm’s): IC50", pword(both[1L])), r3$sentence, fixed = TRUE),
          grepl(", with Holm's adjustment.", r3$methods, fixed = TRUE))
# The third in one experiment only: its ratio alone, and one test, with
# nothing to adjust, wherever it stands.
short <- list(name = "22Rv1", columns = 4L, reps = "Exp 4")
for (at in 2:3) {
  s$xy$series <- append(whole$xy$series, list(short), at - 1L)
  rn <- sandhill_compare$run(s); words <- said(rn)
  stopifnot(sum(is.finite(rn$xy$comparisons$p)) == 1L, abs(sum(rn$xy$comparisons$p_adjusted, na.rm = TRUE) - tt$p.value) < 1e-9,
            !grepl("Holm|NA", words), grepl("22Rv1 as a ratio alone, without a test", words, fixed = TRUE))
}
s$xy$series <- whole$xy$series
# Wells of one experiment: averaged at each dose, one curve, warned.
s$xy$fix_bottom <- NULL; s$xy$repeat_is <- "wells"
rw <- sandhill_compare$run(s)
stopifnot(rw$xy$n == 1L, any(grepl("wells of one experiment", rw$checks$text, fixed = TRUE)))
stopifnot(file.exists("fig.png"), file.exists("out/parameters.tsv"), file.exists("out/comparisons.tsv"))
# A decay with its start fixed at 100: the half-life said.
times <- c(0, 15, 30, 45, 60, 90, 120)
d <- vapply(c(21, 24.5, 22.5), function(h) round(6 + 94 * exp(-log(2) / h * times) * (1 + 0.02 * sin(times)), 1), numeric(7))
writeLines(c(paste(c("Minutes", "Exp 1", "Exp 2", "Exp 3"), collapse = "\t"), apply(cbind(times, d), 1, paste, collapse = "\t")), "myc.tsv")
rd <- sandhill_compare$run(list(table = "myc.tsv", values_name = "MYC mRNA", unit = "%",
  xy = list(kind = "curve", x_column = 0L, model = "decay", fix_top = 100, repeat_is = "experiment", x_name = "Minutes after actinomycin D",
            x_unit = "min", series = list(list(name = "MYC", columns = 1:3, reps = c("Exp 1", "Exp 2", "Exp 3"))))))
# Two half-lives are compared in the first sentence, the start fixed at 100
# in neither list.
d2 <- vapply(c(45, 49, 47), function(h) round(8 + 92 * exp(-log(2) / h * times) * (1 + 0.02 * sin(times)), 1), numeric(7))
writeLines(c(paste(c("Minutes", rep(c("Exp 1", "Exp 2", "Exp 3"), 2)), collapse = "\t"), apply(cbind(times, d, d2), 1, paste, collapse = "\t")), "two.tsv")
two_lives <- function(compare) sandhill_compare$run(list(table = "two.tsv", values_name = "MYC mRNA", unit = "%",
  xy = list(kind = "curve", x_column = 0L, model = "decay", fix_top = 100, repeat_is = "experiment", x_name = "Minutes after actinomycin D", x_unit = "min", compare = compare,
            series = list(list(name = "siCtrl", columns = 1:3, reps = c("Exp 1", "Exp 2", "Exp 3")), list(name = "siMETTL3", columns = 4:6, reps = c("Exp 1", "Exp 2", "Exp 3"))))))
h1 <- two_lives("main"); ha <- two_lives("all")
stopifnot(grepl(sprintf("^siMETTL3's half-life is [0-9.]+ times siCtrl's \\(95%% interval [0-9.]+ to [0-9.]+, 3 experiments, %s\\): 4[0-9] min against 2[0-9] min\\.$", sub(".", "\\.", pword(h1$xy$comparisons$p), fixed = TRUE)), h1$sentence),
          grepl("Half-lives were compared inside each experiment (paired t-test on log10 half-life), as ratios with 95% intervals. ", h1$methods, fixed = TRUE),
          grepl(" siMETTL3's floor ", ha$sentence, fixed = TRUE), !grepl("start", ha$sentence),
          grepl("Half-lives and floors were compared inside each experiment (paired t-tests, the half-lives on log10), the half-lives as ratios and the floors as differences, ", ha$methods, fixed = TRUE))
named(ha, c("half_life", "floor"))
hl <- rd$xy$params[rd$xy$params$parameter == "half_life", ]
stopifnot(abs(hl$estimate - 22.6) < 1, startsWith(rd$sentence, "MYC mRNA halves every"),
          any(grepl("the start is 100 in every experiment and is not fitted", rd$checks$text, fixed = TRUE)))
# A straight line picked for a dose changes with each 1 of the dose, as lm
# gives it; on the log of the dose, with each tenfold.
x <- c(0.5, 1, 2, 4, 8, 16); y <- cbind(c(2.1, 3, 5.1, 9, 17.2, 33.1), c(2, 3.2, 4.9, 9.1, 16.9, 32.8), c(2.3, 3.1, 5.2, 8.8, 17.1, 33))
writeLines(c(paste(c("Dose", "Exp 1", "Exp 2", "Exp 3"), collapse = "\t"), apply(cbind(x, y), 1, paste, collapse = "\t")), "line.tsv")
line <- function(model, unit) sandhill_compare$run(list(table = "line.tsv", values_name = "Uptake",
  xy = list(kind = "curve", x_column = 0L, model = model, repeat_is = "experiment", x_name = "Dose", x_unit = unit,
            series = list(list(name = "Y", columns = 1:3, reps = c("Exp 1", "Exp 2", "Exp 3"))))))
said <- function(r) r$xy$params$estimate[r$xy$params$parameter == "slope"]
rl <- line("line", "nM")
stopifnot(abs(said(rl) - mean(apply(y, 2, function(v) coef(lm(v ~ x))[[2L]]))) < 1e-9,
          startsWith(rl$sentence, "Uptake changes 1.99 for each 1 nM of Dose ("), startsWith(line("line", "")$sentence, "Uptake changes 1.99 for each 1 of Dose ("))
rg <- line("line_log", "nM")
stopifnot(abs(said(rg) - mean(apply(y, 2, function(v) coef(lm(v ~ log10(x)))[[2L]]))) < 1e-5,
          grepl(" for each tenfold of Dose (", rg$sentence, fixed = TRUE))
# Two lines: each one's own slope by its name, and none is compared.
writeLines(c(paste(c("Dose", rep(c("Exp 1", "Exp 2", "Exp 3"), 2)), collapse = "\t"), apply(cbind(x, y, 2 * y), 1, paste, collapse = "\t")), "lines.tsv")
r2 <- sandhill_compare$run(list(table = "lines.tsv", values_name = "Uptake", xy = list(kind = "curve", x_column = 0L, model = "line", repeat_is = "experiment", x_name = "Dose", x_unit = "nM",
  series = list(list(name = "LNCaP", columns = 1:3, reps = c("Exp 1", "Exp 2", "Exp 3")), list(name = "PC-3", columns = 4:6, reps = c("Exp 1", "Exp 2", "Exp 3"))))))
stopifnot(startsWith(r2$sentence, "For each 1 nM of Dose, Uptake changes 1.99 for LNCaP ("), grepl(" and 3.98 for PC-3 (", r2$sentence, fixed = TRUE), endsWith(r2$sentence, "They are not compared."))
# The line under each curve's figure names what its dashed line marks, where
# it has one (Juanjose, 2026-12-27: a saturating curve has no IC50).
kept <- environment(sandhill_compare$draw)$kept
x <- c(1, 2, 4, 8, 16, 32, 64); wave <- function(k) sin(x * k)
fall <- 5 + 95 / (1 + x / 10); climb <- 90 * x / (6 + x)
for (q in list(list("dose4", fall, "the IC50"), list("dose3", fall, "the IC50"), list("saturating", climb, "the half-maximal X"),
               list("decay", 6 + 94 * exp(-x / 12), "the half-life"), list("rise", 4 + 90 * (1 - exp(-x / 12)), "the half-life"),
               list("line", 3 + 2 * x, NULL), list("line_log", 90 - 30 * log10(x), NULL))) {
  writeLines(c("X\tExp 1\tExp 2\tExp 3", apply(cbind(x, q[[2L]] + wave(1), q[[2L]] + wave(2), q[[2L]] + wave(3)), 1L, paste, collapse = "\t")), "each.tsv")
  r <- sandhill_compare$run(list(table = "each.tsv", figure = list(format = "object"), xy = list(kind = "curve", x_column = 0L, model = q[[1L]], repeat_is = "experiment",
    series = list(list(name = "Y", columns = 1:3, reps = c("Exp 1", "Exp 2", "Exp 3"))))))
  cap <- gsub("\n", " ", kept$plot$labels$caption)
  dashed <- any(vapply(kept$plot$layers, function(l) identical(l$aes_params$linetype, "dashed"), NA))
  if (!isTRUE(r$can_test) || dashed == is.null(q[[3L]]) || !endsWith(cap, paste0(" from the experiments.", if (dashed) paste0(" Dashed: ", q[[3L]], "."))))
    stop(q[[1L]], ": ", cap)
}
"#;
    r_code(&rscript, dir.path(), code);
}

/// A dose curve that rises is the one that falls, upside down: values and
/// 100 − values have the same IC50 and slope, with its interval, their tops and
/// bottoms change places, and the sentence, the warnings and the advice say so.
/// Three experiments, four numbers and three, with ends fixed too, wherever
/// R's optimiser starts (Juanjose, 2026-12-29).
#[test]
fn a_dose_curve_that_rises_is_one_that_falls_upside_down() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let cases = std::env::var("PROPTEST_CASES").unwrap_or_else(|_| "256".into());
    let code = format!("cases <- {cases}L %/% 16L\n")
        + r#"
f3 <- function(x, b, t, e, s) b + (t - b) / (1 + (x / e)^s)
doses <- c(0.1, 0.3, 1, 3, 10, 30, 100, 300, 1000)
ask <- function(m, model, bottom = NULL, top = NULL) {
  writeLines(c("Drug (nM)\tExp 1\tExp 2\tExp 3", apply(cbind(doses, m), 1L, function(v) paste(sprintf("%.10g", v), collapse = "\t"))), "rise.tsv")
  xy <- list(kind = "curve", header_lines = 1L, x_column = 0L, model = model, repeat_is = "experiment", x_name = "Drug", x_unit = "nM",
             series = list(list(name = "HeLa", columns = 1:3, reps = c("Exp 1", "Exp 2", "Exp 3"))))
  xy$fix_bottom <- bottom; xy$fix_top <- top
  suppressWarnings(sandhill_compare$run(list(table = "rise.tsv", values_name = "Cells", unit = "%", xy = xy)))
}
number <- function(r, what) r$xy$params[r$xy$params$parameter == what, ]
said <- function(r) r$checks$text[r$checks$kind == "end"]
# By hand: 0 to 75% killed, half of it at 20 nM, both ends in sight.
killed <- vapply(1:3, function(j) round(f3(doses, 75, 0, 20 * c(0.9, 1.1, 1.02)[j], 1.1) + 1.5 * sin(seq_along(doses) * 1.7 + j * 2.3), 1), numeric(9))
for (model in c("dose4", "dose3")) {
  r <- ask(killed, model)
  stopifnot(abs(number(r, "ic50")$estimate / 20 - 1) < 0.1, abs(number(r, "top")$estimate - 75) < 3, abs(number(r, "bottom")$estimate) < 3,
            identical(as.character(r$xy$rising), "HeLa"), !length(said(r)), any(grepl("flat at both ends", r$checks$text, fixed = TRUE)),
            endsWith(r$sentence, sprintf(" rises from %s%% to %s%%.", sandhill_compare$sig2(number(r, "bottom")$estimate), sandhill_compare$sig2(number(r, "top")$estimate))))
  if (model == "dose4") stopifnot(abs(number(r, "slope")$estimate - 1.1) < 0.2, number(r, "slope")$low > 0)
}
# Still rising at the highest dose: its top is the guess, and what to do is said of its top.
r <- ask(vapply(1:3, function(j) round(f3(doses, 100, 0, 900 * c(0.9, 1.1, 1.02)[j], 1) + sin(seq_along(doses) * 1.7 + j * 2.3), 1), numeric(9)), "dose4")
stopifnot(length(said(r)) == 1L, grepl("HeLa is still rising at 1,000 nM, your highest dose: its top is a guess", said(r), fixed = TRUE),
          endsWith(said(r), "Fix its top at 100 in Change… if enough drug has its full effect, or add higher doses."),
          number(r, "top")$guess == "highest", number(r, "bottom")$guess == "")
for (i in seq_len(cases)) {
  set.seed(i)
  model <- sample(c("dose4", "dose4", "dose3"), 1L)
  low <- sample(c(0, 0, 5, 20, 40), 1L); e <- 10^runif(1, 0, 2.7); slope <- if (model == "dose3") 1 else runif(1, 0.7, 2)
  falls <- vapply(1:3, function(j) round(f3(doses, low, 100, e * 10^rnorm(1, 0, 0.08), slope) + rnorm(9, 0, 2), 1), numeric(9))
  fix <- sample(c("none", "none", "low", "high", "both"), 1L)
  low_fixed <- if (fix %in% c("low", "both")) low; high_fixed <- if (fix %in% c("high", "both")) 100
  a <- ask(falls, model, low_fixed, high_fixed)
  b <- ask(100 - falls, model, if (!is.null(high_fixed)) 0, if (!is.null(low_fixed)) 100 - low)
  why <- function(...) stop(sprintf("case %d, %s, %s fixed: %s", i, model, fix, paste0(...)))
  # Half-way beyond the doses, or nearly, the values may leave a curve open.
  if (!NROW(a$xy$params) || !NROW(b$xy$params)) { if (e < 100) why("no curve"); next }
  # nls may stop short of a slope's last digits.
  near <- function(p, q) all(is.na(p) == is.na(q)) && all(abs(p - q) <= 1e-2 * pmax(1, abs(p)), na.rm = TRUE)
  of <- function(r, what) unlist(number(r, what)[c("estimate", "low", "high")])
  up <- function(v) 100 - v[c(1L, 3L, 2L)]
  if (!near(log10(of(a, "ic50")), log10(of(b, "ic50")))) why("IC50s ", paste(signif(c(of(a, "ic50"), of(b, "ic50")), 4), collapse = " "))
  if (model == "dose4" && !near(of(a, "slope"), of(b, "slope"))) why("slopes ", paste(signif(c(of(a, "slope"), of(b, "slope")), 4), collapse = " "))
  if (!near(of(a, "top"), up(of(b, "bottom"))) || !near(of(a, "bottom"), up(of(b, "top")))) why("the ends")
  if (length(a$xy$rising) || !identical(as.character(b$xy$rising), "HeLa")) why("which way it goes")
  if (!identical(number(a, "top")$guess, number(b, "bottom")$guess) || !identical(number(a, "bottom")$guess, number(b, "top")$guess)) why("which end is a guess")
  if (!grepl(" falls from ", a$sentence, fixed = TRUE) || !grepl(" rises from ", b$sentence, fixed = TRUE)) why(b$sentence)
}
"#;
    r_code(&rscript, dir.path(), &code);
}

/// The labels of the dashed lines (each IC50) never lie over one another,
/// stay inside the panel and stand beside their own lines: for any lines,
/// widths and sizes, then as drawn by grid for close IC50s, small and large
/// text, a PDF and a PNG, and the plot drawn again at another size
/// (Juanjose, 2026-12-27).
#[test]
fn the_ic50s_labels_never_lie_over_one_another() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = r#"
# `s`: left and right in points and the row; `x`: each label's own line.
faults <- function(s, width, x = NULL, gap = 0) {
  n <- nrow(s)
  over <- if (n > 1L) utils::combn(n, 2L, function(p) s[p[1L], "row"] == s[p[2L], "row"] && s[p[1L], "left"] < s[p[2L], "right"] && s[p[2L], "left"] < s[p[1L], "right"]) else FALSE
  c(if (any(!is.finite(s))) "a label without a place", if (any(over)) "labels over one another",
    if (any(s[, "left"] < -0.01 | s[, "right"] > width + 0.01)) "a label outside the panel",
    if (!is.null(x) && any(s[, "left"] > x + gap + 0.01 | s[, "right"] < x - gap - 0.01)) "a label away from its line")
}
set.seed(11)
for (i in 1:3000) {
  n <- sample(1:7, 1L); W <- runif(1L, 60, 500); H <- runif(1L, 50, 400); row <- runif(1L, 5, 20)
  x <- switch(sample(3L, 1L), runif(n, 0, W), pmin(W, pmax(0, runif(1L, 0, W) + rnorm(n, 0, 6))), rep(runif(1L, 0, W), n))
  s <- sandhill_xy$place_labels(list(x = x, top = runif(n, 0.3, 0.7) * H), pmin(runif(n, 3, 6) * row, W),
    list(width = W, row = row, dot = 3, dots = list(x = runif(9L, 0, W), y = runif(9L, 0, H)), curves = list(x = seq(0, W, length.out = 40L), y = H / (1 + exp(seq(-4, 4, length.out = 40L))))))
  bad <- faults(s, W, x, row * 0.3)
  if (length(bad)) { print(list(i = i, n = n, W = W, row = row, x = x, s = s)); stop(paste(bad, collapse = "; ")) }
}

f4 <- function(x, e) 5 + 95 / (1 + x / e)
doses <- c(0.1, 0.3, 1, 3, 10, 30, 100, 300, 1000)
noise <- function(i, j) 2 * sin(i * 1.7 + j * 2.3)
# The labels as grid has them on the page it draws, by the words' own size.
as_drawn <- function() {
  grid::grid.force()
  g <- grid::grid.get("line-labels")
  at <- grid::grid.grep("line-labels", viewports = TRUE)
  grid::seekViewport(sub(".*::", "", attr(at, "vpPath")))
  wide <- vapply(g$label, function(w) grid::convertWidth(grid::grobWidth(grid::textGrob(w, gp = g$gp)), "bigpts", valueOnly = TRUE), 0)
  left <- grid::convertX(g$x, "bigpts", valueOnly = TRUE)
  y <- grid::convertY(g$y, "bigpts", valueOnly = TRUE)
  list(s = cbind(left = left, right = left + wide, row = round(y / (g$gp$fontsize * 1.25), 2)), width = grid::convertWidth(grid::unit(1, "npc"), "bigpts", valueOnly = TRUE),
       label = g$label, pt = g$gp$fontsize)
}
kept <- environment(sandhill_compare$draw)$kept
for (ic in list(c(10, 14), c(10, 10), c(6, 9, 12, 17, 25), c(400, 700))) for (size in c(7, 20)) {
  k <- length(ic)
  m <- do.call(cbind, lapply(seq_len(k), function(j) round(f4(doses, ic[j]) + noise(seq_along(doses), j), 1)))
  writeLines(c(paste(c("Dose", LETTERS[1:k]), collapse = "\t"), apply(cbind(doses, m), 1L, paste, collapse = "\t")), "close.tsv")
  s <- list(table = "close.tsv", values_name = "Viability", unit = "%", options = list(text_size = size), figure = list(format = "object"),
            xy = list(kind = "curve", model = "dose4", repeat_is = "experiment", x_name = "Dose", x_unit = "nM",
                      series = lapply(seq_len(k), function(j) list(name = LETTERS[j], columns = list(j), reps = list("Exp 1")))))
  r <- sandhill_compare$run(s)
  stopifnot(isTRUE(r$can_test))
  for (page in list(list("close.pdf", 5, 4), list("close.png", 3.4, 2.7), list("close.png", 8, 6))) {
    if (endsWith(page[[1L]], "pdf")) grDevices::pdf(page[[1L]], page[[2L]], page[[3L]]) else grDevices::png(page[[1L]], page[[2L]] * 150, page[[3L]] * 150, res = 150)
    print(kept$plot)
    d <- as_drawn()
    grDevices::dev.off()
    bad <- faults(d$s, d$width)
    if (length(d$label) != k || abs(d$pt - size * 0.65) > 1e-6) bad <- c(bad, "not every label, or not at its size")
    if (length(bad)) { print(d); stop(sprintf("IC50s %s, %g pt, %s %g in: %s", paste(ic, collapse = " "), size, page[[1L]], page[[2L]], paste(bad, collapse = "; "))) }
  }
}
"#;
    r_code(&rscript, dir.path(), code);
}

/// For a test's R: where a figure's names and p-values stand (`placed`), and
/// which are cut, run out of it or lie over another (`faults`).
const PLACED: &str = r#"
# R has its own only from 4.4 on.
`%||%` <- function(a, b) if (is.null(a)) b else a
# Every name and p as it stands on the page, a quad in inches, by the words' own
# size; and whether its panel, or a measure's strip over it, cuts it.
kept <- environment(sandhill_compare$draw)$kept
placed <- function(wanted) {
  grid::grid.force()
  out <- list()
  found <- grid::grid.grep("text", grep = TRUE, global = TRUE, viewports = TRUE)
  for (at in found) {
    g <- grid::grid.get(at)
    if (!inherits(g, "text") || !length(g$label)) next
    # A name on lines is the same name, a space of it at a line's end aside.
    names <- wanted[match(gsub("\\s", "", as.character(g$label)), gsub("\\s", "", wanted))]
    p <- grepl("^p [<=]", g$label)
    names[p] <- as.character(g$label)[p]
    if (all(is.na(names))) next
    grid::upViewport(0L)
    if (nzchar(attr(at, "vpPath"))) grid::downViewport(attr(at, "vpPath"))
    to <- grid::current.transform()
    clips <- isTRUE(grid::current.viewport()$clip)
    n <- length(g$label); each <- function(v, or) rep_len(if (is.null(v)) or else v, n)
    x <- rep_len(grid::convertX(g$x, "inches", valueOnly = TRUE), n); y <- rep_len(grid::convertY(g$y, "inches", valueOnly = TRUE), n)
    h <- each(g$hjust, 0.5); v <- each(g$vjust, 0.5); turn <- each(g$rot, 0) * pi / 180
    for (i in which(!is.na(names))) {
      gp <- g$gp; for (k in names(gp)) if (length(gp[[k]]) == n) gp[[k]] <- gp[[k]][i]
      word <- grid::textGrob(g$label[i], gp = gp)
      w <- grid::convertWidth(grid::grobWidth(word), "inches", valueOnly = TRUE); t <- grid::convertHeight(grid::grobHeight(word), "inches", valueOnly = TRUE)
      cx <- c(-h[i], 1 - h[i], 1 - h[i], -h[i]) * w; cy <- c(-v[i], -v[i], 1 - v[i], 1 - v[i]) * t
      high <- grid::convertHeight(grid::unit(1, "npc"), "inches", valueOnly = TRUE); wide <- grid::convertWidth(grid::unit(1, "npc"), "inches", valueOnly = TRUE)
      cut <- clips && (y[i] + max(cy) > high + 0.005 || x[i] + min(cx) < -0.005 || x[i] + max(cx) > wide + 0.005)
      quad <- cbind(x[i] + cx * cos(turn[i]) - cy * sin(turn[i]), y[i] + cx * sin(turn[i]) + cy * cos(turn[i]), 1) %*% to
      out[[length(out) + 1L]] <- list(name = names[i], cut = cut, quad = quad[, 1:2] / quad[, 3])
    }
  }
  grid::upViewport(0L)
  out
}
# Two quads lie over one another when no side of either keeps them apart.
over <- function(a, b) {
  for (q in list(a, b)) for (i in 1:2) {
    side <- q[i + 1L, ] - q[i, ]; across <- c(-side[2L], side[1L])
    pa <- a %*% across; pb <- b %*% across
    if (max(pa) <= min(pb) + 1e-9 || max(pb) <= min(pa) + 1e-9) return(FALSE)
  }
  TRUE
}
faults <- function(spec, wanted, width, height, png = FALSE, one_size = NULL, grows = FALSE) {
  spec$figure <- list(format = "object", width = width, height = height, one_size = one_size, grows = grows)
  r <- sandhill_compare$run(spec)
  stopifnot(isTRUE(r$can_test), grows || is.null(r$drawn_high))
  if (!is.null(r$drawn_high)) height <- r$drawn_high
  font <- attr(kept$plot, "sandhill_font")
  if (is.null(font) || !nzchar(font)) font <- sandhill_font$USUAL
  if (png) grDevices::png("names.png", width * 200, height * 200, res = 200, type = "cairo", family = font) else grDevices::cairo_pdf("names.pdf", width, height, family = font)
  on.exit(grDevices::dev.off())
  if (inherits(kept$plot, "gtable")) grid::grid.draw(kept$plot) else print(kept$plot)
  at <- placed(wanted)
  bad <- setdiff(wanted, vapply(at, `[[`, "", "name"))
  if (length(bad)) return(paste("no", bad))
  # What a figure of several measures is too narrow for, it says under it: of
  # p-values and measures' names that they are cut, and may then lie under
  # what stands beside their panel, and of its groups' that they lie over
  # one another. It names each kind.
  said <- if (inherits(kept$plot, "ggplot")) gsub("\n", " ", kept$plot$labels$caption %||% "") else ""
  too <- function(what) grepl(paste0("This figure is too narrow for its [^.]*", what), said)
  cut <- function(name) if (grepl("^p [<=]", name)) too("p-values") else name %in% spec$measures && too("measures' names")
  for (p in at) if (!cut(p$name)) {
    if (p$cut) bad <- c(bad, paste(p$name, "is cut by its panel"))
    if (any(p$quad < -0.005) || any(p$quad[, 1L] > width + 0.005) || any(p$quad[, 2L] > height + 0.005)) bad <- c(bad, paste(p$name, "runs out of the figure"))
  }
  if (length(at) > 1L) for (i in 2:length(at)) for (j in seq_len(i - 1L)) {
    a <- at[[i]]$name; b <- at[[j]]$name
    if (cut(a) || cut(b) || (all(c(a, b) %in% spec$groups) && too("groups' names"))) next
    if (over(at[[i]]$quad, at[[j]]$quad)) bad <- c(bad, paste(a, "lies over", b))
  }
  bad
}
"#;

/// The groups' names under a figure, the colours' names over it and the p
/// of its brackets stand whole inside it, none over another: for any names,
/// text sizes and widths, the app's own too, as a PDF and a PNG, alone and
/// on a figure page, as grid draws them (Juanjose, 2026-12-27). Of several
/// measures in one figure, at a journal's widths too, their names, the axis's
/// and the title as well, or the figure says what it is too narrow for
/// (Juanjose, 2026-12-28). A third of them have Chinese, Japanese and Korean
/// names, where a font has them: the boxes of a letter without one are no
/// letters to place. So do the title and the axes' names of one measure stand, for every
/// kind of figure and on a real figure page: on more lines only where they
/// don't fit, and where nothing helps the figure says so (Juanjose,
/// 2026-12-29). A longer run: `SANDHILL_FIGURES` (100 at
/// most: R names its 100,000th word 1e+05, and can't find it), `SANDHILL_SEED`.
/// Slow: it draws each figure to look where its names stand.
#[test]
fn names_never_lie_over_one_another_or_run_out_of_a_figure() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = r#"pool <- c("Vehicle", "R1881", "R1881 + Enza", "DMSO 0.1% and vehicle", "Enzalutamide 10 µM", "Docetaxel 5 nM for 5 days", "siAR_1/siNT", "PC-3", "C4-2B MDVR", "Lutetium-177-PSMA-617",
          "Recurrent disease", "Progressive disease", "LPS", "22Rv1 xenograft", "Day 14", "Bicalutamide")
# Names of measures: short, of several words, and of one that can't be broken.
assays <- c("TNF", "IL-1β", "KLK3 mRNA", "Relative luciferase activity", "FKBP5 mRNA (fold)", "Ki-67 positive cells (%)", "ENSG00000142515.17", "HALLMARK.ANDROGEN.RESPONSE")
# The same in Chinese, Japanese and Korean, mixed with English (Juanjose,
# 2026-12-29): their letters are twice as wide, and a line ends after any.
names_in <- list(english = list(pool, assays, list(
  title = c("Growth", "Response of LNCaP cells to androgen after three days", "HALLMARK_ANDROGEN_RESPONSE in GSE52778",
            "Response of the cells to androgen, three days after it was added to the charcoal-stripped medium"),
  y = c("PSA (ng/ml)", "Relative luciferase activity (fold of vehicle)", "Concentration of PSA in the medium after 48 hours of treatment (ng/ml)"),
  x = c("Dose", "Concentration of enzalutamide in the medium after 48 hours (nM)"))), others = list(
  c("对照", "雄激素 R1881", "R1881 + 恩扎卢胺", "多西他赛 5 nM，5 天", "前列腺癌复发患者（未用药）", "进展期疾病", "ルシフェラーゼ", "안드로겐 처리군", "第14天", "恩扎卢胺耐药细胞系C4-2B MDVR",
    "Vehicle", "DMSO 0.1% and vehicle", "空白", "siAR_1/siNT", "淋巴结转移灶", "PC-3"),
  c("荧光素酶相对活性（倍数）", "Ki-67阳性细胞 (%)", "上清液中前列腺特异性抗原的浓度 (ng/ml)", "TNF", "IL-1β", "细胞数", "KLK3 mRNA 表达量", "ENSG00000142515.17"),
  list(title = c("生长", "加入雄激素三天后LNCaP细胞的反应", "在去激素血清培养基中加入雄激素三天以后，细胞对雄激素的反应以及恩扎卢胺的作用（三次独立实验）", "ルシフェラーゼ活性の変化"),
       y = c("浓度 (ng/ml)", "荧光素酶相对活性（相对于对照组的倍数）", "处理48小时后培养上清液中前列腺特异性抗原的浓度 (ng/ml)"),
       x = c("剂量", "处理48小时后培养基中恩扎卢胺的浓度 (nM)"))))
draws <- list(
  groups = function(n, o) { nm <- sample(pool, n); m <- sapply(seq_len(n), function(i) round((5 + 3 * i) * exp(rnorm(4L, 0, 0.1)), 1))
    writeLines(c(paste(c("", nm), collapse = "\t"), paste(paste("Row", 1:4), apply(m, 1L, paste, collapse = "\t"), sep = "\t")), "n.tsv")
    list(nm, list(table = "n.tsv", groups = as.list(nm), one_row_is = "experiment", compare = "control", control = nm[1L], compare_as = "differences", values_name = "PSA", options = o)) },
  measures = function(n, o) { nm <- sample(pool, min(n, 4L)); d <- expand.grid(G = nm, E = 1:3); page <- o$text_size == 7; of <- if (page) c("TNF", "IL-6") else sample(assays, n)
    for (k in of) d[[k]] <- signif(10^runif(1L, 0, 4) * match(d$G, nm) * exp(rnorm(nrow(d), 0, 0.1)), 3)
    utils::write.table(d, "n.tsv", sep = "\t", quote = FALSE, row.names = FALSE)
    if (!page) o$axis_name <- sample(c("Amount", "Concentration in the medium after 48 hours (ng/ml)"), 1L)
    if (!page && n %% 2L) o$title <- "Response of the cells to androgen, three days after it was added"
    list(c(nm, of, o$axis_name, o$title), list(table = "n.tsv", one_row_is = "experiment", block_column = "E", group_column = "G", measures = as.list(of), groups = as.list(nm), control = nm[1L], compare = "control", compare_as = "ratios", options = o)) },
  two_way = function(n, o) { nm <- sample(pool, n + 2L); rows <- nm[1:2]; cols <- nm[-(1:2)]; v <- function() paste(round(100 * exp(rnorm(2L * n, 0, 0.1)), 1), collapse = "\t")
    writeLines(c(paste(c("", rep(cols, each = 2L)), collapse = "\t"), paste(c("", rep(c("a", "b"), n)), collapse = "\t"), paste(rows, c(v(), v()), sep = "\t")), "n.tsv")
    list(nm, list(table = "n.tsv", layout = "two_way", rows = as.list(rows), groups = as.list(cols), repeat_is = "sample", compare = "control", control = cols[1L], options = o)) },
  curves = function(n, o) { nm <- sample(pool, n); x <- c(0.1, 1, 10, 100, 1000)
    writeLines(c(paste(c("Dose", nm), collapse = "\t"), apply(cbind(x, sapply(seq_len(n), function(j) round(5 + 95 / (1 + x / 2^j) + 2 * sin(j + 1:5), 1))), 1L, paste, collapse = "\t")), "n.tsv")
    list(nm, list(table = "n.tsv", values_name = "Viability", options = o, xy = list(kind = "curve", model = "dose3", repeat_is = "experiment", x_name = "Dose", x_unit = "nM",
      series = lapply(seq_len(n), function(j) list(name = nm[j], columns = list(j), reps = list("Exp 1")))))) },
  survival = function(n, o) { nm <- sample(pool, n)
    utils::write.table(data.frame(Months = round(rexp(8L * n, 0.1), 1) + 0.1, Died = rep(c(1L, 1L, 1L, 0L), 2L * n), Arm = rep(nm, each = 8L)), "n.tsv", sep = "\t", quote = FALSE, row.names = FALSE)
    list(nm, list(table = "n.tsv", options = o, survival = list(time_column = 0L, event_column = 1L, group_column = 2L, event_value = "1", on_words = TRUE))) },
  counts = function(n, o) { nm <- sample(pool, n + 3L); rows <- nm[1:3]
    writeLines(c(paste(c("", nm[-(1:3)]), collapse = "\t"), apply(cbind(rows, matrix(sample(5:20, 3L * n, TRUE), 3L)), 1L, paste, collapse = "\t")), "n.tsv")
    list(nm, list(table = "n.tsv", options = o, counts = list(each_is = "person", rows_name = "Stage", columns_name = "Response"))) },
  line = function(n, o) { x <- round(runif(12L, 0, 50), 1); writeLines(c("Sample\tX\tY", sprintf("S%d\t%s\t%s", 1:12, x, round(3 + 2 * x + rnorm(12L, 0, 5), 1))), "n.tsv")
    list(character(), list(table = "n.tsv", values_name = "HbA1c", options = o, xy = list(kind = "line", x_column = 1L, names_column = 0L, x_name = "Glucose", series = list(list(name = "Y", columns = 2L, reps = "Y"))))) },
  standard = function(n, o) { x <- c(400, 200, 100, 50, 25, 12.5, 6.25)
    writeLines(c("Sample\tIL-6\tWell 1\tWell 2", sprintf("Standard %d\t%s\t%s\t%s", 1:7, x, c(2.17, 1.53, 1.05, 0.62, 0.4, 0.23, 0.14), c(2.14, 1.63, 1.05, 0.65, 0.4, 0.24, 0.15)), "Donor 1\t\t0.81\t0.79"), "n.tsv")
    list(character(), list(table = "n.tsv", options = o, xy = list(kind = "standard", x_column = 1L, names_column = 0L, x_name = "IL-6", repeat_is = "wells", series = list(list(name = "OD", columns = 2:3, reps = c("Well 1", "Well 2")))))) })
# A figure of one measure with a title and names of its axes, of `long`.
worded <- function(d, long) {
  of <- lapply(long, sample, 1L); s <- d[[2L]]
  s$options$title <- of$title; s$options$axis_name <- of$y
  if (!is.null(s$xy)) { s$xy$x_name <- of$x; s$xy$x_unit <- NULL }
  if (!is.null(s$survival)) s$survival$time_name <- of$x
  list(c(d[[1L]], of$title, of$y, if (!is.null(s$xy) || !is.null(s$survival)) of$x), s)
}
# The sizes that Sandhill asks for.
own <- list(groups = c(5, 4), measures = c(5.8, 4), two_way = c(6.4, 3.6), curves = c(6, 4.5), survival = c(5, 4.4), counts = c(4, 3.8), line = c(5, 4), standard = c(5, 4))
set.seed(as.integer(Sys.getenv("SANDHILL_SEED", "5")))
wrong <- character()
others <- if (length(sandhill_font$font_for(unlist(names_in$others))$lacks)) "english" else "others"
if (others == "english") cat("LACKS\n")
# Columns much taller than what lies between them: their axis starts at 0.
nm <- c("Vehicle", "R1881", "Enza", "Apa")
m <- 100 + outer(c(-2, 1, 2, -1), c(1, 1.2, 0.8, 1)) + rep(c(0, 4, 12, 18), each = 4L)
writeLines(c(paste(c("", nm), collapse = "\t"), paste(paste("Row", 1:4), apply(m, 1L, paste, collapse = "\t"), sep = "\t")), "n.tsv")
for (as in c("differences", "ratios"))
  wrong <- c(wrong, faults(list(table = "n.tsv", groups = as.list(nm), one_row_is = "sample", compare = "control", control = nm[1L], compare_as = as, values_name = "PSA", options = list(kind = "bars")), nm, 5, 4))
for (i in seq_len(as.integer(Sys.getenv("SANDHILL_FIGURES", "40")))) for (what in names(draws)[(i - 1L) %% length(draws) + 1L]) {
  round <- (i - 1L) %/% length(draws)
  page <- i %% 5L == 0L; ours <- !page && round %% 2L == 0L
  now <- names_in[[if (round %% 3L == 2L) others else "english"]]; pool <- now[[1L]]; assays <- now[[2L]]
  n <- sample(2:6, 1L); size <- sample(if (ours) c(13, 20) else c(7, 13, 16, 20, 24), 1L)
  d <- draws[[what]](n, list(text_size = if (page) 7 else size, kind = sample(c("dots", "bars", "violin"), 1L)))
  if (!page && what != "measures") d <- worded(d, now[[3L]])
  # Large text asks for a figure with room for its other words too.
  width <- if (page) 89 / 25.4 else runif(1L, if (size > 20) 5.5 else 4, 8); height <- width * runif(1L, 0.7, 0.85)
  if (ours) { width <- own[[what]][1L]; height <- own[[what]][2L] }
  # Several measures: Sandhill's own size for them, a journal's columns, or any.
  if (what == "measures" && !page) { height <- 4; width <- if (ours) min(12, max(5, 2.6 * n + 0.6)) else sample(c(89 / 25.4, 120 / 25.4, 183 / 25.4, runif(1L, 3, 9)), 1L) }
  bad <- faults(d[[2L]], d[[1L]], width, height, round %% 4L > 1L, if (page) 7, grows = what == "measures" && !page && round %% 5L < 3L)
  if (length(bad)) wrong <- c(wrong, sprintf("%d %s, %d names, %g pt, %.1f by %.1f in%s: %s", i, what, n, size, width, height, if (page) ", on a page" else "", paste(bad, collapse = "; ")))
}
# In a low figure a measure's name is said to be cut only where its strip cuts it.
for (seed in c(9010, 11029, 12027)) {
  set.seed(seed); g <- sample(2:4, 1L); k <- sample(2:4, 1L); nm <- sample(names_in$english[[1L]], g); of <- sample(names_in$english[[2L]], k)
  d <- expand.grid(G = nm, E = 1:3); for (x in of) d[[x]] <- signif(10^runif(1L, 0, 3) * match(d$G, nm) * exp(rnorm(nrow(d), 0, 0.1)), 3)
  utils::write.table(d, "n.tsv", sep = "\t", quote = FALSE, row.names = FALSE); width <- runif(1L, 2.4, 6); height <- sample(c(2.2, 2.4, 2.6, 3, 4), 1L)
  s <- list(table = "n.tsv", one_row_is = "experiment", block_column = "E", group_column = "G", measures = as.list(of), groups = as.list(nm), control = nm[1L], compare = "control",
            compare_as = "differences", options = list(text_size = sample(c(8, 10, 13), 1L)))
  bad <- faults(s, of, width, height)
  if (grepl("measures' names", gsub("\n", " ", kept$plot$labels$caption))) {
    grDevices::cairo_pdf("names.pdf", width, height, family = sandhill_font$USUAL); print(kept$plot)
    if (!any(vapply(placed(of), `[[`, NA, "cut"))) bad <- c(bad, "a measure's name is whole and said to be cut"); grDevices::dev.off()
  }
  if (length(bad)) wrong <- c(wrong, sprintf("a low figure, %.1f by %.1f in: %s", width, height, paste(bad, collapse = "; ")))
}
# And where many brackets make the p-values of one small, its other words are
# smaller too, so that a p has 5 points still, or Options… says how small it is.
low <- c(whole = 0L, told = 0L)
for (case in list(list("groups", 6L, 4.5, 3), list("measures", 5L, 6.2, 2.6), list("two_way", 3L, 5.4, 2.6), list("groups", 6L, 4.8, 2.2), list("two_way", 6L, 6.9, 2.2))) {
  pool <- names_in$english[[1L]]; assays <- names_in$english[[2L]][1:5]; d <- draws[[case[[1L]]]](case[[2L]], list(text_size = 13)); s <- d[[2L]]; s$compare <- "every pair"
  bad <- faults(s, d[[1L]], case[[3L]], case[[4L]])
  p <- min(unlist(lapply(kept$plot$layers, function(l) if (inherits(l$geom, "GeomText")) l$aes_params$size * ggplot2::.pt)))
  said <- grepl("The figure is too low for its p-values: they are drawn at [0-9.]+ points[.]", sandhill_compare$as_drawn(kept$plot)$size %||% "")
  if (said != (p < 4.95)) bad <- c(bad, sprintf("a p of %.2f points, and Options… says “%s”", p, sandhill_compare$as_drawn(kept$plot)$size %||% ""))
  low <- low + c(!said, said)
  if (length(bad)) wrong <- c(wrong, sprintf("a low figure of %s, %g by %g in: %s", case[[1L]], case[[3L]], case[[4L]], paste(bad, collapse = "; ")))
}
if (any(low == 0L)) wrong <- c(wrong, paste("low figures with their p-values large enough, and told to be too low:", paste(low, collapse = ", ")))
# On real pages, beside the panels' letters: the panels' own widths.
for (wide in c(89, 183)) {
  pool <- names_in$english[[1L]][c(1:3, 7:9, 13)]
  of <- lapply(1:4, function(i) {
    what <- c("survival", "counts", "curves", "survival")[i]
    d <- worded(draws[[what]](2L, list()), lapply(names_in$english[[3L]], function(x) x[-1L]))
    file <- sprintf("page-%d.tsv", i); file.copy("n.tsv", file, overwrite = TRUE); d[[2L]]$table <- file
    d[[2L]]$figure <- list(width = own[[what]][1L], height = own[[what]][2L]); d })
  r <- sandhill_page$run(list(width_mm = wide, columns = if (wide > 100) 2L else 1L, panels = lapply(of, function(d) list(spec = d[[2L]])), figure = list(format = "object")))
  stopifnot(isTRUE(r$can_draw))
  wide <- r$width_mm / 25.4; high <- r$height_mm / 25.4
  grDevices::cairo_pdf("page.pdf", wide, high, family = sandhill_font$USUAL); print(kept$plot)
  wanted <- c(unique(unlist(lapply(of, `[[`, 1L))), letters[1:4], "Number at risk"); at <- placed(wanted); grDevices::dev.off()
  bad <- setdiff(wanted, vapply(at, `[[`, "", "name"))
  for (p in at) if (any(p$quad < -0.005) || any(p$quad[, 1L] > wide + 0.005) || any(p$quad[, 2L] > high + 0.005)) bad <- c(bad, paste(p$name, "runs out"))
  for (i in 2:length(at)) for (j in seq_len(i - 1L)) if (over(at[[i]]$quad, at[[j]]$quad)) bad <- c(bad, paste(at[[i]]$name, "lies over", at[[j]]$name))
  if (length(bad)) wrong <- c(wrong, sprintf("a page %.1f in wide: %s", wide, paste(bad, collapse = "; ")))
}
# Drawn once where its words fit; and a word that nothing helps is told.
inner <- environment(sandhill_compare$draw); once <- inner$figure_once; drawings <- 0L
assign("figure_once", function(...) { drawings <<- drawings + 1L; once(...) }, envir = inner)
pool <- names_in$english[[1L]]; d <- draws$groups(3L, list(title = "Growth"))[[2L]]
if (length(faults(d, "Growth", 5, 4)) || drawings != 1L) wrong <- c(wrong, sprintf("a figure whose words fit was drawn %d times", drawings))
d$options$axis_name <- strrep("phosphatidyl", 16L); d$figure <- list(format = "object", width = 3.5, height = 3); r <- sandhill_compare$run(d)
if (!grepl("The figure is too small for its axis's name, which is cut.", r$drawn$size, fixed = TRUE) || !grepl("This figure is too small for its axis's name, which is cut.", gsub("\n", " ", kept$plot$labels$caption), fixed = TRUE))
  wrong <- c(wrong, "an axis's name that is cut isn't told")
if (length(wrong)) stop(length(wrong), " figures: ", paste(wrong, collapse = "\n"))
"#;
    let said = r_code(&rscript, dir.path(), &format!("{PLACED}{code}"));
    if said.contains("LACKS") {
        sandhill_proto::skips::part("Chinese, Japanese and Korean names", "no font has them");
    }
}

/// Several measures stand in two rows of panels where one would cut a p-value
/// or a name, and only there (Juanjose, 2026-12-29): the figure is then as high
/// as they need, unless its height was typed; where two don't help either, one
/// row stays and says so. On a figure page the same, its row as high. (Slow:
/// R draws such a figure some eight times over to find its height.)
#[test]
fn measures_take_two_rows_only_where_one_would_cut_a_word() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = r#"
groups <- c("Vehicle", "R1881", "Enzalutamide", "R1881 + Enza")
measures <- c("IL-6 (pg/ml)", "TNF", "KLK3 mRNA (fold)", "Relative luciferase activity", "FKBP5 mRNA (fold)", "Ki-67 positive cells (%)")
set.seed(3)
d <- expand.grid(Group = groups, Experiment = 1:4)
for (i in 1:6) d[[measures[i]]] <- round(c(30, 11, 1, 45, 1, 33)[i] * c(1, 4, 1.5, 2.6)[match(d$Group, groups)] * exp(rnorm(16L, 0, 0.12)), 2)
utils::write.table(d, "six.tsv", sep = "\t", quote = FALSE, row.names = FALSE)
six <- function(n = 6L, k = 3L, every = FALSE) list(table = "six.tsv", one_row_is = "experiment", block_column = "Experiment", group_column = "Group", measures = as.list(measures[seq_len(n)]),
  groups = as.list(groups[seq_len(k)]), control = "Vehicle", compare = if (every) "every pair" else "control", compare_as = "differences")
mm <- function(x) x / 25.4
said <- function(r) paste(unlist(r$drawn), collapse = " ")
told <- "One row would be too narrow for its p-values"
drawn <- function(s, width, height, grows, file = "one.png") { s$figure <- list(format = "png", file = file, width = mm(width), height = height, dpi = 100, grows = grows); sandhill_compare$run(s) }
tall <- function(file) { b <- readBin(file, "raw", 24L); sum(as.integer(b[21:24]) * 256^(3:0)) / 100 }
words <- function(s) c(unlist(s$groups), unlist(s$measures))

# At a journal's column six measures go into two rows, whole, and the figure
# grows by itself; more p-values need more. The file has that height.
high <- numeric()
for (many in c(FALSE, TRUE)) {
  s <- six(k = if (many) 4L else 3L, every = many)
  bad <- faults(s, words(s), mm(89), 4, grows = TRUE)
  if (length(bad)) stop("two rows: ", paste(bad, collapse = "; "))
  high[many + 1L] <- 25.4 * attr(kept$plot, "sandhill_high")
  now <- said(list(drawn = sandhill_compare$as_drawn(kept$plot)))
  stopifnot(startsWith(now, told), endsWith(now, sprintf("its measures are in two rows, and it is %.0f mm tall.", high[many + 1L])),
            abs(high[many + 1L] - round(high[many + 1L])) < 1e-6)
}
if (!(high[1L] > 120 && high[1L] < high[2L] && high[2L] < 185)) stop("heights ", paste(high, collapse = " "))

# Where one row is whole nothing changes, to the byte: wide, or five of them.
for (s in list(list(six(), 183), list(six(5L), 89))) {
  r <- drawn(s[[1L]], s[[2L]], 4, TRUE, "grows.png"); drawn(s[[1L]], s[[2L]], 4, FALSE, "typed.png")
  stopifnot(is.null(r$drawn_high), is.null(r$drawn$rows), tools::md5sum("grows.png") == tools::md5sum("typed.png"))
}

# A typed height stays: two rows where they fit in it, else one, which says so.
s <- six()
bad <- faults(s, words(s), mm(89), 5)
if (length(bad)) stop("typed: ", paste(bad, collapse = "; "))
now <- sandhill_compare$as_drawn(kept$plot)$rows
stopifnot(startsWith(now, told), endsWith(now, "its measures are in two rows."), is.null(attr(kept$plot, "sandhill_high")))
# Under many p-values the dots would be pressed into a line.
r <- drawn(six(k = 4L, every = TRUE), 89, 4, FALSE); stopifnot(is.null(r$drawn$rows), grepl("The figure is too narrow for its p-values", said(r), fixed = TRUE))
r <- drawn(s, 89, 2, FALSE)
stopifnot(is.null(r$drawn$rows), grepl("The figure is too narrow for its p-values", said(r), fixed = TRUE), tall("one.png") == 2)
# Nor do two rows help a name that is wider than their panels.
r <- drawn(six(), 45, 4, TRUE)
stopifnot(is.null(r$drawn$rows), is.null(r$drawn_high), grepl("The figure is too narrow for its", said(r), fixed = TRUE))

# The script has no height until one is typed; its file is as high as it says.
script <- function(...) suppressMessages(compare_groups("six.tsv", groups = groups[1:3], one_row_is = "experiment", measures = measures, group_column = "Group",
  block_column = "Experiment", row_names = FALSE, output = "redrawn", file = "script.png", dpi = 100, ...))
r <- script(width_mm = 89); stopifnot(!is.null(r$drawn_high), abs(tall("script.png") - r$drawn_high) < 0.02)
r <- script(width_mm = 183); stopifnot(is.null(r$drawn_high), abs(25.4 * tall("script.png") - 80) < 0.3)
r <- script(width_mm = 89, height_mm = 100); stopifnot(is.null(r$drawn_high), abs(25.4 * tall("script.png") - 100) < 0.3)

# On a figure page, in the place that it has there: whole, in a taller row.
# One that fits in its place, as the last, has one row as before.
page <- function(first) {
  of <- lapply(list(first, six(1L), six(3L)), function(s) { s$figure <- list(width = min(12, max(5, 2.6 * length(s$measures) + 0.6)), height = 4); s })
  r <- sandhill_page$run(list(width_mm = 183, columns = 2L, panels = lapply(of, function(s) list(spec = s)), figure = list(format = "object")))
  stopifnot(isTRUE(r$can_draw))
  wide <- mm(r$width_mm); high <- mm(r$height_mm)
  grDevices::cairo_pdf("page.pdf", wide, high, family = sandhill_font$USUAL); print(kept$plot); at <- placed(c(words(first), letters[1:3])); grDevices::dev.off()
  bad <- character()
  for (p in at) if (p$cut || any(p$quad < -0.005) || any(p$quad[, 1L] > wide + 0.005) || any(p$quad[, 2L] > high + 0.005)) bad <- c(bad, paste(p$name, "is cut"))
  for (i in 2:length(at)) for (j in seq_len(i - 1L)) if (over(at[[i]]$quad, at[[j]]$quad)) bad <- c(bad, paste(at[[i]]$name, "lies over", at[[j]]$name))
  if (length(bad)) stop("a page: ", paste(bad, collapse = "; "))
  r
}
two <- page(six(k = 4L, every = TRUE)); one <- page(six(3L))
rows <- two$checks$text[two$checks$kind == "rows"]
if (!identical(rows, "Panel a has its measures in two rows: one would be too narrow for its p-values, measures' names and groups' names.")) stop(paste(rows, collapse = " | "))
stopifnot(!any(two$checks$level == "warn"), !any(one$checks$kind == "rows"), two$panels$height_mm[1L] > one$panels$height_mm[1L] + 15, abs(two$panels$height_mm[3L] - one$panels$height_mm[3L]) < 3)
# Over the whole width all six stand in one row, whose dots aren't pressed flat
# under their p-values: they have as much height as their panel is wide.
s <- six(k = 4L, every = TRUE); s$figure <- list(width = 12, height = 4)
r <- sandhill_page$run(list(width_mm = 183, columns = 2L, panels = list(list(spec = s, wide = TRUE)), figure = list(format = "object")))
grDevices::cairo_pdf("page.pdf", mm(r$width_mm), mm(r$height_mm), family = sandhill_font$USUAL); print(kept$plot); at <- placed(words(s)); grDevices::dev.off()
quads <- function(of) lapply(Filter(function(p) of(p$name), at), `[[`, "quad")
under <- min(vapply(quads(function(name) grepl("^p [<=]", name)), function(q) min(q[, 2L]), 1)) - max(vapply(quads(function(name) name %in% groups), function(q) max(q[, 2L]), 1))
apart <- diff(sort(vapply(quads(function(name) name %in% measures), function(q) mean(q[, 1L]), 1)))
if (length(apart) != 5L || under < 0.85 * mean(apart)) stop(sprintf("six measures in one row: %.2f inches for the dots of panels %.2f inches apart", under, mean(apart)))
"#;
    r_code(&rscript, dir.path(), &format!("{PLACED}{code}"));
}

/// A figure with Chinese, Japanese or Korean letters is drawn in a font of
/// the computer that has them all, and one of plain English as it always was,
/// whatever was drawn before it. Where no font has a letter, the figure and
/// Options… say so (Juanjose, 2026-12-29).
#[test]
fn a_figure_with_chinese_names_takes_a_font_that_has_them() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = |order: &str| {
        format!(
            "order <- strsplit('{order}', '')[[1L]]\n{}",
            r#"
draw <- function(names, file, format = "svg", o = list()) {
  writeLines(c(paste(names, collapse = "\t"), "1.1\t3", "1.2\t3.3", "0.9\t2.8", "1\t3.1"), "f.tsv")
  sandhill_compare$run(list(table = "f.tsv", groups = as.list(names), one_row_is = "sample", compare = "control", control = names[1L], compare_as = "differences",
                            values_name = "PSA", options = o, figure = list(format = format, file = file, width = 5, height = 4, dpi = 100)))
}
english <- c("Vehicle", "R1881 (10\u207b\u2078 M), 5 \u00b5M \u03b2")
chinese <- c("\u5bf9\u7167", "\u96c4\u6fc0\u7d20 R1881 \u30eb\u30b7 \uc548\ub4dc, 5 \u00b5M \u03b2")
for (i in seq_along(order)) for (format in c("svg", "png"))
  r <- draw(if (order[i] == "e") english else chinese, sprintf("%s%d.%s", paste(order, collapse = ""), i, format), format)
"#
        )
    };
    r_code(&rscript, dir.path(), &code("e"));
    let said = r_code(
        &rscript,
        dir.path(),
        &format!(
            "{}{}",
            code("cece"),
            r#"
shows <- sandhill_font$shows; found <- sandhill_font$font_for(chinese)
letters <- c("\u5bf9", "\u7167", "\u30eb", "\uc548")
if (!length(found$lacks)) stopifnot(all(shows(letters, found$family)), is.null(r$drawn$size)) else cat("LACKS\n")
if (!shows("\u5bf9", "")) stopifnot(nzchar(found$family) || length(found$lacks) > 0L)
# Signs that a plain figure has are the plain font's own, on a Mac all.
if (all(shows(c("\u207b", "\u2078", "\u00b5", "\u03b2"), ""))) stopifnot(identical(sandhill_font$font_for(english), list(family = "", lacks = character()))) else
  stopifnot(Sys.info()[["sysname"]] != "Darwin" || nzchar(Sys.getenv("FONTCONFIG_FILE")))
# A letter is no box, not even one that looks like one; Pango's box is one,
# with the letter's number in it.
ink <- function(l) get("drawn_letters", environment(shows))(l, found$family)
if (!length(found$lacks)) stopifnot(!vapply(ink(c("\u65e5", "\u53e3", "\u56de", "\u56fd", "\u7530", "M", "B")), sandhill_font$boxed, NA))
box <- matrix(FALSE, 48L, 48L); box[10:36, c(8L, 40L)] <- TRUE; box[c(10L, 36L), 8:40] <- TRUE; box[14:20, 12:18] <- TRUE
stopifnot(sandhill_font$boxed(box))
# Pango borrows such letters for the device's own font: they are then measured
# as Cairo draws them, for R's PDF device has no widths of theirs.
at <- environment(shows); real <- at$shows; assign("shows", function(letters, family) rep(TRUE, length(letters)), envir = at)
measured <- vapply(c("\u5bf9\u7167 R1881", "\uc548\ub4dc", "IL-1\u03b2"), function(w) { assign("now", sandhill_font$font_for(w), envir = at); sandhill_font$measured_in() }, "")
assign("shows", real, envir = at); assign("now", at$plain, envir = at)
stopifnot(measured[1:2] == sandhill_font$USUAL, measured[[3L]] == sandhill_font$measured_in())
# With no font at all: said under the figure, for its reader, and in
# Options…, also with the line under the figure off.
plain <- !shows("\u5bf9", "")
assign("families", "", envir = environment(shows))
if (plain) for (o in list(list(), list(caption = FALSE))) {
  r <- draw(c("\u5bf9\u7167", "R1881"), "boxes.svg", o = o)
  drawn <- environment(sandhill_compare$draw)$kept
  if (!identical(r$drawn$size, "R finds no font for \u5bf9 and \u7167 on this computer: the figure has an empty box for each.")) stop(r$drawn$size)
  draw(c("\u5bf9\u7167", "R1881"), "boxes.svg", "object", o)
  under <- gsub("\n", " ", drawn$plot$labels$caption)
  if (!endsWith(under, "Each empty box is a letter that R finds no font for on this computer.")) stop(under)
} else cat("NO BOXES\n")
"#
        ),
    );
    if said.contains("LACKS") {
        sandhill_proto::skips::part("Chinese, Japanese and Korean letters", "no font has them");
    }
    if said.contains("NO BOXES") {
        sandhill_proto::skips::part("a letter without a font", "this R borrows it from another");
    }
    let file = |name: &str| std::fs::read(dir.path().join(name)).unwrap();
    for format in ["svg", "png"] {
        let same =
            |a: &str, b: &str| file(&format!("{a}.{format}")) == file(&format!("{b}.{format}"));
        assert!(
            same("e1", "cece2") && same("e1", "cece4"),
            "English after Chinese, {format}"
        );
        assert!(same("cece1", "cece3"), "Chinese after English, {format}");
        assert!(!same("cece1", "e1"));
    }
}

/// Where a name's lines end: every letter stays, in its order; a Chinese,
/// Japanese or Korean word may go on in the next line after any letter, but
/// no line begins with what closes or ends with what opens; an English word
/// is never broken; and a line wider than its room is one part. For any
/// words; a longer run: `SANDHILL_NAMES`.
#[test]
fn a_names_lines_end_where_a_line_may_end() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = r#"
folded <- sandhill_compare$folded
units <- c(strsplit("对照雄激素处理后细胞，。（）、：；“”《》％ルシフェラーゼカッー々안드로겐αβµ₂⁻", "")[[1L]], letters[1:8], 0:9, "R1881", "siAR", " ", " ", "_", "/", "-", "(", ")", ",", "+", "%", "mRNA")
closes <- strsplit(")]},.;:!?% _/、。，．・：；？！％）］｝〕〉》」』】〗’”…—～ーぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ々゛゜ヽヾゝゞ°℃", "")[[1L]]
opens <- strsplit("([{（［｛〔〈《「『【〖‘“", "")[[1L]]
own <- function(l) grepl("[\u1100-\u11ff\u2e80-\u9fff\uac00-\ud7ff\uff00-\uffef]", l)
set.seed(as.integer(Sys.getenv("SANDHILL_SEED", "3")))
names <- unique(vapply(seq_len(as.integer(Sys.getenv("SANDHILL_NAMES", "400"))), function(i) trimws(paste(sample(units, sample(1:24, 1L), TRUE), collapse = "")), ""))
names <- names[nzchar(names)]
size <- 10
# A letter written as two, as in a file's name on a Mac, is not parted.
stopifnot(identical(environment(folded)$parts_of("\u304b\u3099\u1112\u1161\u11ab"), c("\u304b\u3099", "\u1112\u1161\u11ab")))
for (room in c(12, 35, 60, 140)) {
  lines <- strsplit(folded(names, room, size), "\n", fixed = TRUE)
  wide <- split(sandhill_compare$widths_of(unlist(lines), size), rep(seq_along(lines), lengths(lines)))
  for (i in seq_along(names)) {
    on <- lines[[i]]; bad <- NULL; rest <- names[i]
    for (k in seq_along(on)) {
      if (!startsWith(rest, on[k])) { bad <- "a letter is lost"; break }
      rest <- substring(rest, nchar(on[k]) + 1L)
      last <- substring(on[k], nchar(on[k])); first <- substr(rest, 1L, 1L)
      # After a space, _ or / any line may end, as in English.
      if (nzchar(rest) && first != " " && !last %in% c("_", "/")) {
        if (!own(last) && !own(first)) bad <- "an English word is broken"
        if (first %in% closes || last %in% opens) bad <- "a line begins or ends wrong"
      }
      rest <- sub("^ +", "", rest)
    }
    if (nzchar(rest)) bad <- "a letter is lost"
    for (l in on[wide[[i]] > room * 1.001]) {
      l <- strsplit(l, "")[[1L]]; n <- length(l)
      if (any((own(l[-n]) | own(l[-1L])) & !l[-1L] %in% closes & !l[-n] %in% opens)) bad <- "a line is too wide"
    }
    if (length(bad)) stop(sprintf("“%s” in %g points: %s: %s", names[i], room, bad, paste(on, collapse = " | ")))
  }
}
"#;
    r_code(&rscript, dir.path(), code);
}

/// Two measures of the same people give the line and the correlation
/// together (Q1176), checked against lm and cor.test.
#[test]
fn two_measures_give_the_line_and_the_correlation() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = r#"
g <- c(5.2, 5.4, 5.6, 5.8, 5.9, 6.0, 6.3, 6.9, 8.2, 8.8, 9.1, 9.4, 9.6, 10.2, 10.7, 11.0, 11.3, 11.9, 12.8, 13.2, 13.3, 14.3, 14.7, 15.0)
a <- round((g + 2.59) / 1.59 + 0.35 * sin(seq_along(g) * 2.1), 1)
writeLines(c("Sample\tGlucose (mmol/L)\tHbA1c (%)", sprintf("Person %d\t%s\t%s", seq_along(g), g, a)), "hb.tsv")
r <- sandhill_compare$run(list(table = "hb.tsv", values_name = "HbA1c", unit = "%",
  xy = list(kind = "line", x_column = 1L, names_column = 0L, x_name = "Mean glucose", x_unit = "mmol/L", row_word = "person", rows_word = "people",
            series = list(list(name = "HbA1c", columns = 2L, reps = "HbA1c (%)")))))
l <- r$xy$line
f <- lm(a ~ g); ct <- cor.test(g, a)
stopifnot(abs(l$slope - coef(f)[[2L]]) < 1e-12, abs(l$r - unname(ct$estimate)) < 1e-12, abs(l$r_low - ct$conf.int[1L]) < 1e-12,
          abs(l$slope_low - confint(f)[2L, 1L]) < 1e-12, l$n == 24L)
stopifnot(startsWith(r$sentence, "HbA1c rises"), grepl("percentage points", r$sentence, fixed = TRUE), grepl("24 people", r$sentence, fixed = TRUE))
stopifnot(any(grepl("No one person moves the line", r$checks$text, fixed = TRUE)), any(grepl("Spearman", r$checks$text, fixed = TRUE)),
          any(r$checks$text == "The dots follow the line: what is left over shows no bend, and spreads alike along it."))
# One person without a glucose (Juanjose, 2026-12-27): the line is the others',
# and the row that isn't used is said, in the file too.
t <- readLines("hb.tsv"); t[6L] <- sub("5.9", "", t[6L], fixed = TRUE); writeLines(t, "hb-gap.tsv")
rg <- sandhill_compare$run(list(table = "hb-gap.tsv", values_name = "HbA1c", unit = "%", output = "out",
  xy = list(kind = "line", x_column = 1L, names_column = 0L, x_name = "Mean glucose", x_unit = "mmol/L", row_word = "person", rows_word = "people",
            series = list(list(name = "HbA1c", columns = 2L, reps = "HbA1c (%)")))))
stopifnot(rg$xy$line$n == 23L, abs(rg$xy$line$slope - coef(lm(a[-5L] ~ g[-5L]))[[2L]]) < 1e-12,
          rg$checks$text[1L] == "Person 5 has no X: its values are not used.", rg$checks$level[1L] == "warn", !any(r$checks$kind == "no_x"))
v <- read.delim("out/values.tsv")
stopifnot(identical(v$row[!v$used], "Person 5"), v$reason[!v$used] == "no X")
# A standard whose X is mistyped is neither a standard nor a sample read off.
elisa <- function(third) {
  writeLines(c("Sample\tIL-6\tWell 1\tWell 2", sprintf("Standard %d\t%s\t%s\t%s", 1:7, replace(c(400, 200, 100, 50, 25, 12.5, 6.25), 3L, third),
    c(2.17, 1.53, 1.05, 0.62, 0.4, 0.23, 0.14), c(2.14, 1.63, 1.05, 0.65, 0.4, 0.24, 0.15)), "Donor 1\t\t0.81\t0.79", "Donor 2\t\t0.31\t0.33"), "el.tsv")
  sandhill_compare$run(list(table = "el.tsv", values_name = "OD", output = "elisa", xy = list(kind = "standard", x_column = 1L, names_column = 0L,
    x_name = "IL-6", repeat_is = "wells", series = list(list(name = "OD", columns = 2:3, reps = c("Well 1", "Well 2"))))))
}
full <- elisa("100"); rs <- elisa("1oo")
stopifnot(identical(rs$xy$unknowns$row, c("Donor 1", "Donor 2")), nrow(rs$xy$standards) == 6L, nrow(full$xy$standards) == 7L,
          rs$checks$text[1L] == "Standard 3 has “1oo” for X, which is not a number: its values are not used. A sample has no X at all.",
          !any(full$checks$kind == "not_x"))
v <- read.delim("elisa/values.tsv")
stopifnot(identical(unique(v$row[!v$used]), "Standard 3"), all(v$reason[!v$used] == "X is not a number"), sum(v$used) == 16L)
# Doses with one empty: the curves are the other doses'.
dose <- 10^seq(-1, 2.5, length.out = 8L)
y <- function(e) round(10 + 90 / (1 + dose / 5) + sin(seq_along(dose) * e), 2)
rows <- sprintf("%s\t%s\t%s\t%s", signif(dose, 3), y(1), y(2), y(3))
fit <- function(rows, file) {
  writeLines(c("Dose (nM)\tExp 1\tExp 2\tExp 3", rows), file)
  sandhill_compare$run(list(table = file, values_name = "Viability", xy = list(kind = "curve", x_column = 0L, model = "dose4",
    series = list(list(name = "Y", columns = 1:3, reps = paste("Exp", 1:3))))))
}
gap <- fit(replace(rows, 4L, sub("^[^\t]*", "", rows[4L])), "dose-gap.tsv"); less <- fit(rows[-4L], "dose-less.tsv")
stopifnot(identical(gap$xy$params$estimate, less$xy$params$estimate), gap$checks$text[1L] == "Row 4 has no X: its values are not used.",
          !any(less$checks$kind == "no_x"))
# One mistyped, or a name (Q1665): the others' curves too, and the row said.
for (typed in c("1o", "Vehicle", "0x5")) {
  odd <- fit(replace(rows, 4L, sub("^[^\t]*", typed, rows[4L])), "dose-odd.tsv")
  stopifnot(identical(odd$xy$params$estimate, less$xy$params$estimate),
            odd$checks$text[1L] == sprintf("Row 4 has “%s” for X, which is not a number: its values are not used.", typed),
            !any(odd$checks$kind == "no_x"), odd$sentence == less$sentence, odd$methods == less$methods)
}
two <- fit(replace(rows, c(2L, 4L), sub("^[^\t]*", "1o", rows[c(2L, 4L)])), "dose-two.tsv")
stopifnot(two$checks$text[1L] == "Row 2 (“1o”) and Row 4 (“1o”) have an X that is not a number: their values are not used.")
# What is left over growing along the line is said (a spread that fans out).
set.seed(7); fx <- seq(1, 40, length.out = 30); fy <- 2 * fx + rnorm(30, sd = fx * 0.4)
writeLines(c("Sample\tX\tY", sprintf("S%d\t%s\t%s", seq_along(fx), signif(fx, 4), signif(fy, 4))), "fan.tsv")
rf <- sandhill_compare$run(list(table = "fan.tsv", values_name = "Y",
  xy = list(kind = "line", x_column = 1L, names_column = 0L, x_name = "X", series = list(list(name = "Y", columns = 2L, reps = "Y")))))
stopifnot(any(rf$checks$kind == "spread" & rf$checks$level == "warn"))
# Spearman's asked for in Change…: the sentence says ρ.
rs <- sandhill_compare$run(list(table = "hb.tsv", values_name = "HbA1c", unit = "%",
  xy = list(kind = "line", x_column = 1L, names_column = 0L, correlation = "spearman", x_name = "Mean glucose", x_unit = "mmol/L",
            series = list(list(name = "HbA1c", columns = 2L, reps = "HbA1c (%)")))))
st <- suppressWarnings(cor.test(g, a, method = "spearman", exact = FALSE))
stopifnot(grepl(sprintf("Spearman's ρ = %.2f", unname(st$estimate)), rs$sentence, fixed = TRUE), rs$xy$correlation == "spearman")
"#;
    r_code(&rscript, dir.path(), code);
}

/// An ELISA: the curve suggested from the standards (Q1177), samples
/// outside the standards said and not read off (Q1178), each standard read
/// back with the 80 to 120% check (Q1179); a BCA's standards on a line.
#[test]
fn a_standard_curve_reads_off_its_samples() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = r#"
f4 <- function(x) 0.048 + (3.2 - 0.048) / (1 + (x / 210)^-1.05)
std <- c(400, 200, 100, 50, 25, 12.5, 6.25, 3.125)
w <- function(a, k) round(a * (1 + 0.03 * c(sin(k), cos(k * 1.3))), 3)
pat <- c(18, 42, 4, 130, 9, 260, 1200, 66) / 2
rows <- c(vapply(seq_along(std), function(i) paste(c(sprintf("Standard %d", i), std[i], w(f4(std[i]), i)), collapse = "\t"), ""),
          paste(c("Blank", 0, 0.048, 0.049), collapse = "\t"),
          vapply(seq_along(pat), function(i) paste(c(sprintf("Patient %d", i), "", w(f4(pat[i]), i + 10)), collapse = "\t"), ""))
writeLines(c("Sample\tIL-6 (pg/mL)\tWell 1\tWell 2", rows), "il6.tsv")
s <- list(table = "il6.tsv", values_name = "Absorbance at 450 nm",
          xy = list(kind = "standard", x_column = 1L, names_column = 0L, dilution = 2, x_name = "IL-6", x_unit = "pg/mL",
                    series = list(list(name = "A450", columns = 2:3, reps = c("Well 1", "Well 2")))),
          output = "out", figure = list(file = file.path(getwd(), "std.png"), width = 5, height = 4, dpi = 100))
r <- sandhill_compare$run(s)
u <- r$xy$unknowns
stopifnot(r$xy$model == "standard4", r$xy$suggested == "standard4", nrow(u) == 8L)
stopifnot(u$status[u$row == "Patient 3"] == "below", u$status[u$row == "Patient 7"] == "above",
          is.na(u$plate[u$row == "Patient 7"]), sum(u$status == "inside") == 6L)
# Read off and multiplied by the dilution: within 5% of what was made.
inside <- u[u$status == "inside", ]
made <- c(18, 42, 4, 130, 9, 260, 1200, 66)[match(inside$row, sprintf("Patient %d", 1:8))]
stopifnot(all(abs(inside$sample / made - 1) < 0.05), all(abs(inside$sample - inside$plate * 2) < 1e-9))
stopifnot(all(r$xy$standards$percent > 80 & r$xy$standards$percent < 120),
          any(grepl("Each standard read back from the curve is", r$checks$text, fixed = TRUE)),
          any(grepl("Patient 7 is above the highest standard", r$checks$text, fixed = TRUE)),
          any(grepl("never as 0", r$checks$text, fixed = TRUE)),
          any(grepl("span a 130-fold range and lie on no straight line", r$checks$text, fixed = TRUE)))
# The range has the article its number is said with.
eighty <- c(729, 243, 81, 27, 9)
writeLines(c("Sample\tIL-6 (pg/mL)\tWell 1\tWell 2",
             vapply(seq_along(eighty), function(i) paste(c(sprintf("Standard %d", i), eighty[i], w(f4(eighty[i]), i)), collapse = "\t"), ""),
             paste(c("Patient 1", "", w(f4(50), 11)), collapse = "\t")), "eighty.tsv")
s8 <- s; s8$table <- "eighty.tsv"; s8$figure <- NULL; s8$output <- NULL
r8 <- sandhill_compare$run(s8)
if (!any(grepl("span an 81-fold range", r8$checks$text, fixed = TRUE))) stop(paste(r8$checks$text, collapse = " | "))
stopifnot(startsWith(r$sentence, "6 of the 8 samples are inside the standards"), file.exists("std.png"), file.exists("out/unknowns.tsv"))
# A standard read back outside 80 to 120% is named.
bad <- readLines("il6.tsv"); bad[4] <- sub("\t[0-9.]+\t[0-9.]+$", "\t1.40\t1.42", bad[4]); writeLines(bad, "bad.tsv")
s$table <- "bad.tsv"; s$figure <- NULL; s$output <- NULL
rb <- sandhill_compare$run(s)
stopifnot(any(grepl("outside 80 to 120% of what", rb$checks$text, fixed = TRUE)))
# A BCA: standards on a straight line, so the line is suggested.
bca <- c(2000, 1500, 1000, 750, 500, 250, 125, 25, 0)
ab <- function(x, k) round(0.095 + 0.00105 * x + 0.004 * sin(k), 3)
writeLines(c("Sample\tBSA (ug/mL)\tWell 1\tWell 2",
             vapply(seq_along(bca), function(i) paste(c(sprintf("S%d", i), bca[i], ab(bca[i], i), ab(bca[i], i + 9)), collapse = "\t"), ""),
             paste(c("Lysate 1", "", ab(830, 20), ab(830, 21)), collapse = "\t")), "bca.tsv")
rl <- sandhill_compare$run(list(table = "bca.tsv", values_name = "Absorbance at 562 nm",
  xy = list(kind = "standard", x_column = 1L, names_column = 0L, x_name = "BSA", x_unit = "ug/mL",
            series = list(list(name = "A562", columns = 2:3, reps = c("Well 1", "Well 2"))))))
stopifnot(rl$xy$model == "standard_line", abs(rl$xy$unknowns$plate - 830) < 15)
"#;
    r_code(&rscript, dir.path(), code);
}

/// How well an amount is known (Juanjose, 2026-12-29), by one rule for
/// the four numbers and the straight line. Standards that nowhere tell an
/// amount to within 20% give none, and the sentence, the figure, the table,
/// the methods and the file say it; an amount that may be more than 20% off
/// has its range, in the file in columns of its own; too few standards to
/// check it give the amounts as before, and say so.
#[test]
fn a_standard_curve_gives_the_amounts_that_it_knows() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = r#"
read <- function(x, y, u, ...) {
  wells <- function(v) apply(rbind(v), 1L, paste, collapse = "\t")
  writeLines(c(paste(c("Sample", "IL-6 (pg/mL)", paste("Well", seq_len(ncol(y)))), collapse = "\t"),
               paste(paste("Standard", seq_along(x)), x, wells(y), sep = "\t"), paste(paste("Patient", seq_len(nrow(u))), "", wells(u), sep = "\t")), "t.tsv")
  r <- sandhill_compare$run(list(table = "t.tsv", values_name = "Absorbance", output = "out", figure = list(file = "f.png", format = "object", width = 5, height = 4),
    xy = c(list(kind = "standard", x_column = 1L, names_column = 0L, x_name = "IL-6", x_unit = "pg/mL",
                series = list(list(name = "A", columns = 1L + seq_len(ncol(y)), reps = paste("Well", seq_len(ncol(y)))))), list(...))))
  p <- sandhill_compare$kept$plot
  shapes <- unlist(lapply(p$layers, function(l) if (inherits(l$geom, "GeomPoint")) l$aes_params$shape))
  list(r = r, u = r$xy$unknowns, file = if (!is.null(r$xy)) read.delim("out/unknowns.tsv", check.names = FALSE), triangles = 24 %in% shapes,
       under = gsub("\n", " ", p$labels$caption), all = paste(c(r$sentence, r$checks$text, r$why, r$methods), collapse = "\n"))
}
says <- function(x, ...) for (w in c(...)) if (!grepl(w, x, fixed = TRUE)) stop(sprintf("no “%s” in: %s", w, x))
two <- function(...) matrix(c(...), ncol = 2L, byrow = TRUE)
x <- 400 / 2^(0:7)
flat <- two(.134, .147, .132, .129, .127, .119, .113, .103, .109, .111, .106, .097, .103, .095, .105, .102)
samples <- two(.105, .105, .108, .11, .133, .129)
cant <- "These standards can't tell a low amount from a high one"

# Hardly rising, an S and a line, and a line of scatter alone.
bsa <- two(.094, .1, .098, .101, .102, .107, .093, .093, .101, .108)
for (d in list(read(x, flat, samples), read(x, flat[c(2L, 8L, 5L, 1L, 6L, 3L, 7L, 4L), ], samples, model = "standard_line"), read(c(200, 150, 100, 50, 25), bsa, samples, dilution = 5))) {
  says(d$r$sentence, cant, "is an amount known to within 20%. No sample was read off.")
  says(d$under, cant, "no sample was read off")
  says(d$r$methods, "over the limit of 20%", "Sanz et al. 2017", "so no sample was read off")
  stopifnot(!d$triangles, d$u$status == "not read off", is.na(unlist(d$u[c("plate", "sample", "low", "high")])),
            is.na(unlist(d$file[c("plate", "sample", "sample_low", "sample_high")])), grepl("no amount to within 20%", d$file$note),
            !grepl("lie on a straight line|ilute|inside the standards|NA%|read off the curve", d$all))
}
says(d$all, "The standards span only an 8-fold range, too little for an S", "at 1111%", "25 pg/mL below 0")

# A weak curve: one sample in its flat end, and the amounts as before.
weak <- two(.413, .433, .339, .328, .254, .243, .176, .163, .133, .136, .109, .1, .094, .087, .09, .087)
d <- read(x, weak, two(.102, .101, .125, .124, .312, .301), dilution = 2)
stopifnot(d$triangles, d$u$status == "inside", is.finite(d$u$low) == c(TRUE, FALSE, FALSE), abs(d$u$low[1L] - 11.746) < 0.01, abs(d$u$high[1L] - 37.909) < 0.01,
          abs(d$u$sample - c(21.101, 44.358, 323.48)) < 0.01, abs(d$file$sample / d$u$sample - 1) < 1e-9, abs(d$file$sample_low[1L] / d$u$low[1L] - 1) < 1e-9, grepl("20% off", d$file$note[1L]),
          !nzchar(d$file$note[-1L]))
says(d$all, "3 of the 3 samples are inside", "Patient 1 may be more than 20% off: its 95% range stands beside it", "within the limit of 20%", "1 sample over 20% is given with its 95% range")
says(d$under, "Lines through them: the 95% range")
# An end outside the standards is said as that.
off <- weak
off[5L, ] <- 1.5 * off[5L, ]
d <- read(x, off, two(.102, .101, .125, .124, .312, .301))
stopifnot(d$file$sample_low[1L] == "<3.125")

# As many numbers as wells: nothing is left over to check them by.
d <- read(c(400, 100, 25, 6.25), cbind(c(2.1, 1.05, .36, .13)), cbind(c(.5, 1.2)))
stopifnot(d$triangles, d$r$xy$withheld == "", d$u$status == "inside", is.finite(d$u$sample), is.na(d$u$low), grepl("too few standards to check", d$file$note))
for (said in c(d$r$sentence, d$under)) says(said, "how well the amounts are known can't be checked")
says(d$all, "as many numbers as there are standards' wells (4)", "could not be worked out")

# Standards of nothing but scatter whose curve looks well known all the same: a
# step between two of them, and four single wells that go up and down. The
# page, the figure, the methods and the file say why nothing is read off.
none <- function(d, sentence, check, methods, note, withheld = "many curves") {
  stopifnot(d$r$xy$withheld == withheld)
  says(d$r$sentence, paste0(cant, ": ", sentence, ". No sample was read off."))
  says(d$r$checks$text[d$r$checks$kind == "flat"], check, "Look whether the right rows are the standards")
  says(d$r$methods, methods, "so no sample was read off.")
  says(d$under, cant, "no sample was read off")
  stopifnot(!d$triangles, d$u$status == "not read off", is.na(unlist(d$u[c("plate", "sample", "low", "high")])), is.na(unlist(d$file[c("plate", "sample")])), d$file$note == note,
            !grepl("within the limit|inside the standards|read off the curve|less sure", d$all))
}
one <- function(...) cbind(c(...))
step <- function(d, from, to) none(d, "many different curves fit them as well as this one", sprintf("The curve goes from %s at the lowest standard to %s at the highest, and others with different ends and slopes go through the wells as closely.", from, to),
                                   "The standards do not settle the curve's four numbers", "many curves fit the standards as well")
step(read(1000 / 3^(0:4), one(.04, .04, .039, .036, .036), one(.0375, .0395, .0385)), "0.036", "0.04")
step(read(1000 / 4^(0:3), one(.03, .041, .039, .035), one(.032, .0325)), "0.0383", "0.03")
bent <- read(1000 / 4^(0:3), one(.097, .095, .113, .112), one(.102, .099))
none(bent, "there is one well of each standard, and their readings don't go one way", "From the lowest standard to the highest they read 0.112, 0.113, 0.095 and 0.097.",
     "could not be worked out, and the standards' readings do not go one way", "the standards don't go one way", "no order")
says(bent$all, "Add standards, or a second well of each.")
beads <- read(1000 / 5^(0:3), one(10.6, 11.4, 12.7, 8.8), one(11.95, 9.5), weights = "auto")
step(beads, "8.8", "11.6")
says(beads$all, "The curve could not be weighted by 1/Y²: no curve was found that way. Every well weighs the same instead.")
# On a straight line: five standards that happen to go one way, in one well
# each, typed twice, and as fluorescence; and with the blank taken off.
line <- function(d, from, to, least) none(d, "from the lowest to the highest they change by little more than wells differ by chance",
  sprintf("The line goes from %s at the lowest standard to %s at the highest. A well is taken to scatter by at least %s, and then no amount is known to within 20%%.", from, to, least),
  sprintf("by the scatter seen, and over the limit of 20%% (as in drLumi: Sanz et al. 2017) with a well scattering by at least %s", least), "the standards change too little to tell an amount", "little change")
to_2000 <- c(2000, 1500, 1000, 500, 250)
chance <- one(.1, .098, .097, .095, .094)
line(read(to_2000, chance, one(.096, .099)), "0.0941", "0.1", "3% of what the standards read (0.0029 here)")
line(read(to_2000, cbind(chance, chance), two(.096, .096)), "0.0941", "0.1", "3% of what the standards read (0.0029 here)")
line(read(to_2000, 1e4 * chance, one(960, 990)), "941", "1,000", "3% of what the standards read (29 here)")
line(read(c(to_2000, 0), one(.004, .003, .002, .001, .001, 0), one(.0025, .0015)), "0.000649", "0.00396", "0.005, as absorbance does also where the blank was taken off")
# Weak ones that do tell an amount keep the ones they had.
for (d in list(list(read(to_2000, one(.155, .139, .127, .111, .104), one(.12, .147)), c(800.68, 1735.64)),
               list(read(c(to_2000, 0), one(.052, .041, .026, .014, .006, 0), one(.03, .019)), c(1133.84, 717.17))))
  stopifnot(d[[1L]]$r$xy$model == "standard_line", d[[1L]]$r$xy$withheld == "", d[[1L]]$u$status == "inside", abs(d[[1L]]$u$sample - d[[2L]]) < 0.01)
# Two that read alike are not going back.
d <- read(c(400, 100, 25, 6.25), one(2.1, 1.05, .13, .13), one(.5, 1.2))
stopifnot(d$u$status == "inside")

# Good standards from 0 up (3.5 / (1 + 269 / x), and scatter): the differences
# that nls takes by itself found them no curve.
good <- two(2.113, 2.038, 1.467, 1.49, .933, .925, .545, .557, .29, .295, .151, .157, .082, .081, .04, .041)
d <- read(x, good, two(.4, .4, .061, .06))
if (is.null(d$u)) stop(d$r$sentence)
stopifnot(d$u$status == "inside", abs(d$u$sample / (269 * c(0.4, 0.0605) / (3.5 - c(0.4, 0.0605))) - 1) < 0.02, abs(d$r$xy$standards$percent - 100) < 10)

# No curve: the end of the S is out of sight, or they hardly change.
late <- two(.401, .416, .302, .306, .253, .242, .188, .196, .146, .141, .101, .112, .099, .097)
says(read(1000 / 2^(0:6), late, cbind(.2, .21))$all, "They are still rising at 1,000 pg/mL, the highest", "Add a higher standard")
# Going up and down, by more than the wells differ, is not rising on. Where the
# highest standards read low again, no computer's rounding finds a curve;
# of those that hardly change R finds one on some computers, and it
# reads nothing off.
hook <- read(c(300, 100, 30, 10, 3, 1), two(.1, .101, .5, .501, .9, .91, .52, .5, .3, .31, .1, .1), samples)$all
says(hook, "Four numbers do not describe them", "No sample was read off")
up <- read(c(300, 100, 30, 10, 3, 1), two(.12, .121, .1, .101, .11, .111, .09, .091, .12, .121, .1, .101), samples)$all
says(up, "No sample was read off")
stopifnot(!grepl("still rising", c(hook, up)))
says(read(x, two(.1, .104, .097, .1, .103, .1, .099, .102, .101, .097, .1, .1, .104, .1, .098, .102), samples)$all, "No sample was read off")
"#;
    r_code(&rscript, dir.path(), code);
}

/// How likely it is that so many wells or experiments share a reading of so many
/// whole steps, scattering by 3%: over every step that they could share, and
/// the places where the first can lie.
const AGREE_BY_CHANCE: &str = r#"
alike <- function(reading, times) {
  s <- 0.03 * abs(reading)
  if (s == 0) return(1)
  if (s > 30) return(1 / (sqrt(times) * (sqrt(2 * pi) * s)^(times - 1)))
  steps <- -ceiling(9 * s + 1):ceiling(9 * s + 1)
  mean(vapply((1:100 - 0.5) / 100, function(at) sum((pnorm((steps + 1 - at) / s) - pnorm((steps - at) / s))^times), numeric(1)))
}
"#;

/// Standards of which one reading was typed more than once (Juanjose, 2026-12-30):
/// one warning, in the same words for four numbers and a straight line, and
/// no number changes. Real wells that happen to agree, as readings in coarse
/// steps, at 0 or at the reader's limit do, have none. The same for the wells of
/// every sample, judged together: two wells of one alone tell nothing. Then any
/// standards, with the chance worked out another way.
#[test]
fn standards_and_samples_typed_more_than_once_are_told() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let cases = std::env::var("PROPTEST_CASES").unwrap_or_else(|_| "256".into());
    let code = format!("cases <- {cases}L\n")
        + AGREE_BY_CHANCE
        + r#"
read <- function(x, y, u = rbind(c(0.5, 0.52, 0.51, 0.53)[seq_len(NCOL(y))]), model = NULL) {
  y <- cbind(y)
  wells <- paste("Well", seq_len(ncol(y)))
  writeLines(c(paste(c("Sample", "BSA", wells), collapse = "\t"), paste(paste("Standard", seq_along(x)), x, apply(y, 1L, paste, collapse = "\t"), sep = "\t"),
               paste(paste("Lysate", seq_len(nrow(u))), "", apply(u, 1L, paste, collapse = "\t"), sep = "\t")), "t.tsv")
  sandhill_compare$run(list(table = "t.tsv", values_name = "A", xy = list(kind = "standard", x_column = 1L, names_column = 0L, x_name = "BSA", model = model,
    series = list(list(name = "A", columns = 1L + seq_along(wells), reps = wells)))))
}
said <- c("Every standard's wells read exactly the same, as when one reading is typed more than once. Each counts as a well of its own, so the plate looks more exact than it is. If they are copies, type each reading once.",
          "Every sample's wells read exactly the same, as when one reading is typed more than once. Each counts as a well of its own, so the amounts look more exact than they are. If they are copies, type each reading once.",
          "Every standard's and every sample's wells read exactly the same, as when one reading is typed more than once. Each counts as a well of its own, so the plate looks more exact than it is. If they are copies, type each reading once.")
# `yes`: which of the three, or none.
told <- function(name, r, yes) {
  of <- r$checks[r$checks$kind %in% c("copies", "sample_copies"), ]
  if (is.null(r$xy) || nrow(of) != (yes > 0) || any(of$level != "warn" | of$text != said[as.integer(yes)] | of$kind != if (yes == 2) "sample_copies" else "copies"))
    stop(name, ": ", paste(c(r$sentence, of$text), collapse = " | "))
  invisible(r)
}
x <- 400 / 2^(0:7)
s <- c(2.113, 1.467, .933, .545, .29, .151, .082, .042)
line <- c(2.195, 1.67, 1.145, .62, .36, .23)
to_2000 <- c(2000, 1500, 1000, 500, 250, 125)
for (wells in 2:4) {
  told("an S", read(x, replicate(wells, s)), TRUE)
  told("a line", read(to_2000, replicate(wells, line)), TRUE)
}
stopifnot(read(x, cbind(s, s))$xy$model == "standard4", read(to_2000, cbind(line, line))$xy$model == "standard_line")
scatter <- c(.1, .098, .097, .094, .097, .093)
told("a plate without a signal", read(to_2000, cbind(scatter, scatter), rbind(c(.096, .097))), TRUE)
told("each standard in two rows", read(rep(x, 2), c(s, s)), TRUE)
told("the blank's own two wells", read(c(x, 0), cbind(c(s, .011), c(s, .013))), TRUE)
told("a well missing", read(x, cbind(s, replace(s, 3, ""))), TRUE)
told("one well of each", read(x, s), FALSE)
told("one standard of two wells", read(x, cbind(s, replace(rep("", 8), 1, s[1]))), FALSE)
told("only the blank alike", read(c(x, 0), cbind(c(s, .011), c(s + .001, .011))), FALSE)
for (i in 1:8) told("all but one", read(x, cbind(s, replace(s, i, s[i] + .001))), FALSE)
told("two of three wells", read(x, cbind(s, s, s + .001)), FALSE)
# As they are written: to 0.01 it takes more of them, to 0.1 nothing tells.
told("to 0.01", read(x, round(cbind(s, s), 2)), TRUE)
for (off in c(0, .055)) told("to 0.1", read(x, round(cbind(s, s) + .05, 1) - off), FALSE)
told("whole numbers", read(x, round(10 * cbind(s, s))), FALSE)
told("many of them", read(x, round(1e4 * cbind(s, s))), TRUE)
# At 0 and at the limit. Two standards between them don't tell.
limits <- c(4, 4, 4, 1.21, .34, 0, 0, 0)
told("at the limits", read(x, cbind(limits, limits), model = "standard4"), FALSE)
# The samples', with the standards' or without. Two wells of one sample alone, or
# of any in coarse steps, agree by chance; and one that differs is enough.
u <- c(1.108, .737, .412, .263)
real <- cbind(s, s + .003)
told("the whole plate", read(x, cbind(s, s), cbind(u, u)), 3)
for (wells in 2:4) told("the samples", read(x, real, replicate(wells, u)[, 1:2]), 2)
told("one beside a single well", read(x, real, rbind(cbind(u, u), c(.9, ""))), 2)
told("one sample", read(x, real, rbind(c(.412, .412))), FALSE)
told("one sample in three wells", read(x, cbind(real, s), rbind(c(.412, .412, .412))), 2)
told("one sample beside single wells", read(x, real, rbind(c(1.108, 1.108), cbind(u[-1], ""))), FALSE)
for (i in 1:4) told("all but one sample", read(x, real, cbind(u, replace(u, i, u[i] + .001))), FALSE)
told("samples to 0.1", read(x, round(cbind(s, s + .06), 1), round(cbind(u, u), 1)), FALSE)
once <- read(x, real, cbind(u, ""))$xy$unknowns; twice <- read(x, real, cbind(u, u))$xy$unknowns
stopifnot(identical(once$sample, twice$sample))

# Any of them, from the whole steps that they read.
seen <- c(told = 0, chance = 0, differ = 0)
for (i in seq_len(cases)) {
  set.seed(i)
  n <- sample(4:9, 1L)
  wells <- sample(2:4, 1L)
  at <- 1000 / 2^(seq_len(n) - 1L)
  most <- 10^runif(1, 0.3, 4.5)
  true <- most * at / (at + 10^runif(1, 1, 3.5))
  y <- replicate(wells, round(true * rnorm(n, 1, if (runif(1) < 0.8) 0 else 0.02)))
  off <- if (runif(1) < 0.3) y[n, 1L] else 0
  whole <- c(y) - off
  steps <- max(which(vapply(1:2000, function(by) all((whole - whole[1L]) %% by == 0), NA)))
  unit <- 10^-sample(0:4, 1L)
  got <- sandhill_xy$typed_twice(split(whole * unit, rep(at, wells)), whole * unit)
  same <- all(y == y[, 1L])
  first <- (y[, 1L] - off) / steps
  if (length(unique(first)) == 1L) next
  chance <- prod(vapply(first[!(first %in% range(first) & first %in% first[duplicated(first)])], alike, numeric(1), times = wells))
  if (same && abs(chance / 0.001 - 1) < 0.02) next
  if (got != (same && chance < 0.001)) stop(sprintf("case %d: %s, though %s and the chance is %.3g: %s", i, if (got) "told" else "not told", if (same) "alike" else "not alike", chance, toString(first)))
  kind <- if (!same) "differ" else if (got) "told" else "chance"
  seen[kind] <- seen[kind] + 1
}
if (cases >= 250L && any(seen < 5)) stop("too few of a kind: ", paste(names(seen), seen, collapse = ", "))
cat(names(seen), "\n", seen, "\n")
"#;
    r_code(&rscript, dir.path(), &code);
}

/// How much each well weighs (Juanjose, 2026-12-29: "自动选"): the same up to a
/// reading of 10, by 1/Y² above, or as picked; the page, the figure, the
/// methods and the file say which, and what it was judged by. A script or a
/// table from before asks for nothing and keeps its numbers. Readings that
/// can't be weighted are fitted as before, and that is said.
#[test]
fn a_standard_curve_is_weighted_by_what_its_standards_read() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = r#"
read <- function(x, y, u, ...) {
  wells <- function(v) apply(rbind(v), 1L, paste, collapse = "\t")
  writeLines(c("Sample\tIL-6 (pg/mL)\tWell 1\tWell 2", paste(paste("Standard", seq_along(x)), x, wells(y), sep = "\t"),
               paste(paste("Patient", seq_len(nrow(u))), "", wells(u), sep = "\t")), "t.tsv")
  r <- sandhill_compare$run(list(table = "t.tsv", values_name = "Signal", output = "out", figure = list(file = "f.png", format = "object", width = 5, height = 4),
    xy = c(list(kind = "standard", x_column = 1L, names_column = 0L, x_name = "IL-6", x_unit = "pg/mL",
                series = list(list(name = "A", columns = 2:3, reps = c("Well 1", "Well 2")))), list(...))))
  list(r = r, u = r$xy$unknowns, weights = r$xy$weights, said = r$checks[r$checks$kind == "weights", ], file = read.delim("out/unknowns.tsv"),
       under = gsub("\n", " ", sandhill_compare$kept$plot$labels$caption))
}
says <- function(x, ...) for (w in c(...)) if (!grepl(w, x, fixed = TRUE)) stop(sprintf("no “%s” in: %s", w, x))
two <- function(...) matrix(c(...), ncol = 2L, byrow = TRUE)
numbers <- function(d) d$r$xy[c("params", "unknowns", "standards")]

# A plate of fluorescence: the samples hold 2, 6 and 150 pg/mL.
x <- 2000 / 3^(0:7)
mfi <- two(28960, 32670, 19520, 21860, 9717, 11110, 3541, 3860, 1203, 1181, 383.8, 354.5, 132.9, 129.9, 61, 63.6)
u <- two(95.83, 105.8, 277.3, 290.8, 7390, 7610)
auto <- read(x, mfi, u, weights = "auto")
stopifnot(auto$weights == "1/Y2", auto$said$level == "ok", auto$file$weights == "1/Y2", abs(auto$u$sample / c(2, 6, 150) - 1) < 0.06, is.na(auto$u$low))
says(auto$said$text, "weighted by 1/Y²", "the standards read up to 30,800, above 10, so they are taken for fluorescence or luminescence",
     "If they are absorbance in thousandths (2,500 for 2.5), pick “Every well the same” in Change…")
says(auto$r$methods, "each well weighted by 1/Y², Y being the curve's own", "read up to 30,800, above 10 (Azadeh et al. 2018)")
says(auto$under, "The curve is weighted by 1/Y².")

# The way before, picked or in a script from then: that curve's own numbers,
# which read the 2 pg/mL half too high.
same <- read(x, mfi, u, weights = "equal")
fit <- sandhill_xy$fit_one("standard4", c(rep(x, 2)), c(mfi))
stopifnot(same$weights == "equal", abs(same$u$plate / sandhill_xy$read_back(fit, rowMeans(u)) - 1) < 1e-5, identical(numbers(read(x, mfi, u)), numbers(same)),
          same$u$sample[1L] > 2.9, is.finite(same$u$low[1:2]))
says(same$said$text, "Every well weighs the same", "the low amounts are the least sure", "Automatic in Change… weights them by 1/Y²")
says(same$r$methods, "(R's nls), every well weighing the same;")
says(same$under, "Every well weighs the same.")
one <- read(x, mfi, u, weights = "1/Y")
stopifnot(one$weights == "1/Y", abs(one$u$sample / c(2, 6, 150) - 1) < 0.1)
says(paste(one$said$text, one$under, one$r$methods), "weighted by 1/Y, as picked", "The curve is weighted by 1/Y.", "each well weighted by 1/Y, Y")

# Absorbance: Automatic changes no number, a highest reading of 10 included,
# of a curve that falls too.
od <- mfi / 12000
for (d in list(list(od, u / 12000), list(10 * od / rowMeans(od)[1L], u / 3000), list(3.2 - od, 3.2 - u / 12000))) {
  a <- read(x, d[[1L]], d[[2L]], weights = "auto")
  stopifnot(a$weights == "equal", identical(numbers(a), numbers(read(x, d[[1L]], d[[2L]]))))
  says(a$said$text, "Every well weighs the same: the standards read up to", "10 or less, as absorbance does")
}
stopifnot(read(x, 10.1 * od / rowMeans(od)[1L], u, weights = "auto")$weights == "1/Y2", read(x, 3e4 - 0.9 * mfi, 3e4 - u, weights = "auto")$weights == "1/Y2")
# In thousandths it is taken for fluorescence, and picking the same for all
# gives what the absorbance itself does.
milli <- read(x, 1000 * od, u / 12, weights = "auto")
stopifnot(milli$weights == "1/Y2", abs(read(x, 1000 * od, u / 12, weights = "equal")$u$sample / read(x, od, u / 12000)$u$sample - 1) < 1e-4)

# A reading of 0 can't be weighted: as before, said, by the standard's name.
none <- mfi - 62
none[8L, 1L] <- 0
z <- read(x, none, u - 62, weights = "auto")
stopifnot(z$weights == "equal", z$said$level == "warn", identical(numbers(z), numbers(read(x, none, u - 62))))
says(z$said$text, "could not be weighted by 1/Y²: Standard 8 reads 0 or below. Every well weighs the same instead")
says(z$r$methods, "every well weighing the same (it could not be weighted: Standard 8 reads 0 or below)")
# Good standards that R's port gives up on beside the answer, from where it
# starts: a start a little off finds it.
hard <- two(684.8, 683.8, 629.1, 593.8, 488.6, 495.9, 335.6, 322.3, 172, 169.4, 80.16, 78.25, 32.69, 33.51, 13.19, 12.98, 5.182, 5.103, 1.989, 2.035)
h <- read(1000 / 3^(0:9), hard, two(100, 102), weights = "1/Y")
stopifnot(h$weights == "1/Y", all(abs(h$r$xy$standards$percent - 100) < 10))
# A straight line has no weights.
line <- read(x, mfi, u, model = "standard_line", weights = "auto")
stopifnot(is.null(line$weights), !nrow(line$said), is.null(line$file$weights), !grepl("weigh", paste(line$under, line$r$methods)))
"#;
    r_code(&rscript, dir.path(), code);
}

/// The blank is compared with the standards before anything is said of it
/// (Juanjose, 2026-12-29): below every one, or not told from which, up to
/// what amount, and which samples that takes in; by its mean and 2 SD, or
/// its one well. Alike on a line, the other way round where the readings
/// fall, and with every amount as it was. Without a blank none is spoken of.
#[test]
fn a_blank_is_compared_with_the_standards() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = r#"
read <- function(x, y, u, ...) {
  wells <- function(v) { v <- rbind(v); v[] <- ifelse(is.na(v), "", v); apply(v, 1L, paste, collapse = "\t") }
  writeLines(c("Sample\tIL-6 (pg/mL)\tWell 1\tWell 2", paste(paste("Standard", seq_along(x)), x, wells(y), sep = "\t"),
               paste(paste("Patient", seq_len(nrow(u))), "", wells(u), sep = "\t")), "t.tsv")
  r <- sandhill_compare$run(list(table = "t.tsv", values_name = "Signal", output = "out", figure = list(file = "f.png", format = "object", width = 5, height = 4),
    xy = c(list(kind = "standard", x_column = 1L, names_column = 0L, x_name = "IL-6", x_unit = "pg/mL",
                series = list(list(name = "A", columns = 2:3, reps = c("Well 1", "Well 2")))), list(...))))
  list(r = r, said = r$checks[r$checks$kind == "blank", ], like = which(r$xy$unknowns$like_blank), noted = which(grepl("can't be told from the blank", read.delim("out/unknowns.tsv")$note)),
       under = gsub("\n", " ", sandhill_compare$kept$plot$labels$caption))
}
two <- function(...) matrix(c(...), ncol = 2L, byrow = TRUE)
x <- c(400, 200, 100, 50, 25, 12.5, 6.25, 3.125)
od <- two(2.169, 2.14, 1.527, 1.629, 1.049, 1.051, .623, .651, .363, .367, .201, .2, .121, .124, .078, .09)
u <- two(.164, .158, .1, .105, .764, .776, 1.3, 1.2)
none <- read(x, od, u)
if (nrow(none$said) || length(none$like) || any(grepl("blank", c(none$r$sentence, none$under, none$r$methods)))) stop("a blank that isn't there")
# With a blank: what is said, the level, the samples like it; no amount moves.
given <- function(what, blank, level, like, ..., y = od, s = u, dil = 1, from = x, bare = none) {
  b <- read(c(from, 0), rbind(y, blank), s, dilution = dil)
  if (!identical(b$said$level, level)) stop(sprintf("%s: %s: %s", what, b$said$level, b$said$text))
  if (!identical(as.integer(like), b$like) || !identical(b$like, b$noted)) stop(sprintf("%s: like the blank: %s", what, toString(b$like)))
  if (!is.null(bare) && !identical(b$r$xy$unknowns$plate, bare$r$xy$unknowns$plate)) stop(sprintf("%s: other amounts", what))
  all <- paste(b$said$text, b$r$sentence, b$under, b$r$methods)
  for (w in c(...)) if (!grepl(w, all, fixed = TRUE)) stop(sprintf("%s: no “%s” in: %s", what, w, all))
  if (level == "ok" && grepl("can't be told", all)) stop(sprintf("%s: %s", what, all))
}
given("low", c(.048, .05), "ok", NULL, "The blank is below every standard: its 2 wells read 0.049 on average, 0.0518 with 2 SDs added, and the lowest standard reads 0.084. It is not drawn: the tenfold axis has no 0.",
      "Every standard read above the mean of the blank's 2 wells plus 2 SD (0.0518).")
given("one well", c(.048, NA), "ok", NULL, "its one well reads 0.048 (one well tells no scatter), and the lowest standard reads 0.084", "Every standard read above the blank's one well (0.048).")
given("two standards", c(.118, .124), "warn", 2, dil = 2,
      "The blank isn't below every standard: its 2 wells read 0.121 on average, 0.129 with 2 SDs added, and the standards at 3.125 and 6.25 pg/mL read no higher. A sample of 6.69 pg/mL or less on the plate (13.4 in the sample) can't be told from the blank: don't trust the amount of Patient 2.",
      "read off the curve. Patient 2 can't be told from the blank.", "Every well weighs the same. A sample of 6.69 pg/mL or less can't be told from the blank.",
      "2 standards did not read above the mean of the blank's 2 wells plus 2 SD (0.129); a sample of 6.69 pg/mL or less on the plate can't be told from the blank.")
# As high as a standard, to the last digit, is not below it.
given("equal", c(.084, .084), "warn", NULL, s = u[-2L, ], bare = NULL, "the standard at 3.125 pg/mL reads no higher. A sample of 3.52 pg/mL or less can't be told from the blank. No amount given here is that low.")
# Its mean is below every standard, and one of its wells is not.
given("scattered", c(.05, .11), "warn", 1:2, "its 2 wells read 0.08 on average, 0.165 with 2 SDs added, and the standards at 3.125 and 6.25 pg/mL read no higher", "don't trust the amounts of Patient 1 and Patient 2.")
given("five", c(.95, .97), "warn", 1:3, "the 5 standards from 3.125 to 50 pg/mL read no higher")
given("all", c(2.4, 2.5), "warn", 1:4, "The blank isn't below any standard: its 2 wells read 2.45 on average, 2.59 with 2 SDs added. Where readings rise as the amount goes up, a blank reads the lowest, so look whether the right row has the 0. As it is, no sample can be told from the blank.",
      "read off the curve. No sample can be told from the blank.", "8 standards did not read above the mean of the blank's 2 wells plus 2 SD (2.59); no sample can be told from the blank.")
odd <- od
odd[5L, ] <- c(.05, .051)
given("one odd standard", c(.058, .06), "warn", NULL, y = odd, bare = NULL, "and the standard at 25 pg/mL reads no higher, though lower ones read above it. Look at its wells.")
# Readings that fall as the amount goes up.
down <- read(x, 3.2 - od, 3.2 - u)
given("falling", c(3.16, 3.15), "ok", NULL, y = 3.2 - od, s = 3.2 - u, bare = down, "The blank is above every standard: its 2 wells read 3.16 on average, 3.14 with 2 SDs taken off, and the lowest standard reads 3.12.", "Every standard read below the mean of the blank's 2 wells minus 2 SD (3.14).")
given("falling, two standards", c(3.08, 3.09), "warn", 2, y = 3.2 - od, s = 3.2 - u, bare = down, "The blank isn't above every standard: its 2 wells read 3.08 on average, 3.07 with 2 SDs taken off, and the standards at 3.125 and 6.25 pg/mL read no lower. A sample of 6.67 pg/mL or less can't")
given("falling, a blank without the label", c(.05, .052), "warn", 1:4, y = 3.2 - od, s = 3.2 - u, bare = down, "The blank isn't above any standard", "Where readings fall as the amount goes up, a blank reads the highest, so look whether the right row has the 0.")
# On a line, whose fit has the blank in it.
bca <- cbind(c(2.2, 1.68, 1.15, .89, .62, .36, .23), c(2.21, 1.67, 1.16, .88, .63, .35, .24))
to <- c(2000, 1500, 1000, 750, 500, 250, 125)
given("a line", c(.1, .102), "ok", NULL, y = bca, s = two(.97, .98), from = to, bare = NULL, "The blank is below every standard: its 2 wells read 0.101 on average, 0.104 with 2 SDs added, and the lowest standard reads 0.235.")
given("a line, one standard", c(.235, .265), "warn", 1, y = bca, s = two(.27, .28, .97, .98), from = to, bare = NULL, "and the standard at 125 pg/mL reads no higher. A sample of 147 pg/mL or less", "don't trust the amount of Patient 1.")
"#;
    r_code(&rscript, dir.path(), code);
}

/// Any standards, an S or a line, in one well or three, with scatter, a bad
/// one or no signal: the rule holds against the curve's numbers moved one by
/// one, no sample is given where they tell nothing, a range is around its
/// amount, and neither the unit of X nor the scale of Y changes any of it. A
/// line's wells are held to a least scatter too, which goes by what they read.
/// A case is three fits: a quarter of `PROPTEST_CASES`, as the weekly checks
/// set it. A curve of four numbers has any of the weights.
#[test]
fn any_standards_are_judged_by_what_their_curve_knows() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let cases = std::env::var("PROPTEST_CASES").unwrap_or_else(|_| "256".into());
    let code = format!("cases <- {cases}L %/% 4L\n")
        + r#"
xy <- sandhill_xy
read <- function(x, y, u, m, by = 1, line, weights) {
  cells <- function(v) apply(matrix(sprintf("%.10g", v), ncol = m), 1L, paste, collapse = "\t")
  writeLines(c(paste(c("Sample", "X", paste("Well", seq_len(m))), collapse = "\t"), paste(paste0("S", seq_along(x)), sprintf("%.10g", x * by), cells(y), sep = "\t"),
               paste(paste0("U", seq_len(nrow(u))), "", cells(u), sep = "\t")), "t.tsv")
  suppressWarnings(sandhill_compare$run(list(table = "t.tsv", values_name = "A", xy = list(kind = "standard", x_column = 1L, names_column = 0L, x_name = "X",
    model = line, weights = weights, dilution = 4, series = list(list(name = "A", columns = 1L + seq_len(m), reps = paste("Well", seq_len(m))))))))
}
# An error of log10 of what is read off, from the curve's numbers and the wells
# moved a little one by one.
by_hand <- function(fit, y, m) {
  read <- function(q, y) { fit$p[fit$free] <- as.list(q); suppressWarnings(log10(xy$read_back(fit, y))) }
  q <- unlist(fit$p[fit$free])
  h <- 1e-5 * pmax(sqrt(diag(fit$V)), 1e-9 * abs(q))
  g <- vapply(seq_along(q), function(i) { a <- b <- q; a[i] <- a[i] + h[i]; b[i] <- b[i] - h[i]; (read(a, y) - read(b, y)) / (2 * h[i]) }, numeric(length(y)))
  s <- sqrt(fit$sse / fit$df * y^(if (is.null(fit$power)) 0 else fit$power))
  w <- 1e-5 * s
  g_y <- (read(q, y + w) - read(q, y - w)) / (2 * w)
  g <- matrix(g, nrow = length(y))
  sqrt(rowSums((g %*% fit$V) * g) + (g_y * s)^2 / m)
}
# How far the wells settle the four numbers, from the curve moved by each: 0
# where another set of them fits as well.
settle <- function(fit) {
  q <- unlist(fit$p[fit$free])
  h <- 1e-4 * pmax(abs(q), if (fit$model == "standard4") c(1, 1, 0, 0) * diff(range(fit$y)))
  g <- vapply(seq_along(q), function(i) { a <- b <- q; a[i] <- a[i] + h[i]; b[i] <- b[i] - h[i]; (xy$models[[fit$model]]$f(fit$x, as.list(a)) - xy$models[[fit$model]]$f(fit$x, as.list(b))) / (2 * h[i]) }, numeric(length(fit$x)))
  g <- g / xy$models[[fit$model]]$f(fit$x, fit$p)^((if (is.null(fit$power)) 0 else fit$power) / 2)
  size <- sqrt(colSums(g^2))
  if (!all(is.finite(size) & size > 0)) return(0)
  d <- svd(sweep(g, 2L, size, "/"))$d
  d[length(d)] / d[1L]
}
# The curve whose wells scatter by at least this.
held_to <- function(fit, least) {
  by <- max(1, least^2 / (fit$sse / fit$df))
  fit$V <- fit$V * by
  fit$sse <- fit$sse * by
  fit
}
seen <- c(flat = 0, little = 0, off = 0, step = 0, turned = 0, known = 0, unchecked = 0, none = 0, wide = 0, weighted = 0, blank = 0)
for (i in seq_len(cases)) {
  set.seed(i)
  model <- sample(c("standard4", "standard_line"), 1L)
  m <- sample(3L, 1L)
  x <- 1000 / sample(c(2, 3, 4), 1L)^(0:(sample(4:8, 1L) - 1L))
  x <- as.numeric(sprintf("%.10g", if (runif(1) < 0.4) c(x, 0) else x))
  signal <- if (runif(1) < 0.25) 0 else 10^(if (model == "standard_line" && runif(1) < 0.3) runif(1, -2.5, -1.5) else runif(1, -2, 0.5)) * sample(c(1, 1, 1, -1), 1L)
  low <- 0.1 + max(0, -signal)
  half <- 10^runif(1, 1.5, 3.3)
  steep <- runif(1, 0.7, 1.8)
  f <- function(v) low + signal * if (model == "standard4") v^steep / (v^steep + half^steep) else v / 1000
  wells <- function(v) matrix(round(rep(v, m) * rnorm(length(v) * m, 1, runif(1, 0.005, 0.08)) + rnorm(length(v) * m, 0, 0.004), 4), ncol = m)
  y <- wells(f(x) * ifelse(runif(length(x)) < 0.05, 2, 1))
  u <- wells(f(10^runif(5, log10(min(x[x > 0]) / 3), 3.3)))
  # Some with the blank taken off.
  if (model == "standard_line" && any(x == 0) && runif(1) < 0.4) { u <- u - mean(y[x == 0, ]); y <- y - mean(y[x == 0, ]) }
  off <- any(y <= 0)
  why <- function(text) stop(sprintf("case %d: %s", i, text))
  weights <- sample(c("equal", "1/Y", "1/Y2"), 1L)
  r <- read(x, y, u, m, line = model, weights = weights)
  if (is.null(r$xy)) { seen["none"] <- seen["none"] + 1; if (!grepl("No sample was read off", r$sentence)) why(r$sentence); next }
  k <- r$xy$unknowns
  given <- k$status == "inside"
  on <- if (model == "standard4") x > 0 else rep(TRUE, length(x))
  weights <- if (is.null(r$xy$weights)) "equal" else r$xy$weights
  fit <- if (weights == "equal") suppressWarnings(xy$fit_one(model, rep(x[on], m), c(y[on, ]))) else xy$fit_weighted(rep(x[on], m), c(y[on, ]), if (weights == "1/Y") 1 else 2)
  if (weights != "equal") seen["weighted"] <- seen["weighted"] + 1
  flat <- "flat" %in% r$checks$kind
  # The blank by hand: said to be below every standard only where it is, and
  # beside each amount that reads no higher than it, or is under a lowest
  # standard that doesn't.
  zero <- c(y[x == 0, ])
  if (flat || !length(zero)) { if ("blank" %in% r$checks$kind || any(k$like_blank)) why("a blank, spoken of for nothing") } else {
    said <- r$checks[r$checks$kind == "blank", ]
    limit <- mean(zero) + if (m > 1L) 2 * sd(zero) else 0
    way <- if (diff(xy$models[[model]]$f(range(x[x > 0]), fit$p)) > 0) 1 else -1
    if (way < 0) limit <- 2 * mean(zero) - limit
    no <- way * (rowMeans(y)[x > 0] - limit) <= 0
    lows <- cumprod(no[order(x[x > 0])]) > 0
    like <- given & (way * (k$mean - limit) <= 0 | k$plate <= max(0, sort(x[x > 0])[lows]))
    if (!identical(like, k$like_blank)) why(sprintf("like the blank: %s, not %s", toString(k$like_blank), toString(like)))
    if ((said$level == "warn") != (any(no) || any(like)) || grepl(if (way > 0) "is below every" else "is above every", said$text) == any(no)) why(said$text)
    seen["blank"] <- seen["blank"] + any(no)
  }
  if (any(is.na(k$sample) == given) || any(is.na(k$plate) == given) || any(is.na(k$low) != is.na(k$high)) || any(is.finite(k$low) & !given)) why("an amount without its place, or a range without its amount")
  if (any(!(k$low < k$sample & k$sample < k$high), na.rm = TRUE)) why("an amount outside its range")
  if (("unchecked" %in% r$checks$kind) != (fit$df < 1)) why("not checked, or checked by nothing")
  # Nothing is read off a step, nor off four wells that go up and down. A
  # weighted curve is never a step: it was not taken then.
  apart <- if (model == "standard4") settle(fit) else 1
  step <- apart < 1e-6 && weights == "equal"
  turned <- fit$df < 1 && !step && length(unique(sign(diff(c(y[on, ])[order(x[on])])) |> setdiff(0))) == 2L
  seen[c("step", "turned")] <- seen[c("step", "turned")] + c(step, turned)
  if (flat != all(k$status == "not read off") || flat != grepl("can't tell a low amount", r$sentence)) why("the page's words differ")
  # Too near to a step for the moves by hand.
  if (apart > 1e-8 && apart < 1e-3) next
  if (fit$df < 1) { seen["unchecked"] <- seen["unchecked"] + 1; if (flat != (step || turned) || any(is.finite(k$low))) why("judged by nothing"); next }
  if (any(abs(k$plate - suppressWarnings(xy$read_back(fit, rowMeans(u))))[given] > 1e-6 * k$plate[given])) why("another amount than the curve's")
  seen[if (flat) "flat" else "known"] <- seen[if (flat) "flat" else "known"] + 1
  seen["wide"] <- seen["wide"] + any(is.finite(k$low))
  # Against the curve moved by hand, but where that can't be told: beside a
  # limit, or where a number is too loose to move it by its own error.
  places <- 10^seq(log10(min(x[x > 0])), 3, length.out = 25L)
  hand <- by_hand(fit, xy$models[[model]]$f(places, fit$p), m)
  best <- suppressWarnings(min(xy$read_cv(hand), na.rm = TRUE))
  # A line's once more, with the least that its wells are taken to scatter by.
  held <- if (model != "standard_line") 0 else
    suppressWarnings(min(xy$read_cv(by_hand(held_to(fit, max(0.03 * mean(abs(y)), if (off) 0.005)), xy$models[[model]]$f(places, fit$p), m)), na.rm = TRUE))
  told <- is.finite(best) && abs(best / 20 - 1) > 0.02 && is.finite(held) && abs(held / 20 - 1) > 0.02
  if (told && flat != (step || best > 20 || held > 20)) why(sprintf("flat %s, by hand %.3g%% and %.3g%%, a step %s", flat, best, held, step))
  little <- r$xy$withheld == "little change"
  if (told && little != (best < 20 && held > 20)) why("withheld for another reason")
  seen[c("little", "off")] <- seen[c("little", "off")] + c(little, off)
  if (any(given)) {
    hand <- by_hand(fit, rowMeans(u), m)[given]
    cv <- xy$read_cv(hand)
    sure <- is.finite(cv) & abs(cv / 20 - 1) > 0.02
    if (any((is.finite(k$low[given]) != (cv > 20))[sure])) why("a range where none belongs, or none where one does")
    half_wide <- log10(k$high[given] / k$sample[given]) / qt(0.975, fit$df)
    if (any(abs(half_wide / hand - 1)[sure & is.finite(half_wide) & hand < 5] > 0.02)) why("another range")
  }
  # In another unit of X and on another scale of Y, which weights take from 0,
  # as a line's least scatter does; that of absorbance is in its own unit.
  up <- if (weights == "equal" && model == "standard4") 3 else 0
  s <- read(x, 7 * y + up, 7 * u + up, m, by = 1e-3, line = model, weights = weights)
  if (is.null(s$xy) || !identical(s$xy$weights, r$xy$weights)) next
  o <- s$xy$unknowns
  if (told && !off && best < 1000) {
    if (("flat" %in% s$checks$kind) != flat) why("judged otherwise in another unit")
    # An amount that nothing holds in place may land elsewhere.
    same <- given & o$status == "inside" & xy$read_cv(xy$read_error(fit, rowMeans(u), m)) < 100
    if (any(abs(o$sample * 1e3 / k$sample - 1)[same] > 1e-3)) why("another amount in another unit")
  }
}
if (cases >= 1000L && any(seen < 5)) stop("too few of a kind: ", paste(names(seen), seen, collapse = ", "))
cat(names(seen), "\n", seen, "\n")
"#;
    r_code(&rscript, dir.path(), &code);
}

/// Standards that make an S with both ends in sight, rising or falling, from 0 or
/// from a background, always have their curve, and it lies at least as close to the wells as the
/// one that they were made from; so they have their weighted ones too, and no curve beside one of
/// those is closer. Standards that are nothing but scatter have none that they don't settle.
#[test]
fn good_standards_always_have_their_curve() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let cases = std::env::var("PROPTEST_CASES").unwrap_or_else(|_| "256".into());
    let code = format!("cases <- {cases}L %/% 4L\n")
        + r#"
xy <- sandhill_xy
curve <- xy$models$standard4$f
for (i in seq_len(cases)) {
  set.seed(i)
  x <- rep(1000 / sample(c(2, 2.5, 3), 1L)^(0:(sample(7:10, 1L) - 1L)), 2L)
  high <- 10^runif(1, 0, 5)
  ends <- c(high * sample(c(0, 0, 1e-4, 1e-2, 0.05), 1L), high)
  made <- list(bottom = ends[1L], top = ends[2L], lic = runif(1, max(1.2, log10(min(x)) + 1), 2.4), slope = sample(c(-1, 1), 1L) * runif(1, 0.8, 1.4))
  y <- signif(curve(x, made) * rnorm(length(x), 1, 0.02), 4)
  fit <- tryCatch(suppressWarnings(xy$fit_one("standard4", x, y)), error = function(e) stop(sprintf("case %d has no curve: %s", i, conditionMessage(e))))
  if (fit$sse > sum((y - curve(x, made))^2) * (1 + 1e-9)) stop(sprintf("case %d: the curve that made them is closer", i))
  if (!is.null(xy$no_signal(fit))) stop(sprintf("case %d: good standards are taken for none", i))
  # Weighted: no curve near it is closer by the weights that it gives.
  power <- sample(2L, 1L)
  fit <- xy$fit_weighted(x, y, power)
  if (is.null(fit)) stop(sprintf("case %d has no curve weighted by 1/Y^%d", i, power))
  by <- 1 / curve(x, fit$p)^power
  near <- vapply(1:60, function(k) { q <- unlist(fit$p); d <- drop(crossprod(chol(fit$V), rnorm(4L))) * 10^runif(1, -3, 0); sum(by * (y - curve(x, as.list(q + d[match(names(q), colnames(fit$V))])))^2) }, numeric(1))
  if (abs(fit$sse / sum(by * (y - curve(x, fit$p))^2) - 1) > 1e-6 || min(near) < fit$sse * (1 - 1e-6)) stop(sprintf("case %d: a curve near the weighted one is closer", i))
}
# Of standards that are nothing but scatter, a step between two of them is no
# curve: other slopes and ends draw it as well, and the step would be taken
# for a place well known.
x <- rep(c(1, 3, 10, 30, 100, 300), each = 2)
step <- c(100, 100, 100, 100, 110, 110, 110, 110, 100, 120, 90, 90)
if (!is.null(xy$fit_weighted(x, step, 2))) stop("a step is taken for a curve")
for (i in seq_len(cases)) {
  set.seed(i)
  y <- 10 * sample(9:12, 12, TRUE)
  fit <- xy$fit_weighted(x, y, sample(2L, 1L))
  if (!is.null(fit) && !(rcond(stats::cov2cor(fit$V)) > 1e-14)) stop(sprintf("case %d: the standards don't settle the curve of %s", i, paste(y, collapse = ", ")))
}
"#;
    r_code(&rscript, dir.path(), &code);
}

/// Doses, a decay and a rise with their ends in sight always have their curve,
/// from 0 or from a background, in any unit, with ends fixed or free, and it
/// lies at least as close to the values as the one that made them. nls alone
/// refused some whose low end is near 0 (Juanjose, 2026-12-29). Values without a
/// response get no curve from the second try that nls didn't give, but where they
/// are clearly not one value.
#[test]
fn good_curves_are_found_and_values_without_a_response_get_no_more() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let cases = std::env::var("PROPTEST_CASES").unwrap_or_else(|_| "256".into());
    let code = format!("cases <- {cases}L %/% 4L\n")
        + r#"
ask <- function(model, x, y, bottom = NULL, top = NULL) {
  writeLines(c("X\tY", paste(sprintf("%.10g", x), sprintf("%.10g", y), sep = "\t")), "good.tsv")
  xy <- list(kind = "curve", header_lines = 1L, x_column = 0L, model = model, repeat_is = "wells", x_name = "X", x_unit = "", series = list(list(name = "Y", columns = list(1L), reps = list("Y"))))
  xy$fix_bottom <- bottom; xy$fix_top <- top
  r <- suppressWarnings(sandhill_compare$run(list(table = "good.tsv", values_name = "Y", unit = "", xy = xy)))
  p <- r$xy$params
  list(p = as.list(r$xy$curves[[1L]]), middle = p$estimate[p$parameter %in% c("ic50", "half_life")])
}
curve <- function(model, x, p) sandhill_xy$models[[model]]$f(x, c(p, list(asym = 1)))
# By hand: percentages that nls gave no curve, each with a low end near 0.
tens <- 1000 / 10^((0:9) / 2); hours <- c(0, 0.5, 1, 2, 4, 6, 8, 12, 24)
for (e in list(list("dose4", tens, c(0.6, 2.3, 10.5, 36.9, 74.4, 94.5, 98.9, 101.9, 106.4, 95.9), 21.0),
               list("dose4", tens[1:9] / 100, c(93.1, 97.6, 101, 85.9, 57.5, 16.7, 2.9, 0.6, 0), 0.0811),
               list("dose3", 100 / 2.5^(0:8), c(7, 16, 31.3, 52.7, 75.4, 93.3, 97, 97.5, 101.1), 7.18),
               list("rise", hours, c(0.4, 11.6, 21.9, 39.5, 64.8, 75.7, 88, 99.8, 99.4), 2.82),
               list("decay", hours[1:7], c(100.3, 63.1, 41.3, 16.1, 2.8, 0.4, 0.1), 0.767))) {
  got <- ask(e[[1L]], e[[2L]], e[[3L]])$middle
  if (length(got) != 1L || abs(got / e[[4L]] - 1) > 0.02) stop(sprintf("%s: %s, not %g", e[[1L]], paste(signif(got, 4), collapse = " "), e[[4L]]))
}
for (i in seq_len(cases)) {
  set.seed(i)
  model <- sample(c("dose4", "dose3", "decay", "rise"), 1L); dose <- startsWith(model, "dose")
  high <- 10^runif(1, 0, 6); low <- high * sample(c(0, 0, 1e-4, 1e-3, 0.05, 0.3), 1L)
  if (dose) {
    x <- 1000 / sample(c(2.5, 3, sqrt(10)), 1L)^(0:(sample(8:10, 1L) - 1L)); at <- log10(range(x))
    made <- list(bottom = low, top = high, lic = at[1L] + runif(1, 0.35, 0.65) * diff(at), slope = if (model == "dose3") 1 else runif(1, 0.8, 1.4))
    if (runif(1) < 0.5) made[c("bottom", "top")] <- made[c("top", "bottom")]
  } else {
    x <- hours[seq_len(sample(6:9, 1L))]
    made <- list(bottom = low, top = high, rate = log(2) / (max(x) * runif(1, 0.1, 0.3)))
  }
  y <- signif(curve(model, x, made) * rnorm(length(x), 1, 0.02) + rnorm(length(x), 0, 0.002 * high), 4)
  fix <- sample(c("none", "none", "low", "high", "both"), 1L)
  got <- ask(model, x, y, if (fix %in% c("low", "both")) low, if (fix %in% c("high", "both")) high)
  why <- function(...) stop(sprintf("case %d, %s, %s fixed: %s", i, model, fix, paste0(...)))
  if (!length(got$middle)) why("no curve for ", paste(y, collapse = " "))
  sse <- function(p) sum((y - curve(model, x, p))^2)
  if (sse(got$p) > sse(made) * (1 + 1e-6)) why("the curve that made them is closer")
}
# No response: only scatter, a slow drift, or one value off.
late <- environment(sandhill_xy$fit_one)$fit_late
for (i in seq_len(4L * cases)) {
  set.seed(i)
  model <- sample(c("dose4", "dose3", "decay", "rise"), 1L); dose <- startsWith(model, "dose")
  x <- if (dose) tens[seq_len(sample(6:10, 1L))] else hours[seq_len(sample(6:9, 1L))]; n <- length(x)
  y <- round(100 + switch(sample(3L, 1L), rnorm(n, 0, 6), 10 * seq_len(n) / n + rnorm(n, 0, 4), ifelse(seq_len(n) == sample(n, 1L), -50, 0) + rnorm(n, 0, 3)), 1)
  fixed <- c(if (model == "dose3") list(slope = 1), switch(sample(3L, 1L), NULL, list(top = 100), list(bottom = 0)))
  fit <- late(model, x, y, fixed)
  if (is.null(fit)) next
  p <- c(as.list(stats::coef(fit)), fixed); k <- length(stats::coef(fit))
  middle <- if (dose) 10^p$lic else log(2) / p$rate
  left <- sum((y - curve(model, x, p))^2)
  chance <- stats::pf((sum((y - mean(y))^2) - left) / max(k - 1L, 1L) / (left / (n - k)), max(k - 1L, 1L), n - k, lower.tail = FALSE)
  if (middle < min(x[x > 0]) || middle > max(x) || chance >= 0.01) stop(sprintf("case %d: %s gets a curve (p = %.2g) for %s", i, model, chance, paste(y, collapse = " ")))
}
"#;
    r_code(&rscript, dir.path(), &code);
}

/// What the tests of values without a response share: a table asked for as the
/// app asks, with all that is said and written of it.
const ASK_A_CURVE: &str = r#"
`%||%` <- function(a, b) if (is.null(a)) b else a
ask <- function(x, series, model, ..., name = "Drug", unit = "nM", draw = TRUE) {
  cols <- do.call(cbind, series); reps <- lapply(series, function(m) paste("Exp", seq_len(NCOL(m)))); last <- cumsum(lengths(reps))
  writeLines(c(paste(c("X", unlist(reps)), collapse = "\t"), paste(sprintf("%.15g", x), apply(cols, 1L, function(v) paste(ifelse(is.na(v), "", sprintf("%.15g", v)), collapse = "\t")), sep = "\t")), "t.tsv")
  unlink("out", recursive = TRUE)
  r <- suppressWarnings(sandhill_compare$run(list(table = "t.tsv", values_name = "Signal", unit = "%", output = "out", figure = if (draw) list(file = "f.png", format = "object", width = 5, height = 4),
    xy = c(list(...), list(kind = "curve", model = model, x_column = 0L, x_name = name, x_unit = unit, repeat_is = "experiment")[setdiff(c("kind", "model", "x_column", "x_name", "x_unit", "repeat_is"), names(list(...)))],
           list(series = lapply(seq_along(series), function(i) list(name = names(series)[i], columns = as.list(last[i] - rev(seq_along(reps[[i]])) + 1L), reps = as.list(reps[[i]]))))))))
  if (is.null(r$xy)) return(list(r = r))
  p <- if (draw) sandhill_compare$kept$plot
  drawn <- vapply(p$layers, function(l) class(l$geom)[1L], "")
  file <- function(f) if (file.exists(file.path("out", f))) utils::read.delim(file.path("out", f), check.names = FALSE)
  list(r = r, file = file("parameters.tsv"), compared = file("comparisons.tsv"), lines = "GeomLine" %in% drawn, dashed = "GeomSegment" %in% drawn, dots = if (draw) nrow(p$layers[[which(drawn == "GeomPoint")]]$data),
       keys = if (draw) sum(unlist(lapply(ggplot2::ggplotGrob(p)$grobs, function(g) if (startsWith(g$name, "guide-box") && !is.null(g$layout)) startsWith(g$layout$name, "guides")))),
       under = gsub("\n", " ", p$labels$caption), all = paste(c(r$sentence, r$checks$text, r$methods, gsub("\n", " ", p$labels$caption)), collapse = "\n"))
}
says <- function(x, ...) for (w in c(...)) if (!grepl(w, x, fixed = TRUE)) stop(sprintf("no “%s” in: %s", w, x))
"#;

/// One experiment typed as two or three counted as so many, and its IC50's interval
/// was no wider than the number itself (Juanjose, 2026-12-30): now the page says which
/// experiments read the same, for every curve, and no number changes. Experiments
/// that agree by chance have no such warning, nor wells, which are averaged. Then any
/// experiments, with the chance worked out another way.
#[test]
fn experiments_typed_more_than_once_are_told() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let cases = std::env::var("PROPTEST_CASES").unwrap_or_else(|_| "256".into());
    let code = format!("cases <- {cases}L\n")
        + ASK_A_CURVE
        + AGREE_BY_CHANCE
        + r#"
told <- function(name, a, ...) {
  want <- vapply(list(...), function(w) paste0(w[1L], ", as when one experiment is typed more than once. Each counts as an experiment of its own, so the ",
    if (is.na(w[2L])) "95% interval comes out too narrow" else w[2L], ". If they are copies, type the experiment once."), "")
  of <- a$r$checks[a$r$checks$kind == "copies", ]
  if (is.null(a$r$xy) || !identical(of$text, as.character(want)) || any(of$level != "warn")) stop(name, ": ", paste(c(a$r$sentence, of$text), collapse = " | "))
  invisible(a$r$xy$params)
}
x <- c(1000, 300, 100, 30, 10, 3, 1, .3); h <- c(0, 1, 2, 4, 6, 8)
drug <- c(8.1, 11.4, 24.7, 48.2, 74.6, 91.3, 97.2, 99.4)
other <- c(6.2, 14.8, 21.5, 52.3, 78.1, 88.9, 101.4, 98.3)
third <- c(9.9, 10.1, 27.3, 45.8, 71.2, 93.7, 95.6, 102.2)
gone <- c(100, 81.3, 66.2, 42.7, 29.4, 18.8)
all3 <- "Exp 1, Exp 2 and Exp 3 read exactly the same at every "
curves <- list(list(x, drug, "dose4", "dose", "ic50"), list(x, drug, "dose3", "dose", "ic50"), list(h, gone, "decay", "time", "half_life"), list(h, 100 - gone, "rise", "time", "half_life"),
               list(c(.1, .2, .3, .5, 1, 2, 5, 10), c(10.4, 18.1, 24.9, 36.2, 53.8, 71.3, 88.1, 95.4), "saturating", "X", "half"))
for (k in curves) {
  one <- told(k[[3]], ask(k[[1]], list(A = k[[2]]), k[[3]], draw = FALSE))
  three <- told(k[[3]], ask(k[[1]], list(A = replicate(3, k[[2]])), k[[3]], draw = FALSE), paste0(all3, k[[4]]))
  this <- one$parameter == k[[5]]
  stopifnot(all.equal(one$estimate[this], three$estimate[this]), one$high[this] / one$low[this] > 1.01, three$high[this] / three$low[this] < 1.0001)
}
# Two of three, two pairs, and several series, those with the same ones together.
told("two of three", ask(x, list(A = cbind(drug, other, drug)), "dose4", draw = FALSE), "Exp 1 and Exp 3 read exactly the same at every dose")
told("two pairs", ask(x, list(A = cbind(drug, other, other, drug)), "dose4", draw = FALSE), "Exp 1 and Exp 4 read exactly the same at every dose", "Exp 2 and Exp 3 read exactly the same at every dose")
told("three series", ask(x, list(A = cbind(drug, drug, other), B = cbind(other, third, drug), C = cbind(third, third, drug)), "dose4"),
     "In A and C, Exp 1 and Exp 2 read exactly the same at every dose")
told("one curve through every value", ask(x, list(A = cbind(drug, drug)), "dose4", combine = "one", draw = FALSE), "Exp 1 and Exp 2 read exactly the same at every dose")
told("the wells of one experiment", ask(x, list(A = cbind(drug, drug)), "dose4", repeat_is = "wells", draw = FALSE))
# Copies make a change look surer too: of two runs without a response, the first
# gets an IC50 by them, and neither has one alone.
chance <- c(99.7, 102.5, 98.6, 98.3, 102.2, 99.7, 99.5, 96.7)
told("a chance typed three times", ask(x, list(A = cbind(chance, chance, chance)), "dose4", draw = FALSE), paste0(all3, "dose"))
none <- c(100.1, 99.4, 95.9, 98.2, 100.9, 101.2, 96.4, 98.9)
told("without a response", ask(x, list(A = cbind(none, none, none)), "dose4", draw = FALSE), c(paste0(all3, "dose"), "values look more exact than they are"))
for (v in list(chance, none)) stopifnot(NROW(told("typed once", ask(x, list(A = v), "dose4", draw = FALSE))) == 0L)
# Real ones.
told("three", ask(x, list(A = cbind(drug, other, third)), "dose4", draw = FALSE))
for (i in seq_along(x)) told("all but one value", ask(x, list(A = cbind(drug, replace(drug, i, drug[i] + .1))), "dose4", draw = FALSE))
told("a value missing in one", ask(x, list(A = cbind(drug, replace(drug, 3, NA))), "dose4", draw = FALSE))
told("to 10", ask(x, list(A = round(cbind(drug, drug), -1)), "dose4", draw = FALSE))
told("to whole numbers", ask(x, list(A = round(cbind(drug, drug))), "dose4", draw = FALSE), "Exp 1 and Exp 2 read exactly the same at every dose")
# At the ends, and as a control is written, nothing tells.
for (v in list(c(0, 0, 0, 38, 100, 100, 100, 100), c(3.2, 3.2, 3.2, 38, 104.6, 104.6, 104.6, 104.6), c(1, 0, 1, 1, 0, 1, 1, 1)))
  stopifnot(length(sandhill_xy$copied(data.frame(x = rep(x, 2), value = v, rep = rep(1:2, each = 8)))) == 0L)

# Any experiments, from the whole steps that they read: every set of the same ones
# is named, and no other. A control of 100, and 0, count for nothing.
seen <- c(told = 0, chance = 0, differ = 0)
for (i in seq_len(cases)) {
  set.seed(i)
  n <- sample(4:9, 1L)
  runs <- sample(2:5, 1L)
  by <- sample(c(.01, .1, 1, 5, 10), 1L)
  true <- 100 / (1 + 3^(seq_len(n) - runif(1, 1, n)))
  if (runif(1) < .5) true[n] <- 100
  y <- vapply(sample(seq_len(runs), runs, replace = TRUE), function(k) { set.seed(1000 * i + k); round(true * rnorm(n, 1, c(.03, .1)[k %% 2 + 1]) / by) }, numeric(n))
  if (runif(1) < .5) y[1L, ] <- 100 / by
  set.seed(i)
  d <- data.frame(x = rep(seq_len(n), runs), value = round(c(y) * by, 6), rep = rep(paste("Exp", 10 - seq_len(runs)), each = n))
  got <- sandhill_xy$copied(d[sample(nrow(d)), ][order(sample(nrow(d))), ])
  steps <- max(which(vapply(1:20000, function(k) all((c(y) - y[1L]) %% k == 0), NA)))
  sets <- unique(lapply(seq_len(runs), function(k) which(vapply(seq_len(runs), function(o) all(y[, o] == y[, k]), NA))))
  want <- list(); near <- FALSE
  for (k in sets[lengths(sets) > 1L]) {
    v <- y[, k[1L]]; v <- v[!(v * by) %in% c(0, 1, 100)]
    p <- if (length(v)) prod(vapply(v[!(v %in% range(v) & v %in% v[duplicated(v)])] / steps, alike, numeric(1), times = length(k))) else 1
    near <- near || abs(p / 0.001 - 1) < 0.02
    if (p < 0.001) want <- c(want, list(sort(paste("Exp", 10 - k)))) else seen["chance"] <- seen["chance"] + 1
  }
  if (near || steps == 20000L) next
  key <- function(l) sort(vapply(l, function(k) paste(sort(k), collapse = " "), ""))
  if (!identical(as.character(key(got)), as.character(key(want)))) stop(sprintf("case %d: told of “%s”, not “%s”", i, toString(key(got)), toString(key(want))))
  if (length(want)) seen["told"] <- seen["told"] + 1 else if (all(lengths(sets) == 1L)) seen["differ"] <- seen["differ"] + 1
}
if (cases >= 250L && any(seen < 5)) stop("too few of a kind: ", paste(names(seen), seen, collapse = ", "))
cat(names(seen), "\n", seen, "\n")
"#;
    r_code(&rscript, dir.path(), &code);
}

/// Values that change by little more than they differ by chance have a curve all
/// the same, and got an IC50 or a half-life (Juanjose, 2026-12-30: none then, and
/// why). None is on the page, in the figure, the methods or the files, and none
/// is compared. A decay that goes up has no half-life. The others keep theirs.
/// The same for a saturating curve's half-maximal X, which is said to be a guess where it
/// lies beyond the highest X. Values that go down had
/// none, and no result at all: the figure stopped at it (Juanjose, 2026-12-30).
/// One experiment of several that goes the other way is named, and there is no
/// half-life: how fast it rose was a third of their mean (Juanjose, 2026-12-30).
#[test]
fn values_without_a_response_get_no_ic50_and_no_half_life() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = ASK_A_CURVE.to_owned()
        + r#"
x <- c(10000, 3000, 1000, 300, 100, 30, 10, 3); h <- c(0, 1, 2, 4, 6, 8)
flat <- c(102, 98, 100, 104, 97, 99, 95, 96)
three <- cbind(flat, rev(flat), flat[c(3, 1, 5, 2, 8, 4, 7, 6)])
hill <- function(ic, k) round(5 + 95 / (1 + x / ic) + 2 * sin(k * 1.7 + seq_along(x) * 2.3), 1)
A <- cbind(hill(80, 1), hill(95, 2), hill(70, 3)); B <- cbind(hill(400, 4), hill(520, 5), hill(330, 6))
chance <- "they change by little more than they differ by chance"
# Nothing of a curve is left in what is said, drawn and written.
none <- function(d, what, why, note, lines = FALSE) {
  silent <- d$r$xy$no_response$series
  if (d$keys != (length(unique(d$file$series)) > 1L)) stop("lines and dots have a key each")
  row <- d$file[d$file$series %in% silent, ]
  stopifnot(d$r$xy$no_response$why == why, !silent %in% d$r$xy$params$series, !silent %in% names(d$r$xy$curves), !silent %in% unlist(d$r$xy$comparisons),
            row$parameter == what, is.na(row$estimate), is.na(row$low), is.na(row$high), startsWith(row$note, note), d$lines == lines, d$dashed == lines,
            sum(d$r$checks$kind == "no_response") == length(silent), !grepl("NA |NaN|Inf\\b", d$all))
  word <- switch(what, ic50 = "IC50", half_life = "half-life", half = "half-maximal X")
  says(d$r$methods, paste("No", word, "is given")); says(d$under, paste("No curve and no", word))
}
alone <- function(d, ...) {
  none(d, ...)
  stopifnot(!NROW(d$r$xy$params), !NROW(d$r$xy$comparisons), !d$r$checks$kind %in% c("ends", "halfway", "unit", "compare"))
}
for (model in c("dose4", "dose3")) {
  d <- ask(x, list(Signal = flat), model); alone(d, "ic50", "little change", "not given: the values change by little more")
  stopifnot(d$r$sentence == paste0("These values can't tell an IC50: from the lowest dose to the highest ", chance, ". No IC50 is given."), d$dots == 8L)
  says(d$r$methods, "less than 3 times the scatter of the values about it", "Inglese et al. (2006)")
  says(d$all, "That doesn't show that there is no effect", "Repeat the experiment")
}
# Five numbers, and one curve through all the experiments.
d <- ask(c(x, 1), list(Signal = c(95, 94, 88, 94, 94, 99, 101, 107, 97)), "dose5"); alone(d, "ic50", "little change", "not given")
d <- ask(x, list(Signal = three), "dose3", combine = "one"); alone(d, "ic50", "little change", "not given"); says(d$all, "so the mean at a dose about 1.7")
# A stable mRNA, one that goes up, and the other way round.
up <- c(100, 99, 108, 122, 115, 128)
d <- ask(h, list(mRNA = c(100, 97, 94, 93, 99, 92)), "decay", name = "Time", unit = "h"); alone(d, "half_life", "little change", "not given"); says(d$r$sentence, "These values can't tell a half-life: from the first time to the last", chance)
d <- ask(h, list(mRNA = up), "decay", name = "Time", unit = "h"); alone(d, "half_life", "wrong way", "not given: the values go up")
stopifnot(d$r$sentence == "These values can't tell a half-life: they go up, and a decay goes down. No half-life is given.")
says(d$all, "The curve goes from 97.9 at the start to 126 at the end", "No half-life is given: its values rise.")
d <- ask(h, list(mRNA = 230 - up), "rise", name = "Time", unit = "h"); alone(d, "half_life", "wrong way", "not given: the values go down")
says(d$all, "they go down, and a rise goes up", "its values fall")
# With an end fixed, an experiment that goes ever steeper down has a curve without a half-life.
steep <- function(k) 110 - 10 * exp(k * h) + c(0, .4, -.3, .2, -.2, .1); d <- ask(h, list(mRNA = cbind(steep(.2), steep(.25))), "decay", fix_bottom = 110, name = "Time", unit = "h")
alone(d, "half_life", "no slowing", "not given: not every curve slows down")
says(d$all, "not every curve through them slows down, as a decay does. No half-life is given.", "In Exp 1 and Exp 2 the curve gets steeper all the way, and a decay slows down. So there is no half-life.")
# One experiment of three goes up: it is named, whatever ends are fixed, and nothing is made of how fast it goes.
A3 <- cbind(c(100, 70.4, 51.2, 24.1, 14.3, 5.2), c(100, 74.8, 47.9, 28.6, 11.7, 8.1), c(100, 110.4, 109.8, 113.9, 115.6, 113.7)); its <- "in Exp 3 they go up, and a decay goes down"
time <- function(series, model = "decay", ...) ask(h, series, model, ..., name = "Time", unit = "h")
for (d in list(time(list(mRNA = A3), fix_top = 100), time(list(mRNA = A3)), time(list(mRNA = cbind(A3[, 1:2], c(100, 102, 105, 112, 118, 126))), fix_bottom = 0))) {
  alone(d, "half_life", "one wrong way", "not given: the values go up in Exp 3"); stopifnot(d$dots == 18L)
  says(d$all, paste0("These values can't tell a half-life: ", its, ". No half-life is given."), "In Exp 3 the curve goes up, from ", "Look at Exp 3: whether its values", "No experiment is left out by itself.", "No half-life is given: its values rise in Exp 3.")
  says(d$under, "No curve and no half-life: in Exp 3 the values go up, and a decay goes down.")
}
d <- time(list(mRNA = cbind(A3[, 1], A3[, 3], A3[, 2], A3[, 3] + c(0, -1, 2, 1, -2, 3))), fix_top = 100); alone(d, "half_life", "one wrong way", "not given: the values go up in Exp 2 and Exp 4")
says(d$all, "In Exp 2 and Exp 4 the curves go up, from 100 at the start to 114 at the end and from 100 at the start to 115 at the end", "Look at Exp 2 and Exp 4: whether their values are in the right columns")
d <- time(list(mRNA = 200 - A3), "rise"); alone(d, "half_life", "one wrong way", "not given: the values go down in Exp 3"); says(d$all, "in Exp 3 they go down, and a rise goes up", "its values fall in Exp 3", "show the rise.")
# Where their mean goes up itself, it is all of them that do, though one goes down.
d <- time(list(mRNA = cbind(up, round(1.1 * up - 10, 1), c(100, 98.2, 97.1, 95.2, 94.4, 93.8)))); alone(d, "half_life", "wrong way", "not given: the values go up"); if (grepl("Exp [123]", d$r$sentence)) stop("one is named")
# By itself, averaged as a well and in one curve through all of them it is judged as before.
stopifnot(is.null(time(list(mRNA = A3[, 1:2]))$r$xy$no_response), identical(time(list(mRNA = A3[, 3]))$r$xy$no_response$why, "wrong way"))
for (d in list(time(list(mRNA = A3), repeat_is = "wells"), time(list(mRNA = A3), combine = "one"))) if (identical(d$r$xy$no_response$why, "one wrong way")) stop("an experiment is judged that has no curve of its own")
# Beside others: they keep every number, and two that turn in different experiments are said apart.
B3 <- cbind(c(100, 82.4, 64.8, 45.1, 30.2, 19.8), c(100, 80.7, 68.3, 41.2, 27.5, 22.4), c(100, 85.1, 66.6, 43.9, 31.8, 17.9)); C3 <- cbind(c(100, 58.2, 36.1, 11.9, 6.3, 2.8), c(100, 61.4, 33.7, 15.2, 4.1, 3.9), c(100, 55.9, 38.8, 13.4, 7.7, 1.6))
both <- time(list(JUN = B3, FOS = C3)); d <- time(list(JUN = B3, MYC = A3, FOS = C3)); none(d, "half_life", "one wrong way", "not given: the values go up in Exp 3", TRUE)
stopifnot(identical(d$r$xy$comparisons, both$r$xy$comparisons), identical(d$r$xy$params, both$r$xy$params), nrow(d$compared) == 1L)
says(d$all, "No half-life is given for MYC, so it is not compared.", "In Exp 3 the curve of MYC goes up", "So MYC has no half-life, and it is not compared.", "No curve and no half-life for MYC: in Exp 3 the values go up")
d <- time(list(JUN = B3[, c(1, 2)], MYC = A3, FOS = A3[, c(1, 3, 2)])); none(d, "half_life", c("one wrong way", "one wrong way"), "not given: the values go up in Exp ", TRUE)
says(d$all, "MYC's values can't tell a half-life: in Exp 3 they go up", "FOS's values can't tell a half-life: in Exp 2 they go up", "No half-life is given for MYC: its values rise in Exp 3. No half-life is given for FOS: its values rise in Exp 2.", "for FOS: in Exp 2 the values go up")
# Where nls has no curve for it, values that clearly go up are said to, never to hardly change.
A3[, 3] <- c(100, 103.1, 109.4, 118.2, 127.7, 134.9); d <- time(list(mRNA = A3))
stopifnot(is.null(d$r$xy), d$r$sentence == "The curve could not be fitted to these values. “Decay to a plateau” does not describe them: in Exp 3 they go up, and a decay goes down. No half-life was calculated, and no other curve was tried. Look at Exp 3: whether its values are in the right column, and what was different in it, or pick another curve in Change….")
d <- time(list(JUN = B3, MYC = A3)); says(d$all, "MYC has no curve: “Decay to a plateau” could not be fitted to its values. In Exp 3 they go up, and a decay goes down. So it has no half-life, and is not compared. Look at Exp 3: ")
d <- time(list(JUN = A3, MYC = A3)); says(d$r$sentence, "does not describe them: JUN's values in Exp 3 go up, and a decay goes down; MYC's values in Exp 3 go up")
A3[, 3] <- c(100, 98.1, 103.2, 97.3, 99.4, 101.9); d <- time(list(mRNA = A3)); if (is.null(d$r$xy)) says(d$r$sentence, "as when they hardly change along X") else stop("scatter has a curve here now: take other values")
# Beside others: they are compared without it, by the tests that are left.
both <- ask(x, list(LNCaP = A, DU145 = B), "dose3"); d <- ask(x, list(LNCaP = A, "PC-3" = three, DU145 = B), "dose3")
none(d, "ic50", "little change", "not given", TRUE)
stopifnot(identical(d$r$xy$comparisons, both$r$xy$comparisons), identical(d$r$xy$params, both$r$xy$params), nrow(d$compared) == 1L, d$dots == 72L, !grepl("Holm", d$all), !nzchar(d$file$note[d$file$series != "PC-3"]) | is.na(d$file$note[d$file$series != "PC-3"]))
says(d$r$sentence, both$r$sentence, "PC-3's values can't tell an IC50: ", "No IC50 is given for PC-3, so it is not compared.")
says(d$all, "So PC-3 has no IC50, and it is not compared."); says(d$under, "No curve and no IC50 for PC-3: the values change by little")
# The one that the others are compared with: nothing is compared, and never with the next.
d <- ask(x, list("PC-3" = three, LNCaP = A, DU145 = B), "dose3"); none(d, "ic50", "little change", "not given", TRUE)
stopifnot(!NROW(d$r$xy$comparisons), is.null(d$compared), !grepl("times LNCaP|t-test|p = ", d$all))
says(d$all, "No IC50 is given for PC-3, so nothing is compared with it.", "and nothing is compared: the others are compared with it")
# One is left, and it is said by its name; none is left.
d <- ask(x, list(LNCaP = A, "PC-3" = three), "dose3"); none(d, "ic50", "little change", "not given", TRUE)
stopifnot(startsWith(d$r$sentence, "LNCaP: half of drug's effect is reached at 81 nM "), !NROW(d$r$xy$comparisons)); says(d$all, "LNCaP's curve is flat at both ends")
d <- ask(x, list(LNCaP = three, "PC-3" = three + 1), "dose3"); alone(d, "ic50", "little change", "not given"); says(d$r$sentence, "LNCaP's and PC-3's values can't tell an IC50", "No IC50 is given, and nothing is compared.")
d <- ask(x, list(LNCaP = three, "PC-3" = three + 1), "dose3", compare = "none"); alone(d, "ic50", "little change", "not given"); stopifnot(!grepl("compare", d$all))
# As many numbers as values: the scatter can't be told, and the number stays, but not of a decay that goes up.
few <- function(y) sandhill_xy$no_response(sandhill_xy$fit_series(data.frame(x = h[c(1, 3)], value = y, rep = "Exp 1"), "decay", list(fix_bottom = 0)), "decay")$why
stopifnot(is.null(few(c(100, 95))), identical(few(c(100, 140)), "wrong way"))
# A saturating curve is 0 at X = 0, so it is what hardly changes, not always the values.
u <- c(200, 100, 50, 20, 10, 5, 2, 1); its <- "from the lowest X above 0 to the highest, the curve through them changes by little more than they lie from it"
take <- function(top, half, k) round(top * u / (half + u) + 2 * sin(k * 1.7 + seq_along(u) * 2.3), 1); level <- c(52, 47, 50, 53, 48, 51, 44, 49)
fill <- function(series, ..., x = u) ask(x, series, "saturating", ..., name = "Ligand", unit = "nM")
d <- fill(list(Bound = level)); alone(d, "half", "little change", "not given: the curve changes by little more than the values lie from it")
stopifnot(d$r$sentence == paste0("These values can't tell a half-maximal X: ", its, ". No half-maximal X is given."), d$dots == 8L)
says(d$all, "The curve goes from 47 at 1 nM, the lowest X above 0, to 49.9 at 200 nM, the highest, and changes by 2.96 in all.", "if your values have a background, like a blank's reading, take it off them first",
     "over the X above 0 its curve changed by 2.96, less than 3 times the scatter of the values about it", "Inglese et al. (2006)")
says(d$under, "No curve and no half-maximal X: the curve through the values changes by little more than they lie from it.")
# At X = 0 the curve has nothing to say of the values: neither a level nor a background makes it change.
d <- fill(list(Bound = c(level, 50)), x = c(u, 0)); alone(d, "half", "little change", "not given")
d <- fill(list(Bound = c(50 + take(50, 25, 1), 50)), x = c(u, 0)); alone(d, "half", "little change", "not given"); says(d$all, "take it off them first")
d <- fill(list(Bound = cbind(level, rev(level), level[c(3, 1, 5, 2, 8, 4, 7, 6)]) - 49)); alone(d, "half", "little change", "not given"); says(d$all, "so the mean at an X about ")
# Of values that go down R's half-maximal X is below 0, and so is one of these three: it stopped the figure, and every series' result with it.
down <- function(k) round(40 + 60 / (1 + u / 25) + 2 * sin(k * 1.7 + seq_along(u) * 2.3), 1)
d <- fill(list(Bound = cbind(down(1), down(2), down(3)))); alone(d, "half", "wrong way", "not given: the values go down")
stopifnot(d$r$sentence == "These values can't tell a half-maximal X: they go down, and this curve goes up. No half-maximal X is given.")
says(d$all, "Look whether the right columns are X and the values", "No half-maximal X is given: its values fall."); says(d$under, "No curve and no half-maximal X: the values go down, and this curve goes up.")
bent <- cbind(c(59.9, 50.3, 29.8, 18.5, 9.6, 1.8, -0.5, 7.5), c(59, 41.4, 26.9, 11.1, 4.1, 3.8, 2.7, 7), c(51.5, 46.6, 27.4, 15.3, 8.6, 9.6, 0.1, 4.4)); d <- fill(list(Bound = bent)); alone(d, "half", "no slowing", "not given: not every curve rises to a plateau")
says(d$all, "not every curve through them rises to a plateau. No half-maximal X is given.", "In Exp 3 the curve doesn't rise to a plateau. So there is no half-maximal X.", "not every one of its curves rises to a plateau.")
# Beside others, and where the others are compared with it.
W <- cbind(take(100, 25, 1), take(97, 21, 2), take(104, 30, 3)); M <- cbind(take(60, 60, 4), take(66, 71, 5), take(57, 52, 6)); dead <- cbind(level, rev(level), level[c(3, 1, 5, 2, 8, 4, 7, 6)]) - 47
both <- fill(list(WT = W, R248Q = M)); d <- fill(list(WT = W, Dead = dead, R248Q = M)); none(d, "half", "little change", "not given", TRUE)
stopifnot(is.null(both$file$note), identical(d$r$xy$comparisons, both$r$xy$comparisons), identical(d$r$xy$params, both$r$xy$params), nrow(d$compared) == 1L, d$dots == 72L)
says(d$r$sentence, both$r$sentence, "Dead's values can't tell a half-maximal X: ", "No half-maximal X is given for Dead, so it is not compared."); says(d$under, "No curve and no half-maximal X for Dead: the curve through the values")
d <- fill(list(Dead = dead, WT = W, R248Q = M)); none(d, "half", "little change", "not given", TRUE); stopifnot(!NROW(d$r$xy$comparisons), is.null(d$compared)); says(d$all, "so nothing is compared with it.")
# A plateau below 0, as a probe that is quenched has, is a response all the same.
stopifnot(is.null(sandhill_xy$no_response(list(fits = list(list(x = u, p = list(top = -80, half = 25), sse = 8, df = 6L, n = 8L))), "saturating")))
# A half-maximal X beyond the highest X is given, and said to be a guess with its plateau: on the page, in the methods, under the figure and in the file.
far <- cbind(take(400, 500, 1), take(420, 540, 2), take(390, 480, 3)); guess <- "a guess: the half-maximal X is above the highest X measured"
told <- function(d, series, rows) {
  p <- d$r$xy$params; stopifnot(identical(unique(p$series[p$guess == "highest"]), series), sum(p$guess != "") == rows, identical(d$file$note %in% guess, p$guess != ""),
    sum(d$r$checks$kind == "end") == length(series), is.finite(p$estimate), identical(as.character(d$r$xy$guesses), series), is.null(d$r$xy$no_response))
  says(d$under, "Dashed: the half-maximal X, a guess beyond the highest X.")
}
d <- fill(list(R248Q = far)); told(d, "R248Q", 2L)
top <- d$r$xy$params[1L, ]; stopifnot(d$r$xy$params$estimate[2L] > 200, endsWith(d$r$sentence, "). R248Q is still rising at 200 nM, so its plateau and its half-maximal X are a guess: see the warning."))
says(d$all, sprintf("R248Q is still rising at 200 nM, your highest X: its plateau is a guess (%.0f to %.0f%%), and so is its half-maximal X, which lies beyond every X measured. Add higher X.", signif(top$low, 2), signif(top$high, 2)),
     "The half-maximal X lies above the highest X measured, so it and the plateau are extrapolated.")
d <- fill(list(WT = W, R248Q = far)); told(d, "R248Q", 2L); stopifnot(NROW(d$r$xy$comparisons) == 1L, is.finite(d$r$xy$comparisons$p)); says(d$all, "The half-maximal X of R248Q lies above the highest X measured", "against", "R248Q is still rising at 200 nM, so its plateau and its half-maximal X are a guess")
d <- fill(list(WT = far, R248Q = far * 1.1)); told(d, c("WT", "R248Q"), 4L); says(d$all, "The half-maximal X values of WT and R248Q lie above the highest X measured, so they and the plateaus are extrapolated.", "see the warnings.")
d <- fill(list(Probe = -take(400, 500, 4))); told(d, "Probe", 2L); says(d$all, "Probe is still falling at 200 nM, your highest X")
# A plateau that was given is no guess.
d <- fill(list(R248Q = far), fix_top = 400); told(d, "R248Q", 1L); stopifnot(d$r$xy$params$parameter[d$r$xy$params$guess != ""] == "half", !grepl("plateau is a guess|and the plateau", d$all))
says(d$all, "your highest X: its half-maximal X is a guess, as it lies beyond every X measured. Add higher X.", "so its half-maximal X is a guess: see", "so it is extrapolated. The plateau was fixed at 400.")
# Up to the highest X nothing is said.
for (d in list(both, fill(list(WT = take(100, 150, 1))))) if (any(d$r$xy$params$guess != "") || any(d$r$checks$kind == "end") || grepl("guess|extrapolated", d$all) || !is.null(d$file$note)) stop("said to be a guess inside the X")
# A rise whose plateau is given doesn't start there.
d <- time(list(mRNA = 100 - B3[, 1:2] * 0.98), "rise", fix_top = 100); stopifnot(!"start" %in% d$r$checks$kind); says(d$r$methods, "The plateau was fixed at 100.")
"#;
    r_code(&rscript, dir.path(), &code);
}

/// Whatever the values, an IC50, a half-life or a half-maximal X is given where
/// their curve changes by 3 times what their mean at an X scatters by, and a decay
/// goes down and a saturating curve up, and nowhere else: worked out here anew from each experiment's own curve. The
/// verdict stays in any unit and from any background, but for a saturating
/// curve, which starts at 0, and where the number is
/// withheld nothing on the page, in the figure or in the file has it. A case is
/// one or two fits: a quarter of `PROPTEST_CASES`, as the weekly checks set it.
#[test]
fn any_curve_gives_its_number_only_where_the_values_tell_it() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let cases = std::env::var("PROPTEST_CASES").unwrap_or_else(|_| "256".into());
    let first = std::env::var("PROPTEST_FIRST").unwrap_or_else(|_| "1".into());
    let code = format!("cases <- {cases}L %/% 4L\nfirst <- {first}L\n")
        + ASK_A_CURVE
        + r#"
# The curves that the engine itself fitted.
its <- environment(sandhill_xy$run); fit <- its$fit_series; fits <- NULL
its$fit_series <- function(...) { one <- fit(...); fits <<- one$fits; one }
seen <- c(given = 0, "little change" = 0, "wrong way" = 0, "one wrong way" = 0, "no slowing" = 0, none = 0, named = 0, beyond = 0)
for (i in first - 1L + seq_len(cases)) {
  set.seed(i)
  model <- sample(c("dose4", "dose3", "dose5", "decay", "rise", "saturating"), 1L, prob = c(2, 4, 1, 4, 1, 4)); dose <- startsWith(model, "dose"); fills <- model == "saturating"; k <- sample(1:3, 1L); combine <- sample(c("each", "each", "one"), 1L)
  x <- if (dose) 1000 / 3^(0:sample((4L + (model == "dose5")):8, 1L)) else c(0, 0.5, 1, 2, 4, 6, 8, 12)[seq_len(sample(5:8, 1L))]
  size <- sample(c(0, 15, 15, 40, 90), 1L) * if (dose) 1 else sample(c(1, -1), 1L); sd <- sample(c(1, 4, 8), 1L)
  part <- if (dose) 1 / (1 + x / 10^runif(1, 1, 2.3)) else exp(-x * runif(1, 0.1, 0.8))
  y <- vapply(seq_len(k), function(e) round(100 - size + size * part + rnorm(length(x), 0, sd), 2), x)
  if (model == "rise") y <- 200 - y
  # In some, one more experiment goes the other way, half of them with the start fixed.
  more <- model %in% c("decay", "rise") && i %% 3 < 2; start <- if (more && model == "decay" && i %% 4 < 2) 100
  if (more) { y <- cbind(y, round(100 + (100 - y[, k]) * c(0.3, 1)[i %% 2 + 1], 2)); k <- k + 1L; combine <- "each" }
  # From 0 to its plateau in half of them; else flat, with a background left on, or going down.
  if (fills) { x <- c(if (i %% 3 == 0) 0, 200 / 2.5^(sample(2:7, 1L):0)); half <- exp(runif(1, log(1), log(1000))); way <- sample(4L, 1L, prob = c(3, 1, 1, 1)); level <- sample(c(0, 50), 1L)
    size <- sample(c(15, 40, 90), 1L); mean_y <- switch(way, 0, level, 50, 100) + switch(way, size, 0, size, -size) * x / (half + x); y <- vapply(seq_len(k), function(e) round(mean_y + rnorm(length(x), 0, sd), 2), x) }
  about <- sprintf("case %d, %s, %d experiments, %s", i, model, k, combine)
  why <- function(...) stop(about, ": ", paste0(...))
  draw <- i %% 4 == 0
  d <- ask(x, list(Signal = y), model, combine = combine, fix_top = start, name = if (dose) "Drug" else "Time", draw = draw)
  if (is.null(d$r$xy)) {
    seen[["none"]] <- seen[["none"]] + 1
    # Which experiments' straight lines go the other way by 3 times what the values lie from them.
    by <- if (model %in% c("decay", "rise") && combine == "each" && k > 1L) vapply(seq_len(k), function(e) {
      b <- sum((x - mean(x)) * y[, e]) / sum((x - mean(x))^2); left <- sqrt(sum((y[, e] - mean(y[, e]) - b * (x - mean(x)))^2) / (length(x) - 2))
      b * diff(range(x)) * (if (model == "decay") 1 else -1) / left
    }, 0)
    if (any(abs(by - 3) < 1e-6)) next
    of <- paste("Exp", seq_len(k))[by >= 3 & by > 0]; if (length(of)) seen[["named"]] <- seen[["named"]] + 1
    if (grepl("as when they hardly change", d$r$sentence) == (length(of) > 0L) || length(of) && !grepl(sprintf("does not describe them: in %s they go %s, ", sub("^(.*), ", "\\1 and ", paste(of, collapse = ", ")), if (model == "decay") "up" else "down"), d$r$sentence, fixed = TRUE))
      why("of ", paste(signif(by, 4), collapse = ", "), " times the scatter it says: ", d$r$sentence)
    next
  }
  # Along the curves, their mean; each has the same X, so its ends and its turns are where the engine sees them.
  # A saturating curve can jump in between, so by its two ends above 0 alone.
  at <- if (fills) range(x[x > 0]) else if (dose) exp(seq(log(min(x)), log(max(x)), length.out = 60)) else seq(min(x), max(x), length.out = 60)
  mean_curve <- rowMeans(vapply(fits, function(f) sandhill_xy$models[[model]]$f(at, f$p), at))
  off <- sum(vapply(fits, function(f) sum((f$y - sandhill_xy$models[[model]]$f(f$x, f$p))^2), 0)); free <- sum(vapply(fits, function(f) length(f$y) - length(f$free), 0))
  ratio <- diff(range(mean_curve)) / sqrt(off / free / k)
  goes <- sign(mean_curve[length(at)] - mean_curve[1]) * if (model == "decay") -1 else 1
  other <- if (model %in% c("decay", "rise") && length(fits) > 1L) names(fits)[vapply(fits, function(f) { v <- sandhill_xy$models[[model]]$f(range(x), f$p); (v[2] - v[1]) * (if (model == "decay") 1 else -1) > 1e-10 * abs(v[1]) }, NA)]
  lost <- !dose && any(vapply(fits, function(f) (if (fills) f$p$half else f$p$rate) <= 0, NA))
  want <- if (free > 0 && ratio < 3) "little change" else if (!dose && goes < 0 && (lost || !fills)) "wrong way" else if (length(other)) "one wrong way" else if (lost) "no slowing" else "given"
  got <- d$r$xy$no_response$why %||% "given"
  if (free > 0 && abs(ratio - 3) < 1e-6) next
  if (got != want) why(got, ", not ", want, ": it changes by ", signif(ratio, 4), " times the scatter")
  seen[[got]] <- seen[[got]] + 1
  if (got == "one wrong way" && !endsWith(d$file$note[1L], paste(" in", sub("^(.*), ", "\\1 and ", paste(other, collapse = ", "))))) why(paste(other, collapse = ", "), " not named: ", d$file$note[1L])
  main <- if (fills) "half" else if (dose) "ic50" else "half_life"; word <- if (fills) "half-maximal X" else if (dose) "IC50" else "half-life"
  if (grepl("NA |NaN", d$all)) why("a number that isn't one is said")
  row <- d$file[d$file$parameter == main, ]
  number <- 10^mean(vapply(fits, function(f) sandhill_xy$value_se(f, main)[["est"]], 0))
  if (got == "given") {
    # A half-maximal X beyond the highest X is a guess, and so is its plateau, wherever they stand; no other number is.
    beyond <- fills && number > max(x)
    places <- c(d$r$xy$params$guess == "highest", "end" %in% d$r$checks$kind, grepl("its half-maximal X are a guess", d$r$sentence, fixed = TRUE), grepl("extrapolated", d$r$methods, fixed = TRUE), if (draw) grepl("a guess beyond the highest X", d$under, fixed = TRUE),
                if (is.null(d$file$note)) FALSE else startsWith(d$file$note, "a guess: "))
    if (fills && abs(number / max(x) - 1) > 1e-9 && any(places != beyond) || !fills && !is.null(d$file$note)) why("its half-maximal X, ", signif(number, 4), ", is ", if (beyond) "not " else "", "said to be a guess, up to X = ", max(x))
    if (fills) seen[["beyond"]] <- seen[["beyond"]] + beyond
    if (abs(row$estimate / number - 1) > 1e-9 || draw && !d$lines) why("its number isn't the curve's own")
  } else if (nrow(d$file) != 1L || !is.na(row$estimate) || !startsWith(row$note, "not given") || NROW(d$r$xy$params) || length(d$r$xy$curves) || d$lines || d$dashed ||
             !endsWith(d$r$sentence, paste("No", word, "is given.")) || grepl("95% interval [0-9]|halves every|is reached at|half its plateau|measured, not guessed", d$all)) why("something is left of what isn't given")
  # In another unit, over a background.
  if (i %% 2) next
  by <- 10^runif(1, -3, 3); over <- if (fills) 0 else sample(c(0, 50, 1000), 1L)
  again <- ask(x, list(Signal = signif(by * (y + over), 12)), model, combine = combine, fix_top = if (length(start)) by * (start + over), name = if (dose) "Drug" else "Time", draw = FALSE)
  # Of a decay that goes up, R can find another curve in another unit: there is no half-life by either.
  if (abs(ratio - 3) > 1e-3 && !is.null(again$r$xy) && is.null(again$r$xy$no_response$why) != (got == "given")) why("the verdict changes with the unit (", again$r$xy$no_response$why, ")")
}
if (cases >= 64 && any(seen[c("given", "little change", "wrong way")] == 0) || cases >= 250 && any(seen[c("one wrong way", "named", "beyond")] == 0)) stop("too few of a kind: ", paste(names(seen), seen, collapse = ", "))
cat(paste(names(seen), seen, collapse = ", "), "\n")
"#;
    r_code(&rscript, dir.path(), &code);
}

/// Two curves and a weighted standard curve through the request the app
/// sends, then the same through the script Script and Methods… writes, run
/// outside Sandhill: the same parameters and comparisons, the same amounts.
#[test]
fn curves_run_as_a_request_and_as_their_script() {
    use sandhill_proto::{
        CompareAs, CompareFigure, CompareSpec, CompareWith, CurveModel, CurveWeights,
        GroupFigureOptions, GroupResult, OneRowIs, QuickRequest, XyKind, XyRepeat, XySeries,
        XySpec,
    };
    use serde_json::Value;
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    std::fs::create_dir_all(folder.join("tables")).unwrap();
    std::fs::write(
        folder.join("tables/beads.tsv"),
        "Sample\tIL-6 (pg/mL)\tWell 1\tWell 2\n\
         Standard 1\t2000\t28960\t32670\n\
         Standard 2\t667\t19520\t21860\n\
         Standard 3\t222\t9717\t11110\n\
         Standard 4\t74.1\t3541\t3860\n\
         Standard 5\t24.7\t1203\t1181\n\
         Standard 6\t8.23\t383.8\t354.5\n\
         Standard 7\t2.74\t132.9\t129.9\n\
         Standard 8\t0.914\t61\t63.6\n\
         Patient 1\t\t95.83\t105.8\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("tables/docetaxel.tsv"),
        "\tPC-3\t\t\tDU145\t\t\n\
         Docetaxel (nM)\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\n\
         0.1\t97.5\t102.0\t93.6\t100.4\t98.6\t97.2\n\
         0.3\t95.6\t96.6\t90.1\t99.9\t98.7\t99.7\n\
         1\t78.8\t86.0\t80.8\t94.3\t99.1\t98.3\n\
         3\t53.5\t62.9\t58.7\t95.9\t93.6\t87.9\n\
         10\t28.2\t30.9\t35.3\t78.9\t80.5\t80.7\n\
         30\t21.3\t26.2\t23.0\t60.7\t60.6\t65.6\n\
         100\t22.3\t20.9\t20.8\t32.5\t38.3\t32.2\n\
         300\t19.5\t19.9\t16.4\t18.7\t27.7\t22.1\n",
    )
    .unwrap();
    let reps = || vec!["Exp 1".to_string(), "Exp 2".into(), "Exp 3".into()];
    let spec = CompareSpec {
        table: "tables/docetaxel.tsv".into(),
        groups: Vec::new(),
        row_names: false,
        one_row_is: OneRowIs::Sample,
        compare: CompareWith::Control,
        control: None,
        pairs: Vec::new(),
        correction: None,
        compare_as: CompareAs::Differences,
        test: None,
        left_out: Vec::new(),
        values_name: Some("Viability".into()),
        unit: Some("% of untreated".into()),
        options: GroupFigureOptions::default(),
        output: Some("results/stats/docetaxel".into()),
        figure: Some(CompareFigure {
            file: "results/figures/docetaxel-fit.png".into(),
            format: "png".into(),
            width: 6.0,
            height: 4.5,
            grows: false,
            dpi: 100,
            label: String::new(),
            relative: String::new(),
        }),
        sandhill: Some("0.1.0".into()),
        measures: Vec::new(),
        group_column: None,
        block_column: None,
        repeat_is: None,
        inside: None,
        rows: Vec::new(),
        row_name: None,
        column_name: None,
        xy: Some(XySpec {
            kind: XyKind::Curve,
            header_lines: 2,
            x_column: 0,
            names_column: None,
            series: vec![
                XySeries {
                    name: "PC-3".into(),
                    columns: vec![1, 2, 3],
                    reps: reps(),
                },
                XySeries {
                    name: "DU145".into(),
                    columns: vec![4, 5, 6],
                    reps: reps(),
                },
            ],
            repeat_is: Some(XyRepeat::Experiment),
            model: Some(CurveModel::Dose4),
            x_name: Some("Docetaxel".into()),
            x_unit: Some("nM".into()),
            ..Default::default()
        }),
        survival: None,
        counts: None,
        as_groups: None,
    };
    let beads = CompareSpec {
        table: "tables/beads.tsv".into(),
        values_name: Some("Fluorescence".into()),
        unit: None,
        output: Some("results/stats/beads".into()),
        figure: None,
        xy: Some(XySpec {
            kind: XyKind::Standard,
            header_lines: 1,
            x_column: 1,
            names_column: Some(0),
            series: vec![XySeries {
                name: "Fluorescence".into(),
                columns: vec![2, 3],
                reps: vec!["Well 1".into(), "Well 2".into()],
            }],
            repeat_is: Some(XyRepeat::Wells),
            model: Some(CurveModel::Standard4),
            dilution: Some(1.0),
            weights: Some(CurveWeights::Auto),
            x_name: Some("IL-6".into()),
            x_unit: Some("pg/mL".into()),
            ..Default::default()
        }),
        ..spec.clone()
    };
    std::fs::write(folder.join("quick.R"), sandhill_daemon::quick::run::SCRIPT).unwrap();
    let resolved = [&spec, &beads].map(|spec| {
        let request = QuickRequest::CompareGroups {
            spec: Box::new(spec.clone()),
            live: false,
            record: false,
        };
        serde_json::to_value(sandhill_daemon::quick::run::resolve(folder, &request).unwrap())
            .unwrap()
    });
    std::fs::write(
        folder.join("requests.json"),
        serde_json::to_string(&resolved).unwrap(),
    )
    .unwrap();
    std::fs::write(
        folder.join("test.R"),
        r#"source("quick.R")
requests <- jsonlite::fromJSON("requests.json", simplifyVector = FALSE)
out <- lapply(requests, function(r) tryCatch(sandhill_quick(r), error = function(e) list(error = conditionMessage(e))))
writeLines(as.character(jsonlite::toJSON(out, auto_unbox = TRUE, null = "null", na = "null", digits = NA)), "replies.json")
"#,
    )
    .unwrap();
    let out = Command::new(&rscript)
        .args(["--vanilla", "test.R"])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let replies: Vec<Value> =
        serde_json::from_slice(&std::fs::read(folder.join("replies.json")).unwrap()).unwrap();
    let r: GroupResult = serde_json::from_value(replies[0]["facts"].clone())
        .unwrap_or_else(|e| panic!("{e}: {:?}", replies[0]));
    let xy = r.xy.expect("an X and Y result");
    assert_eq!(xy.model, Some(CurveModel::Dose4));
    assert_eq!(xy.guesses, vec!["DU145".to_string()]);
    assert_eq!(xy.comparisons.len(), 1);
    let c = &xy.comparisons[0];
    assert!(
        c.paired && c.series == "DU145" && c.against == "PC-3",
        "{c:?}"
    );
    assert!(c.ratio.unwrap() > 5.0 && c.p.unwrap() < 0.05, "{c:?}");
    assert_eq!(xy.params.len(), 8);
    assert!(
        r.test.starts_with("Dose and response, four numbers"),
        "{}",
        r.test
    );
    assert!(
        folder.join("results/figures/docetaxel-fit.png").is_file(),
        "no figure"
    );
    let r: GroupResult = serde_json::from_value(replies[1]["facts"].clone())
        .unwrap_or_else(|e| panic!("{e}: {:?}", replies[1]));
    let xy = r.xy.expect("a standard curve");
    assert_eq!(xy.weights, Some(CurveWeights::OverYSquared));
    let amount = xy.unknowns[0].sample.expect("an amount");
    assert!((amount - 1.96).abs() < 0.02, "{amount}");

    // The script outside Sandhill: the same numbers.
    std::fs::create_dir_all(folder.join("scripts")).unwrap();
    std::fs::write(
        folder.join("scripts/sandhill-stats.R"),
        sandhill_daemon::quick::compare_script::STATS_R,
    )
    .unwrap();
    for (name, spec, numbers) in [
        ("docetaxel", &spec, "parameters.tsv"),
        ("beads", &beads, "unknowns.tsv"),
    ] {
        let script =
            sandhill_daemon::quick::compare_script::compare_script(spec, name, "2026-12-09");
        assert!(script.contains("fit_xy("), "{script}");
        let file = format!("scripts/{name}.R");
        std::fs::write(folder.join(&file), script).unwrap();
        let out = Command::new(&rscript)
            .args(["--vanilla", &file])
            .current_dir(folder)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let read = |at: &str| std::fs::read_to_string(folder.join(at).join(numbers)).unwrap();
        assert_eq!(
            read("results/redrawn"),
            read(&format!("results/stats/{name}")),
            "the script's numbers differ from Sandhill's"
        );
    }
}
