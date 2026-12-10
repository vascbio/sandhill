//! Phase 4 of the statistics engine (`docs/design/stats-graphs-plan.md`):
//! time to an event, and counts, run in a real R.
//!
//! The known answers (`tests/fixtures/stats-phase4-answers.json`) were
//! written before the engine: Freireich's 6-MP trial and survival's lung
//! (the log-rank test, Cox's hazard ratio, the medians), the lady tasting
//! tea, Fisher's twins, Agresti's job satisfaction and party by gender,
//! Fleiss's smokers (chi-square and the test for trend), R's own Wilson
//! interval and Newcombe's printed differences. Skips with a message
//! unless `SANDHILL_TEST_RSCRIPT` names an isolated R with jsonlite and
//! survival (ggplot2 for the figures).

mod common;

use std::path::Path;
use std::process::Command;

fn rscript() -> Option<std::path::PathBuf> {
    let Some(r) = std::env::var_os("SANDHILL_TEST_RSCRIPT") else {
        eprintln!(
            "skipping phase 4's engine: choose an isolated test Rscript with SANDHILL_TEST_RSCRIPT"
        );
        return None;
    };
    let r = std::path::PathBuf::from(r);
    let ok = Command::new(&r)
        .args([
            "--vanilla",
            "-e",
            "quit(status = if (all(vapply(c('jsonlite', 'ggplot2', 'survival'), requireNamespace, logical(1), quietly = TRUE))) 0 else 1)",
        ])
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        eprintln!("skipping phase 4's engine: the test R lacks jsonlite, ggplot2 or survival");
        return None;
    }
    Some(r)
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
        .join("../../tests/fixtures/stats-phase4-answers.json")
        .display()
        .to_string()
}

#[test]
fn time_to_an_event_and_counts_meet_the_known_answers() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let code = r#"
k <- jsonlite::fromJSON('FIXTURE', simplifyVector = TRUE)
sv <- sandhill_survival; ct <- sandhill_counts
near <- function(a, b, tol, what) if (!isTRUE(abs(a - b) <= tol)) stop(sprintf("%s: %s against %s", what, format(a, digits = 12), b))
rel <- function(a, b, r, what) near(a, b, r * abs(b), what)
# Freireich: the log-rank test, the hazard ratio, the medians.
f <- k$freireich; ev <- f$event == 1
sm <- sv$sums(f$time, ev, f$group, c("Placebo", "6-MP"))
lr <- sv$chi_of(sm)
near(lr[["statistic"]], f$logrank$chisq, f$logrank$chisq_tolerance, "Freireich log-rank")
near(lr[["p"]], f$logrank$p, f$logrank$p_tolerance, "Freireich p")
d <- data.frame(time = f$time, event = ev, group = f$group)
h <- sv$hazard(d, "Placebo", "6-MP", "cox")
near(h[["estimate"]], f$hazard_ratio$estimate, f$hazard_ratio$tolerance, "HR")
near(h[["low"]], f$hazard_ratio$low, f$hazard_ratio$tolerance, "HR low")
near(h[["high"]], f$hazard_ratio$high, f$hazard_ratio$high_tolerance, "HR high")
mh <- sv$hazard(d, "Placebo", "6-MP", "mantel_haenszel")
rel(mh[["estimate"]], f$mantel_haenszel$estimate, f$mantel_haenszel$relative_tolerance, "MH")
rel(mh[["low"]], f$mantel_haenszel$low, f$mantel_haenszel$relative_tolerance, "MH low")
rel(mh[["high"]], f$mantel_haenszel$high, f$mantel_haenszel$relative_tolerance, "MH high")
for (i in 1:2) { g <- f$medians$group[i]; cv <- sv$curve_of(f$time[f$group == g], ev[f$group == g])
  near(cv$median, f$medians$median[i], 0, "median"); near(cv$low, f$medians$low[i], 0, "median low")
  if (is.na(f$medians$high[i])) stopifnot(is.na(cv$high)) else near(cv$high, f$medians$high[i], 0, "median high") }
