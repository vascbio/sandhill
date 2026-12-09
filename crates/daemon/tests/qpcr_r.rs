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

mod common;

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
fn run_r(folder: &Path, code: &str, test: &str) -> Option<String> {
    std::fs::write(folder.join("quick.R"), sandhill_daemon::quick::run::SCRIPT).unwrap();
    let empty = folder.join("no-user-library");
    std::fs::create_dir_all(&empty).unwrap();
    let script = format!(
        "missing <- Filter(function(p) !requireNamespace(p, quietly = TRUE), c(\"ggplot2\", \"emmeans\", \"jsonlite\"))\n\
         if (length(missing)) {{ cat('MISSING', missing, '\\n'); quit(status = 0) }}\n\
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
        Err(err) => {
            eprintln!("skipping {test}: R is needed ({err})");
            return None;
        }
    };
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr);
    if let Some(line) = stdout.lines().find(|l| l.starts_with("MISSING")) {
        eprintln!("skipping {test}: R lacks{}", &line["MISSING".len()..]);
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
stopifnot(any(grepl("4 comparisons; each p-value is also adjusted for the 4 (Holm's method).", texts, fixed = TRUE)))
stopifnot(any(grepl("3 samples in each group; the tests use 3 values a group, not 9 wells.", texts, fixed = TRUE)))
# Written for the person, every digit kept, and laid out for Prism.
written <- read.delim("results/fold-changes.tsv")
stopifnot(nrow(written) == 4L, abs(written$doublings[written$target == "KLK3"] - 5.01) < 1e-12)
prism <- read.csv("results/prism/KLK3.csv", check.names = FALSE)
stopifnot(identical(names(prism), c("Vehicle", "R1881")), abs(mean(log2(prism$Vehicle))) < 1e-12)
# The sentence and the methods.
stopifnot(startsWith(r$sentence, "KLK3 is 32 times Vehicle with R1881 (95% interval 28 to 38)"))
stopifnot(grepl("Welch's t-test for two groups", r$facts$methods, fixed = TRUE),
          grepl("Dunnett's adjustment", r$facts$methods, fixed = TRUE),
          grepl("Holm's method across all 4 comparisons", r$facts$methods, fixed = TRUE))
cat("SENTENCE", r$sentence, "\n")
"#
    );
    let Some(out) = run_r(dir.path(), &code, "qpcr compare") else {
        return;
    };
    assert!(out.contains("SENTENCE KLK3 is 32 times Vehicle"), "{out}");
}

/// Dunnett's p comes from a random method: each target has its own fixed
/// seed, so the same table gives the same p whatever ran before, and the
/// session's own random numbers are put back (stats-graphs-plan, phase 0).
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
bars <- s; bars$figure <- list(bars = TRUE, text_size = 18, title = "KLK3 and friends")
bars$colours <- list(scheme = "colour_blind", groups = list(list("R1881", "#123456")))
stopifnot(identical(draw("qpcr_by_group", "qpcr_samples", bars, "bars")$facts$bars, TRUE))
draw("qpcr_fold_changes", "qpcr_fold_changes", s, "forest")
draw("qpcr_reference_cq", "t_reference_genes", s, "cq")
draw("qpcr_stability", "t_stability", s, "m")
# With two reference genes geNorm's M has no figure of its own.
r <- q(c(list(action = "plot", plot = "qpcr_stability", table = "t_two", settings = s), fig("none")))
stopifnot(!file.exists(file.path("figures", "f-none.png")))
"##
    );
    run_r(dir.path(), &code, "qpcr figures");
}
