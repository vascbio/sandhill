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

use crate::common;

use std::path::Path;
use std::process::Command;

#[track_caller]
fn rscript() -> Option<std::path::PathBuf> {
    common::test_rscript().filter(|r| common::r_has(r, &["jsonlite", "ggplot2", "survival"]))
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
# Phase 5 (Q1213): the hazard ratio inside each pair, Cox's and Mantel-Haenszel's.
dp <- data.frame(time = f$time, event = ev, group = f$group, stratum = as.character(f$pair))
fs <- f$stratified
hs <- sv$hazard(dp, "Placebo", "6-MP", "cox", by = TRUE)
for (w in c("estimate", "low", "high")) rel(hs[[w]], fs$hazard_ratio[[w]], fs$hazard_ratio$relative_tolerance, paste("HR by pair", w))
ms <- sv$hazard(dp, "Placebo", "6-MP", "mantel_haenszel", by = TRUE)
for (w in c("estimate", "low", "high")) rel(ms[[w]], fs$mantel_haenszel[[w]], fs$mantel_haenszel$relative_tolerance, paste("MH by pair", w))
fp <- sv$first_in_pair(dp, "Placebo", "6-MP")
stopifnot(fp[["of"]] == fs$first_in_pair$Placebo, fp[["against"]] == fs$first_in_pair[["6-MP"]])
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
# Freireich and lung through Sandhill's own request: the hazard ratio said
# as 1 or more (lung's sex 1 against sex 2, 1 / 0.5880), the medians.
utils::write.table(data.frame(Weeks = f$time, Relapsed = f$event, Treatment = f$group), "remission.tsv", sep = "\t", quote = FALSE, row.names = FALSE)
r <- sandhill_compare$run(list(table = "remission.tsv", survival = list(time_column = 0, event_column = 1, group_column = 2, event_value = "1",
                                                                      groups = c("6-MP", "Placebo"), event_word = "relapsed")))
pr <- r$survival$pairs
stopifnot(r$can_test, pr$group == "Placebo", pr$against == "6-MP")
near(r$survival$statistic, f$logrank$chisq, f$logrank$chisq_tolerance, "request log-rank"); near(pr$hazard_ratio, f$hazard_ratio$estimate, f$hazard_ratio$tolerance, "request HR")
near(r$survival$groups$median[2], 8, 0, "request median"); stopifnot(is.na(r$survival$groups$high[1]))
stopifnot(grepl("relapsed 4.8 times as fast", r$sentence))
utils::write.table(data.frame(time = l$time, status = l$status, sex = l$sex), "lung.tsv", sep = "\t", quote = FALSE, row.names = FALSE)
r <- sandhill_compare$run(list(table = "lung.tsv", survival = list(time_column = 0, event_column = 1, group_column = 2, event_value = "2")))
pr <- r$survival$pairs
stopifnot(pr$group == "1", pr$against == "2")
near(pr$hazard_ratio, 1 / l$hazard_ratio$estimate, l$hazard_ratio$tolerance / l$hazard_ratio$estimate^2 * 1.01, "lung HR turned round")
near(r$survival$p, l$logrank_by_sex$p, l$logrank_by_sex$p_tolerance, "lung request p")
r <- sandhill_compare$run(list(table = "lung.tsv", survival = list(time_column = 0, event_column = 1, event_value = "2")))
near(r$survival$groups$median, l$median$estimate, 0, "lung one curve"); near(r$survival$groups$low, l$median$low, 0, "lung one curve low")
# Prism's layout (Q1195): the same 42 people, the same test.
writeLines(c("Weeks\t6-MP\tPlacebo", sprintf("%d\t%s\t%s", f$time, ifelse(f$group == "6-MP", f$event, ""), ifelse(f$group == "Placebo", f$event, ""))), "prism.tsv")
r <- sandhill_compare$run(list(table = "prism.tsv", survival = list(layout = "prism", time_column = 0, event_value = "1")))
near(r$survival$statistic, f$logrank$chisq, f$logrank$chisq_tolerance, "Prism's layout")
# People who lack something (Juanjose, 2026-12-27): every one is named, in
# both layouts, and nobody is dropped without a word. A time of 0 counts,
# as R's own survival counts it.
rows <- function(time, event, arm = f$group, ...) {
  write.table(data.frame(who = paste("Patient", seq_along(time)), Weeks = time, Relapsed = event, Treatment = arm), "gaps.tsv",
              sep = "\t", quote = FALSE, row.names = FALSE, na = "")
  sandhill_compare$run(list(table = "gaps.tsv", survival = list(names_column = 0, time_column = 1, event_column = 2, group_column = 3, event_value = "1",
                                                                                 event_name = "Relapsed"), ...))
}
two <- function(time, event) {
  p <- f$group == "Placebo"; e <- ifelse(is.na(event), "", event)
  writeLines(c("Weeks\t6-MP\tPlacebo", sprintf("%s\t%s\t%s", ifelse(is.na(time), "", time), ifelse(p, "", e), ifelse(p, e, ""))), "gaps2.tsv")
  sandhill_compare$run(list(table = "gaps2.tsv", survival = list(layout = "prism", time_column = 0, event_value = "1")))
}
stops <- function(what, said) { got <- tryCatch({ what; "nothing" }, error = conditionMessage)
  if (!identical(got, said)) stop(sprintf("said %s, not %s", got, said)) }
put <- function(x, i, v) { x[i] <- v; x }
stops(rows(put(f$time, 2L, NA), f$event), "Patient 2 has an event but no time. Type the time, or leave the row out with a reason.")
stops(rows(put(f$time, c(2L, 5L, 9L), NA), f$event), "Patient 2, Patient 5 and Patient 9 have an event but no time. Type the time, or leave the rows out with a reason.")
stops(rows(f$time, put(f$event, 2L, NA)), "Patient 2 has a time but no event. Type the event's value, or leave the row out with a reason.")
stops(rows(put(f$time, 2L, -4), f$event), "Patient 2 has a time below 0. Type a time of 0 or more, or leave the row out with a reason.")
stops(rows(put(f$time, 2L, "n.d."), f$event), "Patient 2 has a time that is not a number. Type a number, or leave the row out with a reason.")
stops(rows(f$time, f$event, put(f$group, 2L, NA)), "Patient 2 has a time but no group. Type the group, or leave the row out with a reason.")
stops(two(put(f$time, 2L, NA), f$event), "Row 2 has an event but no time. Type the time, or leave the row out with a reason.")
stops(two(f$time, put(f$event, 2L, NA)), "Row 2 has a time but no event. Type the event's value, or leave the row out with a reason.")
stops(two(put(f$time, 2L, -4), f$event), "Row 2 has a time below 0. Type a time of 0 or more, or leave the row out with a reason.")
said <- function(r, kind) r$checks$text[r$checks$kind == kind]
r <- rows(put(f$time, 2L, NA), put(f$event, 2L, NA))
stopifnot(identical(said(r, "uncounted"), "Patient 2 has no time and nothing under Relapsed: not counted."), sum(r$survival$groups$n) == 41)
want <- survival::survdiff(survival::Surv(f$time[-2], f$event[-2]) ~ f$group[-2])
near(r$survival$statistic, want$chisq, 1e-9, "one person fewer")
left <- rows(put(f$time, 2L, NA), f$event, left_out = list(list(at = list(line = 2, column = 1, text = ""), row = "Patient 2", reason = "unknown")))
stopifnot(!length(said(left, "uncounted")), sum(left$survival$groups$n) == 41)
near(left$survival$statistic, want$chisq, 1e-9, "the same person left out")
r <- rows(put(f$time, 2L, 0), f$event)
stopifnot(startsWith(said(r, "zero"), "A time of 0 counts (Patient 2): "), sum(r$survival$groups$n) == 42)
want <- survival::survdiff(survival::Surv(put(f$time, 2L, 0), f$event) ~ f$group)
near(r$survival$statistic, want$chisq, 1e-9, "a time of 0")
# Who had the event by when, in words that may go into a paper: said for
# each group, whether nobody, fewer than half or half and more had it, and
# never as if half of a group had when the curve alone comes to half.
arms <- function(a, b = NULL, ...) {
  one <- function(g, name) if (length(g)) data.frame(Months = abs(g), Died = as.integer(g > 0), Arm = name)
  utils::write.table(rbind(one(a, "Control"), one(b, "Drug")), "arms.tsv", sep = "\t", quote = FALSE, row.names = FALSE)
  sandhill_compare$run(list(table = "arms.tsv", survival = c(list(time_column = 0, event_column = 1, event_value = "1", event_word = "died", events_word = "deaths",
                                                                time_unit = "months", on_words = TRUE, ...), if (length(b)) list(group_column = 2))))
}
# A time below 0 here: last seen then, alive.
half <- c(3, 5, 8, -9)
for (one in list(list(c(-10, -12, -14, -15), "on drug, none of the 4 died by 15 months", "Drug has no median: no one died in the 15 months followed."),
                 list(c(6, -12, -14, -15), "on drug, 1 of 4 died by 15 months, fewer than half", "Drug has no median: fewer than half died in the 15 months followed."),
                 list(c(6, 7, -15, -15), "on drug, 2 of 4 died by 15 months (median 7 months)", NULL),
                 list(c(6, -7, -8, 9, 15), "on drug, 3 of 5 died by 15 months (median 9 months)", NULL),
                 # Fewer than half seen to die, and yet the curve comes to half.
                 list(c(-1, -2, -3, 6, 7, -15), "on drug, 2 of 6 died by 15 months (median 7 months)", NULL),
                 list(c(6, 7, 11, 15), "on drug, 4 of 4 died by 15 months (median 9 months)", NULL))) {
  r <- arms(half, one[[1]])
  # Whoever died faster is said first.
  each <- strsplit(sub("\\.$", "", tolower(sub("^.*[0-9]\\)?\\. ", "", r$sentence))), "; ")[[1]]
  if (!setequal(each, c("on control, 3 of 4 died by 9 months (median 6.5 months)", one[[2]])) || !identical(said(r, "median")[grepl("no median", said(r, "median"))], as.character(one[[3]])))
    stop(paste(c(r$sentence, said(r, "median")), collapse = "\n"))
}
r <- arms(half)
if (r$sentence != "3 of 4 people died by 9 months: median 6.5 months (95% interval 3 to not reached).") stop(r$sentence)
r <- arms(c(6, -12, -14, -15))
if (r$sentence != "1 of 4 people died by 15 months, fewer than half, so there is no median." || said(r, "median") != "The curve has no median: fewer than half died in the 15 months followed.")
  stop(paste(c(r$sentence, said(r, "median")), collapse = "\n"))
# Groups named by a letter or a number, and an event without a word.
utils::write.table(data.frame(Months = abs(half), Died = c(1, 1, 1, 0), Arm = c("A", "B", "A", "B")), "arms.tsv", sep = "\t", quote = FALSE, row.names = FALSE)
r <- sandhill_compare$run(list(table = "arms.tsv", survival = list(time_column = 0, event_column = 1, group_column = 2, event_value = "1", time_unit = "months")))
if (!endsWith(r$sentence, "In A, 2 of 2 had the event by 8 months (median 5.5 months); in B, 1 of 2 had the event by 9 months (median 5 months).")) stop(r$sentence)
# R's package is named for what it did, and the tests as Sandhill's own.
for (q in list(list(arms(half), "(survfit). R "),
               list(arms(half, c(6, 7, 11, 15)), "(survfit, coxph); the log-rank test was worked out by Sandhill's own R code. R "),
               list(arms(half, c(6, 7, 11, 15), test = "gehan"), "(survfit, coxph); the Gehan–Breslow–Wilcoxon test was worked out by Sandhill's own R code. R "),
               list(arms(half, c(6, 7, 11, 15), hazard = "mantel_haenszel"),
                    "(survfit, coxph); the log-rank test and the Mantel–Haenszel hazard ratios were worked out by Sandhill's own R code. R ")))
  if (!grepl(paste(" Analysed with R's survival package", q[[2]]), q[[1]]$methods, fixed = TRUE)) stop(q[[1]]$methods)
# Counts.
te <- k$tea; f1 <- stats::fisher.test(te$table, alternative = "greater"); o <- ct$odds_ratio(te$table, level = 0.90)
near(f1$p.value, te$p, 0.00005, "tea"); near(o[["estimate"]], te$odds_ratio, 0.000005, "tea OR"); near(o[["low"]], te$low, 0.00000005, "tea low")
cv <- k$convictions; fa <- ct$fisher_any(cv$table)
near(fa$p, cv$p, 0.00000005, "convictions p"); o <- ct$odds_ratio(cv$table); near(o[["estimate"]], cv$odds_ratio, 0.000000005, "conv OR")
near(o[["low"]], cv$low, 0.0000000005, "conv low"); near(o[["high"]], cv$high, 0.0000000005, "conv high")
near(ct$fisher_any(k$job$table)$p, k$job$p, 0.00005, "job")
# Party and smokers through Sandhill's own request: chi-square across the
# table, and the smokers' test for trend in Change….
counts_run <- function(m, ...) {
  utils::write.table(cbind(data.frame(name = rownames(m)), as.data.frame(m)), "counts.tsv", sep = "\t", quote = FALSE, row.names = FALSE)
  sandhill_compare$run(list(table = "counts.tsv", counts = list(...)))
}
pa <- k$party; m <- pa$table; dimnames(m) <- list(pa$rows, pa$columns)
r <- counts_run(m); stopifnot(r$can_test, r$counts$test == "chisq")
near(r$counts$statistic, pa$chisq, 0.005, "party"); near(r$counts$p, pa$p, 0.0005e-07, "party p"); near(r$counts$df, pa$df, 0, "party df")
near(r$counts$rows$expected[1], pa$expected_first, 0.00005, "party expected")
sk <- k$smokers; m <- cbind(sk$smokers, sk$patients - sk$smokers); dimnames(m) <- list(paste("Group", 1:4), c("Smokers", "Not"))
r <- counts_run(m); stopifnot(r$counts$test == "chisq")
near(r$counts$statistic, sk$chisq, 0.05, "smokers"); near(r$counts$p, sk$p, 0.0000005, "smokers p")
near(r$counts$trend, sk$trend_chisq, 0.00005, "trend"); near(r$counts$trend_p, sk$trend_p, 0.0000005, "trend p")
r <- counts_run(m, test = "trend", ordered = TRUE); near(r$counts$p, sk$trend_p, 0.0000005, "trend as the test")
stopifnot(nrow(r$counts$pairs) == 6L, all(r$counts$pairs$p_adjusted >= r$counts$pairs$p))
# The twins as a request: Fisher's p and the odds ratio, the first row
# (Dizygotic) the control, the odds ratio said for Monozygotic.
cv <- k$convictions; m <- cv$table; dimnames(m) <- list(cv$rows, cv$columns)
r <- counts_run(m); od <- r$counts$measures[r$counts$measures$measure == "odds_ratio", ]
near(r$counts$p, cv$p, 0.00000005, "convictions as a request")
near(od$estimate, 1 / cv$odds_ratio, 1e-6 / cv$odds_ratio, "convictions OR turned round")
w <- ct$wilson(k$wilson$x, k$wilson$n); near(w[["low"]], k$wilson$low, 5e-8, "wilson low"); near(w[["high"]], k$wilson$high, 5e-8, "wilson high")
nc <- k$newcombe; for (i in 1:2) { d <- ct$newcombe(nc$x1[i], nc$n1[i], nc$x2[i], nc$n2[i])
  near(d[["low"]], nc$low[i], 0.00005, "newcombe low"); near(d[["high"]], nc$high[i], 0.00005, "newcombe high") }
kr <- k$kras; tb <- kr$table
d <- ct$newcombe(tb[1,1], sum(tb[1,]), tb[2,1], sum(tb[2,])); rel(d[["low"]], kr$diff_low, kr$relative_tolerance, "kras diff low"); rel(d[["high"]], kr$diff_high, kr$relative_tolerance, "kras diff high")
rr <- ct$risk_ratio(tb[1,1], sum(tb[1,]), tb[2,1], sum(tb[2,])); rel(rr[["estimate"]], kr$risk_ratio, kr$relative_tolerance, "rr"); rel(rr[["low"]], kr$rr_low, kr$relative_tolerance, "rr low"); rel(rr[["high"]], kr$rr_high, kr$relative_tolerance, "rr high")
o <- ct$odds_ratio(tb); rel(o[["estimate"]], kr$odds_ratio, kr$relative_tolerance, "kras OR"); rel(o[["low"]], kr$or_low, kr$relative_tolerance, "kras OR low"); rel(o[["high"]], kr$or_high, kr$relative_tolerance, "kras OR high")
near(stats::fisher.test(tb)$p.value, kr$p, 5e-10, "kras p")
# Two of three pairs differ: each said with its p-value (R stopped here,
# asking one p-value of two). Counts, then times.
m <- rbind(c(2, 28), c(20, 10), c(21, 9)); dimnames(m) <- list(c("A", "B", "C"), c("Yes", "No"))
r <- counts_run(m, outcome = "answered")
ps <- vapply(list(1:2, c(1, 3), 2:3), function(i) stats::fisher.test(m[i, ])$p.value, 0)
stopifnot(r$can_test, max(abs(sort(r$counts$pairs$p) - sort(ps))) < 1e-12, max(abs(sort(r$counts$pairs$p_adjusted) - sort(stats::p.adjust(ps, "holm")))) < 1e-12,
          grepl("2 of the 3 pairs differ after Holm’s: A against B (p < 0.0001) and A against C (p < 0.0001).", r$sentence, fixed = TRUE))
long <- data.frame(Weeks = c(1:12, 21:32, 22:33), Relapsed = 1, Treatment = rep(c("None", "Drug A", "Drug B"), each = 12))
utils::write.table(long, "three.tsv", sep = "\t", quote = FALSE, row.names = FALSE)
r <- sandhill_compare$run(list(table = "three.tsv", survival = list(time_column = 0, event_column = 1, group_column = 2, event_value = "1", event_word = "relapsed")))
two <- long[long$Treatment != "Drug B", ]
want <- survival::survdiff(survival::Surv(Weeks, Relapsed) ~ Treatment, data = two)
got <- r$survival$pairs$p[r$survival$pairs$group %in% two$Treatment & r$survival$pairs$against %in% two$Treatment]
stopifnot(r$can_test, sum(r$survival$pairs$p_adjusted < 0.05) == 2L, abs(got - stats::pchisq(want$chisq, 1, lower.tail = FALSE)) < 1e-9,
          grepl("2 of the 3 pairs differ after Holm’s:", r$sentence, fixed = TRUE))
"#
    .replace("FIXTURE", &fixture());
    r_code(&rscript, dir.path(), &code);
}