st <- sv$chi_of(sv$sums(f$time, ev, f$group, c("Placebo", "6-MP"), stratum = as.character(f$pair)))
near(st[["statistic"]], f$stratified$chisq, 0.05, "stratified"); near(st[["p"]], f$stratified$p, 0.0005, "stratified p")
gb <- sv$sums(f$time, ev, f$group, c("6-MP", "Placebo"), weight = "n")
near(abs(gb$U[1]), f$gehan$w, 1e-9, "Gehan W")
# Lung: status 2 is dead (Q1194: the value said).
l <- k$lung; le <- l$status == l$event_value
cv <- sv$curve_of(l$time, le)
near(cv$median, l$median$estimate, 0, "lung median"); near(cv$low, l$median$low, 0, "lung low"); near(cv$high, l$median$high, 0, "lung high")
lr <- sv$chi_of(sv$sums(l$time, le, as.character(l$sex), c("1", "2")))
near(lr[["statistic"]], l$logrank_by_sex$chisq, l$logrank_by_sex$chisq_tolerance, "lung log-rank")
near(lr[["p"]], l$logrank_by_sex$p, l$logrank_by_sex$p_tolerance, "lung p")
h <- sv$hazard(data.frame(time = l$time, event = le, group = as.character(l$sex)), "2", "1", "cox")
near(h[["estimate"]], l$hazard_ratio$estimate, l$hazard_ratio$tolerance, "lung HR")
# Counts.
te <- k$tea; f1 <- stats::fisher.test(te$table, alternative = "greater"); o <- ct$odds_ratio(te$table, level = 0.90)
near(f1$p.value, te$p, 0.00005, "tea"); near(o[["estimate"]], te$odds_ratio, 0.000005, "tea OR"); near(o[["low"]], te$low, 0.00000005, "tea low")
cv <- k$convictions; fa <- ct$fisher_any(cv$table)
near(fa$p, cv$p, 0.00000005, "convictions p"); o <- ct$odds_ratio(cv$table); near(o[["estimate"]], cv$odds_ratio, 0.000000005, "conv OR")
near(o[["low"]], cv$low, 0.0000000005, "conv low"); near(o[["high"]], cv$high, 0.0000000005, "conv high")
near(ct$fisher_any(k$job$table)$p, k$job$p, 0.00005, "job")
pa <- k$party; x <- suppressWarnings(stats::chisq.test(pa$table, correct = FALSE))
near(x$statistic[[1]], pa$chisq, 0.005, "party"); near(x$p.value, pa$p, 0.0005e-07, "party p")
sk <- k$smokers; m <- cbind(sk$smokers, sk$patients - sk$smokers)
x <- suppressWarnings(stats::chisq.test(m, correct = FALSE)); near(x$statistic[[1]], sk$chisq, 0.05, "smokers"); near(x$p.value, sk$p, 0.0000005, "smokers p")
tr <- stats::prop.trend.test(sk$smokers, sk$patients); near(tr$statistic[[1]], sk$trend_chisq, 0.00005, "trend"); near(tr$p.value, sk$trend_p, 0.0000005, "trend p")
w <- ct$wilson(k$wilson$x, k$wilson$n); near(w[["low"]], k$wilson$low, 5e-8, "wilson low"); near(w[["high"]], k$wilson$high, 5e-8, "wilson high")
nc <- k$newcombe; for (i in 1:2) { d <- ct$newcombe(nc$x1[i], nc$n1[i], nc$x2[i], nc$n2[i])
  near(d[["low"]], nc$low[i], 0.00005, "newcombe low"); near(d[["high"]], nc$high[i], 0.00005, "newcombe high") }
kr <- k$kras; tb <- kr$table
d <- ct$newcombe(tb[1,1], sum(tb[1,]), tb[2,1], sum(tb[2,])); rel(d[["low"]], kr$diff_low, kr$relative_tolerance, "kras diff low"); rel(d[["high"]], kr$diff_high, kr$relative_tolerance, "kras diff high")
rr <- ct$risk_ratio(tb[1,1], sum(tb[1,]), tb[2,1], sum(tb[2,])); rel(rr[["estimate"]], kr$risk_ratio, kr$relative_tolerance, "rr"); rel(rr[["low"]], kr$rr_low, kr$relative_tolerance, "rr low"); rel(rr[["high"]], kr$rr_high, kr$relative_tolerance, "rr high")
o <- ct$odds_ratio(tb); rel(o[["estimate"]], kr$odds_ratio, kr$relative_tolerance, "kras OR"); rel(o[["low"]], kr$or_low, kr$relative_tolerance, "kras OR low"); rel(o[["high"]], kr$or_high, kr$relative_tolerance, "kras OR high")
near(stats::fisher.test(tb)$p.value, kr$p, 5e-10, "kras p")
"#
    .replace("FIXTURE", &fixture());
    r_code(&rscript, dir.path(), &code);
}