/// A request as the app sends it: resolved, run by `quick.R`, its reply
/// read into the result types; then the script Script and Methods…
/// writes, run outside Sandhill, giving the same tables.
fn request_and_script(
    rscript: &Path,
    folder: &Path,
    spec: &sandhill_proto::CompareSpec,
    stem: &str,
    tables: &[&str],
) -> sandhill_proto::GroupResult {
    use sandhill_proto::QuickRequest;
    std::fs::write(folder.join("quick.R"), sandhill_daemon::quick::run::SCRIPT).unwrap();
    let request = QuickRequest::CompareGroups {
        spec: Box::new(spec.clone()),
        live: false,
        record: false,
    };
    let resolved =
        serde_json::to_value(sandhill_daemon::quick::run::resolve(folder, &request).unwrap())
            .unwrap();
    std::fs::write(
        folder.join("requests.json"),
        serde_json::to_string(&vec![resolved]).unwrap(),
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
    let out = Command::new(rscript)
        .args(["--vanilla", "test.R"])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let replies: Vec<serde_json::Value> =
        serde_json::from_slice(&std::fs::read(folder.join("replies.json")).unwrap()).unwrap();
    let result: sandhill_proto::GroupResult = serde_json::from_value(replies[0]["facts"].clone())
        .unwrap_or_else(|e| panic!("{e}: {:?}", replies[0]));
    let figure = spec.figure.as_ref().unwrap();
    assert!(folder.join(&figure.file).is_file(), "no figure");
    let saved: Vec<String> = tables
        .iter()
        .map(|t| {
            std::fs::read_to_string(folder.join(format!("results/stats/{stem}/{t}")))
                .unwrap_or_else(|e| panic!("{t}: {e}"))
        })
        .collect();

    std::fs::create_dir_all(folder.join("scripts")).unwrap();
    std::fs::write(
        folder.join("scripts/sandhill-stats.R"),
        sandhill_daemon::quick::compare_script::STATS_R,
    )
    .unwrap();
    let script = sandhill_daemon::quick::compare_script::compare_script(spec, stem, "2026-12-09");
    std::fs::write(folder.join(format!("scripts/{stem}.R")), &script).unwrap();
    let out = Command::new(rscript)
        .args(["--vanilla", &format!("scripts/{stem}.R")])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{script}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    for (t, text) in tables.iter().zip(saved) {
        assert_eq!(
            std::fs::read_to_string(folder.join(format!("results/redrawn/{t}"))).unwrap(),
            text,
            "the script's {t} differs from Sandhill's"
        );
    }
    result
}

fn spec_for(table: &str, figure: &str) -> sandhill_proto::CompareSpec {
    use sandhill_proto::{
        CompareAs, CompareFigure, CompareSpec, CompareWith, GroupFigureOptions, OneRowIs,
    };
    CompareSpec {
        table: table.into(),
        groups: Vec::new(),
        row_names: true,
        one_row_is: OneRowIs::Sample,
        compare: CompareWith::Control,
        control: None,
        pairs: Vec::new(),
        correction: None,
        compare_as: CompareAs::Differences,
        test: None,
        left_out: Vec::new(),
        values_name: None,
        unit: None,
        options: GroupFigureOptions::default(),
        output: None,
        figure: Some(CompareFigure {
            file: figure.into(),
            format: "png".into(),
            width: 4.7,
            height: 3.9,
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
        xy: None,
        survival: None,
        counts: None,
        as_groups: None,
    }
}

/// Freireich's 42 people as the drawing's table (a name, the weeks,
/// Relapsed, the treatment), one row left out with its reason: the
/// request and its script give the same groups and comparison.
#[test]
fn survival_runs_as_a_request_and_as_its_script() {
    use sandhill_proto::{HazardMethod, LeftOut, SurvivalSpec, SurvivalTest};
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    let k: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture()).unwrap()).unwrap();
    let f = &k["freireich"];
    let mut text = String::from("\tWeeks\tRelapsed\tTreatment\n");
    for i in 0..f["time"].as_array().unwrap().len() {
        text.push_str(&format!(
            "Patient {}\t{}\t{}\t{}\n",
            i + 1,
            f["time"][i],
            f["event"][i],
            f["group"][i].as_str().unwrap()
        ));
    }
    std::fs::create_dir_all(folder.join("tables")).unwrap();
    std::fs::write(folder.join("tables/remission.tsv"), text).unwrap();
    let mut spec = spec_for(
        "tables/remission.tsv",
        "results/figures/remission-survival.png",
    );
    spec.survival = Some(SurvivalSpec {
        time_column: 1,
        event_column: 2,
        event_value: "1".into(),
        group_column: Some(3),
        names_column: Some(0),
        groups: vec!["6-MP".into(), "Placebo".into()],
        test: SurvivalTest::Logrank,
        hazard: HazardMethod::Cox,
        time_name: Some("Weeks".into()),
        time_unit: Some("weeks".into()),
        event_name: Some("Relapsed".into()),
        event_word: Some("relapsed".into()),
        without_word: Some("had not yet relapsed".into()),
        events_word: Some("relapses".into()),
        group_name: Some("Treatment".into()),
        on_words: true,
        y_name: Some("Not yet relapsed".into()),
        ..Default::default()
    });
    let r = request_and_script(
        &rscript,
        folder,
        &spec,
        "remission",
        &["groups.tsv", "comparisons.tsv"],
    );
    let sv = r.survival.expect("a survival result");
    assert!(
        r.overall.is_empty() && r.test == "Log-rank",
        "{} / {}",
        r.overall,
        r.test
    );
    assert_eq!(sv.groups.len(), 2);
    assert_eq!(sv.groups[0].median, Some(23.0));
    assert_eq!(sv.groups[0].high, None, "6-MP's upper limit is not reached");
    assert_eq!(sv.pairs.len(), 1);
    let p = &sv.pairs[0];
    assert_eq!((p.group.as_str(), p.against.as_str()), ("Placebo", "6-MP"));
    assert!((p.hazard_ratio.unwrap() - 4.817).abs() < 0.0005, "{p:?}");
    assert!(sv.tail.is_some() && sv.crossing.is_empty(), "{sv:?}");
    assert!(r.checks.iter().all(|c| c.level == "ok"), "{:?}", r.checks);

    // Mantel–Haenszel's hazard ratio (Change…), Cox's beside it, and a
    // row left out with its reason.
    spec.survival.as_mut().unwrap().hazard = HazardMethod::MantelHaenszel;
    spec.left_out = vec![LeftOut {
        row: "Patient 1".into(),
        group: String::new(),
        reason: "Lost to follow-up at once".into(),
        measure: None,
        ..Default::default()
    }];
    let r = request_and_script(
        &rscript,
        folder,
        &spec,
        "remission",
        &["groups.tsv", "comparisons.tsv"],
    );
    let sv = r.survival.unwrap();
    assert_eq!(sv.groups.iter().map(|g| g.n).sum::<u32>(), 41);
    assert_eq!(sv.hazard, HazardMethod::MantelHaenszel);
    let p = &sv.pairs[0];
    assert!(p.cox.is_some() && p.cox != p.hazard_ratio, "{p:?}");
}

/// What is said of the people last seen without the event, for no one, one
/// person and two, and of groups whose names are numbers or hold them.
#[test]
fn people_last_seen_are_said_by_how_many_they_are() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    r_code(
        &rscript,
        dir.path(),
        r#"
wrong <- character()
# Two groups of five, the last `n` of each group last seen without it.
people <- function(n, groups) data.frame(t = c(1, 2, 3, 4, 6, 2, 3, 5, 7, 8),
  e = unlist(lapply(n, function(k) rep(1:0, c(5L - k, k)))), g = rep(groups, each = 5L))
said <- function(d, ..., without = "were still alive") {
  utils::write.table(cbind(name = paste("P", seq_len(nrow(d))), d), "p.tsv", sep = "	", row.names = FALSE, quote = FALSE)
  sandhill_compare$run(list(table = "p.tsv", survival = list(layout = "rows", time_column = 1L, event_column = 2L, event_value = "1",
    group_column = if (length(unique(d$g)) > 1L) 3L, names_column = 0L, groups = if (length(unique(d$g)) > 1L) as.list(unique(as.character(d$g))), time_unit = "weeks", event_word = "died",
    without_word = without, events_word = "deaths", ...)))
}
has <- function(r, ...) for (want in c(...)) if (!any(grepl(want, c(r$checks$text, r$sentence, r$methods), fixed = TRUE)))
  wrong <<- c(wrong, paste0("lacks ", want, "
  ", paste(c(r$checks$text, r$sentence, r$methods), collapse = "
  ")))
lacks <- function(r, ...) for (want in c(...)) if (any(grepl(want, c(r$checks$text, r$sentence, r$methods), fixed = TRUE)))
  wrong <<- c(wrong, paste0("has ", want))
r <- said(people(c(1L, 2L), c("Control", "Drug")), group_name = "Treatment", on_words = TRUE)
has(r, "1 person on control was still alive when last seen (the tick): they count until then.", "2 people on drug were still alive when last seen (the ticks): each counts until then.")
r <- said(people(c(0L, 1L), c("Control", "Drug")), group_name = "Treatment", on_words = TRUE, without = "had not yet progressed")
has(r, "1 person on drug had not yet progressed when last seen")
lacks(r, "0 people on control")
# Numbers for names, with a column's name to say them by and with none.
r <- said(people(c(1L, 4L), c("1", "2")), group_name = "Sex")
has(r, "1 person in sex 1 was still alive", "4 people in sex 2 were still alive", "Sex 2 has no median", "Sex 1 died")
r <- said(people(c(1L, 4L), c("1", "2")), group_name = "Arm", on_words = TRUE)
has(r, "1 person on arm 1 was still alive", "People on arm 1 died")
r <- said(people(c(1L, 4L), c("1", "2")))
has(r, "1 person in group 1 was still alive", "4 people in group 2 were", "Group 2 has no median")
# A name that holds a number is said as it is.
r <- said(people(c(1L, 2L), c("6-MP", "Dose 2")), group_name = "Treatment", on_words = TRUE)
has(r, "1 person on 6-MP was still alive", "2 people on dose 2 were still alive")
# One person in all.
r <- said(data.frame(t = 5, e = 1L, g = "a"))
has(r, "1 person was followed for 5 to 5 weeks (1 death)")
# The line under the figure names ticks only where it draws some.
caption <- function(d) {
  s <- list(survival = list(groups = c("a", "b"), without_word = "were still alive"))
  used <- data.frame(time = d$t, event = d$e == 1L, group = as.character(d$g))
  curves <- lapply(split(used, used$group), function(u) sandhill_survival$curve_of(u$time, u$event))
  risk <- expand.grid(at = c(0, 4, 8), group = c("a", "b"), n = 1L, stringsAsFactors = FALSE)
  attr(sandhill_survival$figure_curves(curves, used, c("a", "b"), risk, s), "sandhill_caption")
}
if (requireNamespace("ggplot2", quietly = TRUE)) {
  none <- caption(people(c(0L, 0L), c("a", "b"))); one <- caption(people(c(0L, 1L), c("a", "b")))
  if (!identical(none, "Steps: Kaplan–Meier. Under the axis: the people still followed.")) wrong <- c(wrong, none)
  if (!identical(one, "Steps: Kaplan–Meier. Ticks: people who were still alive when last seen. Under the axis: the people still followed.")) wrong <- c(wrong, one)
}
if (length(wrong)) stop(paste(wrong, collapse = "
"))
"#,
    );
}

/// Every number at risk under survival's curves is whole: not cut by the
/// curves' panel, not over another number, a name or a time, and inside the
/// figure; so are the times, the groups' names and the line under them.
/// Measured where R puts them, for one to twelve groups with short and long
/// names, one to four digits, the text sizes of Options… and the sizes of
/// Save…, in a picture and in a PDF, and at a figure page's one size. Before
/// 2026-12-28, 2500 read 500 at the usual size.
/// It takes about 15 seconds: R lays out some thirty figures.
#[test]
fn every_number_at_risk_is_whole() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    std::fs::write(
        dir.path().join("words_in.R"),
        include_str!("fixtures/words_in.R"),
    )
    .unwrap();
    r_code(
        &rscript,
        dir.path(),
        r#"
source("words_in.R")
short <- c("6-MP", "Placebo")
long <- c("Standard chemotherapy", "Enzalutamide + docetaxel 75 mg/m2", "Pembrolizumab", "Chemotherapy + bevacizumab", "Olaparib",
          "Radiotherapy, then observation", "Best supportive care", "Vehicle", "Lutetium-177 PSMA-617", "Cabazitaxel", "Darolutamide", "Abiraterone")
wrong <- character()
figure <- function(groups, n, size, width, height, one_size = NULL) {
  # Half are followed to the last time on the axis. The curves are of ten.
  end <- if (n > 999) 2000 else 35
  used <- data.frame(time = rep(c(seq(end / 50, end * 0.9, length.out = 5L), rep(end, 5L)), length(groups)),
                     event = rep(1:10 <= 5, length(groups)), group = rep(groups, each = 10L))
  curves <- lapply(split(used, factor(used$group, groups)), function(u) sandhill_survival$curve_of(u$time, u$event))
  risk <- expand.grid(at = pretty(c(0, end), n = 5L), group = groups, stringsAsFactors = FALSE)
  risk$n <- round(n * (1 - risk$at / (2 * end)))
  s <- list(options = list(text_size = size, caption = is.null(one_size)), figure = list(width = width, height = height, one_size = one_size),
            survival = list(groups = groups, without_word = "were still in remission", y_name = "Still in remission"))
  list(drawn = sandhill_survival$figure_curves(curves, used, groups, risk, s), numbers = nrow(risk))
}
look <- function(what, f, width, height, devices = "pdf") for (as in devices) {
  w <- words_in(f$drawn, function() if (as == "pdf") grDevices::pdf(NULL, width = width, height = height) else
    grDevices::png("at.png", width = width * 100, height = height * 100, res = 100, type = "cairo"))
  said <- not_whole(w, width, height)
  # The curves' own axis and its name are not the numbers' doing.
  said <- said[grepl("number|caption", said)]
  if (sum(w$kind == "number" & grepl("^[0-9]+$", w$word)) != f$numbers) said <- c(said, "a number at risk is missing")
  if (length(said)) wrong <<- c(wrong, sprintf("%s, %s: %s", what, as, paste(utils::head(said, 4L), collapse = "; ")))
}
cases <- rbind(
  expand.grid(k = 2, names = "short", n = c(8, 40, 400, 2500), size = c(13, 20), wide = c(5, 3.5), stringsAsFactors = FALSE),
  expand.grid(k = c(1, 3), names = "long", n = c(12, 2500), size = c(13, 20), wide = 5, stringsAsFactors = FALSE),
  expand.grid(k = 2, names = "long", n = 400, size = c(6, 40), wide = c(3.5, 7.2), stringsAsFactors = FALSE),
  expand.grid(k = 12, names = "long", n = 400, size = 13, wide = c(3.5, 5), stringsAsFactors = FALSE))
for (i in seq_len(nrow(cases))) with(cases[i, ], {
  groups <- (if (names == "short") short else long)[seq_len(k)]
  look(sprintf("%d %s names, %g people, %g points, %g in", k, names, n, size, wide), figure(groups, n, size, wide, 0.8 * wide), wide, 0.8 * wide,
       if (i %% 4 == 1) c("pdf", "png") else "pdf")
})
# On a figure page the words keep their size, so the figure has its height:
# two and three columns of 183 mm, two of 89.
for (mm in c(89.5, 58.3, 42.5)) for (groups in list(short, long[1:3])) {
  wide <- mm / 25.4
  f <- figure(groups, 400, 7, wide, 0.8 * wide, one_size = 7)
  look(sprintf("%d groups at 7 points, %g mm", length(groups), mm), f, wide, max(0.8 * wide, attr(f$drawn, "sandhill_least")))
}
if (length(wrong)) stop(paste(wrong, collapse = "\n"))
"#,
    );
}

/// The drawing's two-by-two table (KRAS by response to cetuximab) and a
/// table with an empty box: the request and its script give the same
/// counts and measures; an odds ratio of 0 or one without an end comes
/// back as a number or nothing, never text.
#[test]
fn counts_run_as_a_request_and_as_their_script() {
    use sandhill_proto::{CountIs, CountsSpec};
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    std::fs::create_dir_all(folder.join("tables")).unwrap();
    std::fs::write(
        folder.join("tables/cetuximab.tsv"),
        "\tResponded\tDid not respond\nKRAS wild-type\t11\t5\nKRAS mutant\t2\t12\n",
    )
    .unwrap();
    let mut spec = spec_for(
        "tables/cetuximab.tsv",
        "results/figures/cetuximab-counts.png",
    );
    spec.counts = Some(CountsSpec {
        each_is: Some(CountIs::Person),
        control: Some("KRAS wild-type".into()),
        rows_name: Some("KRAS".into()),
        columns_name: Some("Cetuximab".into()),
        count_word: Some("organoid lines".into()),
        count_word_one: Some("organoid line".into()),
        outcome: Some("responded to cetuximab".into()),
        ..Default::default()
    });
    let r = request_and_script(
        &rscript,
        folder,
        &spec,
        "cetuximab",
        &["counts.tsv", "comparisons.tsv"],
    );
    let c = r.counts.expect("a counts result");
    assert_eq!(c.rows.len(), 4);
    let d = c
        .measures
        .iter()
        .find(|m| m.measure == "difference")
        .unwrap();
    assert_eq!(d.of, "KRAS mutant");
    assert!(
        (d.estimate.unwrap() + 0.5446).abs() < 0.0001 && (d.low.unwrap() + 0.7440).abs() < 0.0001,
        "{d:?}"
    );
    assert!((c.p.unwrap() - 0.003913).abs() < 0.000001);

    // An empty box: the odds ratio is 0 and its interval starts at 0.
    std::fs::write(
        folder.join("tables/cetuximab.tsv"),
        "\tResponded\tDid not respond\nKRAS wild-type\t11\t5\nKRAS mutant\t0\t14\n",
    )
    .unwrap();
    let r = request_and_script(
        &rscript,
        folder,
        &spec,
        "cetuximab",
        &["counts.tsv", "comparisons.tsv"],
    );
    let c = r.counts.unwrap();
    let o = c
        .measures
        .iter()
        .find(|m| m.measure == "odds_ratio")
        .unwrap();
    assert_eq!((o.estimate, o.low), (Some(0.0), Some(0.0)), "{o:?}");
    assert!(o.high.is_some_and(f64::is_finite), "{o:?}");

    // Cells from a few samples are not tested as counts (Q1197).
    spec.counts.as_mut().unwrap().each_is = Some(CountIs::Cells);
    std::fs::write(folder.join("quick.R"), sandhill_daemon::quick::run::SCRIPT).unwrap();
    let code = format!(
        "r <- sandhill_compare$run(list(table = '{}', counts = list(each_is = 'cells')))\nstopifnot(!r$can_test, grepl('Groups side by side', r$why))",
        folder.join("tables/cetuximab.tsv").display()
    );
    r_code(&rscript, folder, &code);
}
