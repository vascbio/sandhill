//! Phase 2 of the statistics engine (`docs/design/stats-graphs-plan.md`):
//! two things varied, the same people again with a value missing (nlme's
//! mixed model, Q1152), and wells inside experiments, run in a real R.
//!
//! The known answers (`tests/fixtures/stats-phase2-answers.json`) were
//! written before the engine; the mixed models are checked against nlme
//! called directly, and wells against averaging them by hand. Skips with a
//! message unless `SANDHILL_TEST_RSCRIPT` names an isolated R with jsonlite
//! and nlme (ggplot2 for the figures).

use crate::common;

use std::path::Path;
use std::process::Command;

use sandhill_proto::{
    CompareAs, CompareFigure, CompareSpec, CompareWith, GroupFigureOptions, GroupResult, Inside,
    OneRowIs, QuickRequest, RepeatIs,
};
use serde_json::Value;

#[track_caller]
fn rscript() -> Option<std::path::PathBuf> {
    common::test_rscript().filter(|r| common::r_has(r, &["jsonlite", "nlme", "ggplot2"]))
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

/// The known answers, written before the engine: R's own warpbreaks (with
/// and without the interplay, Tukey's on tension) and the self-esteem of
/// 10 people at 3 times (the person as a block).
#[test]
fn two_things_varied_and_the_same_people_meet_the_known_answers() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/stats-phase2-answers.json");
    let code = format!(
        r#"
fx <- jsonlite::fromJSON("{fixture}", simplifyVector = FALSE)
near <- function(got, want, tol, what) if (!(abs(got - want) <= tol)) stop(sprintf("%s: %.10g against %.10g", what, got, want))
for (case in fx$cases) {{
  if (!is.null(case$cells)) {{
    # The table as New Table… writes two things varied: the columns'
    # names over each repeat, then the repeats' names.
    cols <- unlist(case$columns); rows <- unlist(case$rows)
    n <- length(case$cells[[1L]])
    head1 <- c(case$row_name, rep(cols, each = n))
    head2 <- c("", rep(paste("Loom", seq_len(n)), times = length(cols)))
    body <- t(vapply(rows, function(r) c(r, unlist(lapply(cols, function(c) format(unlist(case$cells[[paste(r, c, sep = "|")]]))))), character(1L + n * length(cols))))
    writeLines(c(paste(head1, collapse = "\t"), paste(head2, collapse = "\t"), apply(body, 1L, paste, collapse = "\t")), "tw.tsv")
    s <- list(table = "tw.tsv", repeat_is = case$design$repeat_is, inside = case$design$inside, compare = case$design$compare,
              control = case$design$control, rows = rows, groups = cols, row_name = case$row_name, column_name = case$column_name)
    r <- sandhill_compare$run(s)
    for (a in case$anova) {{
      got <- r$anova[r$anova$term == a$term, ]
      near(got$statistic, a$F, a$tol_F, paste(case$id, a$term, "F"))
      near(got$p, a$p, a$tol_p, paste(case$id, a$term, "p"))
      stopifnot(got$df1 == a$df1, got$df2 == a$df2)
    }}
    tol <- case$tolerance
    for (a in case$answers) {{
      got <- r$comparisons[r$comparisons$comparison == a$comparison, ]
      stopifnot(nrow(got) == 1L)
      near(got$estimate, a$estimate, tol$estimate, paste(case$id, a$comparison, "estimate"))
      near(got$ci_low, a$ci_low, tol$ci, paste(case$id, a$comparison, "low"))
      near(got$ci_high, a$ci_high, tol$ci, paste(case$id, a$comparison, "high"))
      near(got$p_adjusted, a$p_adjusted, tol$p, paste(case$id, a$comparison, "p"))
    }}
  }} else {{
    rows <- case$rows
    writeLines(c(paste(c("", unlist(case$groups)), collapse = "\t"), vapply(rows, function(r) paste(unlist(r), collapse = "\t"), "")), "se.tsv")
    r <- sandhill_compare$run(list(table = "se.tsv", row_names = TRUE, one_row_is = case$design$one_row_is, compare = case$design$compare,
                                   control = case$design$control, groups = unlist(case$groups)))
    o <- sandhill_stats$compare_groups(list(value = unlist(lapply(rows, function(r) unlist(r[-1L]))),
                                            group = rep(unlist(case$groups), times = length(rows)),
                                            block = rep(vapply(rows, function(r) r[[1L]], ""), each = length(case$groups))),
                                       list(groups = unlist(case$groups), one_row_is = "experiment", compare = "control"))$overall
    near(o$statistic, case$overall$F, case$overall$tol_F, "self-esteem F")
    near(o$p, case$overall$p, case$overall$tol_p, "self-esteem p")
    stopifnot(o$df1 == case$overall$df1, o$df2 == case$overall$df2, r$can_test)
  }}
}}
"#,
        fixture = fixture.display()
    );
    r_code(&rscript, dir.path(), &code);
}

/// A matched table with a gap (Q1152): with nlme in R the mixed model
/// keeps every value and its numbers are nlme's own; wells are averaged
/// into their experiment, and the mixed model asked for groups each
/// experiment's culture inside its experiment. Of several measures the
/// Methods say it for the ones it was used on, whichever they are, and an
/// experiment named twice in a group counts once.
#[test]
fn a_gap_takes_the_mixed_model_and_wells_are_averaged_first() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    r_code(
        &rscript,
        dir.path(),
        r#"
crp <- data.frame(person = c(rep(1:3, each = 3), 4, 4, rep(5:6, each = 3)),
                  day = c(rep(c("Before", "Day 2", "Day 7"), 3), "Before", "Day 2", rep(c("Before", "Day 2", "Day 7"), 2)),
                  v = c(1.9, 97.2, 20.4, 3.5, 92.9, 15.8, 3.8, 80.6, 17.7, 6.7, 308.2, 0.8, 38.7, 6.1, 4.8, 141.5, 22.7))
r <- sandhill_stats$compare_groups(list(value = crp$v, group = crp$day, block = paste("Person", crp$person)),
                                   list(groups = c("Before", "Day 2", "Day 7"), one_row_is = "experiment", compare = "control",
                                        compare_as = "ratios"))
stopifnot(identical(r$mixed, "block"), isTRUE(r$gap_mixed), !nrow(r$left_out_blocks), any(r$checks$kind == "gap_mixed"))
fit <- nlme::lme(log2(v) ~ factor(day), random = ~ 1 | person, data = crp, method = "REML")
a <- nlme::anova.lme(fit)
stopifnot(abs(r$overall$statistic - a[2, "F-value"]) < 1e-8, r$overall$df2 == a[2, "denDF"])
stopifnot(max(abs(log2(r$comparisons$estimate) - nlme::fixef(fit)[2:3])) < 1e-8)
# Asked for the ANOVA instead, the gap leaves Person 4 out, as Q1102 said.
q <- sandhill_stats$compare_groups(list(value = crp$v, group = crp$day, block = paste("Person", crp$person)),
                                   list(groups = c("Before", "Day 2", "Day 7"), one_row_is = "experiment", compare = "control",
                                        compare_as = "ratios", test = "anova"))
stopifnot(identical(q$left_out_blocks$block, "Person 4"), q$overall$df2 == 8)

# Wells: 3 in each group of each of 3 experiments.
set.seed(4)
w <- expand.grid(well = 1:3, group = c("Vehicle", "R1881", "R1881 + Enza"), exp = paste("Exp", 1:3), stringsAsFactors = FALSE)
w$v <- c(8, 96, 21)[match(w$group, c("Vehicle", "R1881", "R1881 + Enza"))] * exp(rnorm(nrow(w), 0, 0.1)) *
  c(1, 1.4, 0.7)[match(w$exp, paste("Exp", 1:3))]
r <- sandhill_stats$compare_groups(list(value = w$v, group = w$group, block = w$exp),
                                   list(groups = c("Vehicle", "R1881", "R1881 + Enza"), one_row_is = "well", compare = "control",
                                        compare_as = "ratios"))
m <- aggregate(v ~ group + exp, data = w, FUN = mean)
by_hand <- sandhill_stats$compare_groups(list(value = m$v, group = m$group, block = m$exp),
                                         list(groups = c("Vehicle", "R1881", "R1881 + Enza"), one_row_is = "experiment",
                                              compare = "control", compare_as = "ratios"))
stopifnot(max(abs(r$comparisons$p_adjusted - by_hand$comparisons$p_adjusted)) < 1e-12, r$overall$df2 == 4)
n <- sandhill_stats$compare_groups(list(value = w$v, group = w$group, block = w$exp),
                                   list(groups = c("Vehicle", "R1881", "R1881 + Enza"), one_row_is = "well", compare = "control",
                                        compare_as = "ratios", test = "mixed"))
w$cell <- paste(w$exp, w$group)
fit <- nlme::lme(log2(v) ~ factor(group, levels = c("Vehicle", "R1881", "R1881 + Enza")), random = list(exp = ~1, cell = ~1),
                 data = w, method = "REML")
stopifnot(identical(n$mixed, "nested"), n$overall$df2 == nlme::anova.lme(fit)[2, "denDF"],
          max(abs(log2(n$comparisons$estimate) - nlme::fixef(fit)[2:3])) < 1e-6)

# Several measures: what is said of each, against what was done with it when
# it is compared alone.
groups <- c("Vehicle", "R1881", "R1881 + Enza")
measures <- c("KLK3", "TMPRSS2", "FKBP5")
full <- expand.grid(Group = groups, Experiment = paste("Exp", 1:4), stringsAsFactors = FALSE)
for (m in measures) full[[m]] <- round(c(8, 96, 21)[match(full$Group, groups)] * exp(rnorm(12, 0, 0.3)), 1)
wrong <- character()
and <- function(x) if (length(x) < 2L) x else paste(paste(x[-length(x)], collapse = ", "), "and", x[length(x)])
case <- function(what, gaps, test = NULL, repeated = FALSE) {
  d <- full
  for (m in gaps) d[d$Experiment == "Exp 3" & d$Group == "R1881", m] <- NA
  if (repeated) d$Experiment <- sub("Exp 4", "Exp 3", d$Experiment)
  utils::write.table(d, "measures.tsv", sep = "\t", na = "", row.names = FALSE, quote = FALSE)
  r <- sandhill_compare$run(list(table = "measures.tsv", one_row_is = "experiment", block_column = "Experiment", group_column = "Group",
                                 measures = as.list(measures), groups = as.list(groups), control = "Vehicle", compare = "control",
                                 compare_as = "ratios", test = test))
  add <- function(...) wrong <<- c(wrong, paste0(what, ": ", ..., "\n  ", r$test, "\n  ", r$methods))
  says <- function(words, there = TRUE) if (grepl(words, r$methods, fixed = TRUE) != there) add(if (there) "lacks " else "has ", words)
  # An experiment twice in a group: its wells are averaged first (Q1849).
  counts <- if (repeated) aggregate(d[measures], d[c("Group", "Experiment")], mean) else d
  alone <- lapply(measures, function(m) sandhill_stats$compare_groups(list(value = counts[[m]], group = counts$Group, block = counts$Experiment),
    list(groups = groups, one_row_is = "experiment", compare = "control", compare_as = "ratios", test = test)))
  names(alone) <- measures
  for (m in measures) if (!isTRUE(all.equal(r$comparisons$p_adjusted[r$comparisons$measure == m], alone[[m]]$comparisons$p_adjusted))) add(m, "'s p")
  mixed <- measures[vapply(alone, function(a) nzchar(a$mixed), NA)]
  block <- setdiff(measures, mixed)
  how <- if (is.null(test)) c("a mixed model with each experiment's own level, then Dunnett's test", "ANOVA with the experiment as a block, then Dunnett's test") else
    rep("Friedman's test, then the rank sums within each experiment with Holm's adjustment", 2L)
  if (repeated) how[2L] <- paste("the wells averaged, then", how[2L])
  if (any(r$checks$kind == "averaged") != repeated) add("the check on what is averaged")
  both <- length(mixed) && length(block)
  if (length(mixed)) says(paste0(if (both) and(mixed) else "with Vehicle", " by ", how[1L]))
  if (length(block)) says(paste0(if (both) and(block) else "with Vehicle", " by ", how[2L]))
  test_line <- if (both) sprintf(c("%s: %s"), c(and(mixed), and(block)), how) else paste("For each measure,", how[if (length(mixed)) 1L else 2L])
  for (t in test_line) if (!grepl(t, r$test, fixed = TRUE)) add("the test's line lacks ", t)
  says("fitted by REML with nlme", length(mixed) > 0L)
  says(paste("nlme", utils::packageDescription("nlme")$Version), length(mixed) > 0L)
  if (("nlme" %in% names(r$versions)) != (length(mixed) > 0L)) add("the versions are ", and(names(r$versions)))
  says("was compared alike", !both)
  for (m in gaps) says(if (length(mixed)) paste0(m, ": Exp 3 has no value for R1881") else sprintf("Exp 3 (%s) was left out of the test", m))
  n <- if (repeated) 3L else 4L
  whole <- setdiff(measures, gaps)
  each <- if (repeated) "12 wells in all, each experiment's wells averaged" else "each with every group"
  if (length(whole)) says(sprintf("%s %s measured in %d independent experiments, %s", and(whole),
                                  if (length(whole) > 1L) "were" else "was", n, each))
  if (length(gaps)) {
    counted <- sprintf("%s %s measured in %d independent experiments", and(gaps), if (length(gaps) > 1L) "were" else "was", n)
    says(counted)
    says(paste0(counted, ", each with every group"), FALSE)
  }
}
case("no gap", character())
case("a gap in the first", "KLK3")
case("a gap in another", "TMPRSS2")
case("a gap in two", c("KLK3", "FKBP5"))
case("a gap in all", measures)
case("a rank test and a gap", "TMPRSS2", "friedman")
case("one experiment's name twice", character(), repeated = TRUE)

# The adjustment that one measure's words name, against what was done with
# each p: none with one chosen pair, a Guide's Tukey's for every pair.
one <- full[c("Experiment", "Group", "KLK3")]
wide <- stats::reshape(one, idvar = "Experiment", timevar = "Group", direction = "wide")
names(wide) <- c("", groups)
utils::write.table(wide, "one.tsv", sep = "\t", row.names = FALSE, quote = FALSE)
pairs <- list(groups[1:2], groups[2:3])
compared <- function(...) sandhill_compare$run(list(table = "one.tsv", row_names = TRUE, groups = as.list(groups), one_row_is = "experiment", ...))
block <- "ANOVA with the experiment as a block, then "
ranks <- "Friedman's test, then the rank sums within each experiment"
tukey <- compared(compare = "every pair")$comparisons$p_adjusted
for (q in list(
  list("two pairs", compared(compare = "pairs", pairs = pairs), paste0(block, "the chosen pairs with Holm's adjustment"), function(p) p.adjust(p, "holm")),
  list("one pair", compared(compare = "pairs", pairs = pairs[1L]), paste0(block, "the chosen pair"), identity),
  list("two pairs, Bonferroni's", compared(compare = "pairs", pairs = pairs, correction = "bonferroni"),
       paste0(block, "the chosen pairs with Bonferroni's adjustment"), function(p) p.adjust(p, "bonferroni")),
  list("two pairs, Tukey's", compared(compare = "pairs", pairs = pairs, correction = "tukey"), paste0(block, "Tukey's test of the chosen pairs"), function(p) tukey[c(1L, 3L)]),
  list("one pair, Tukey's", compared(compare = "pairs", pairs = pairs[1L], correction = "tukey"), paste0(block, "Tukey's test of the chosen pair"), function(p) tukey[1L]),
  list("ranks", compared(compare = "control", control = "Vehicle", test = "friedman"), paste(ranks, "with Holm's adjustment"), function(p) p.adjust(p, "holm")),
  list("one pair's ranks", compared(compare = "pairs", pairs = pairs[1L], test = "friedman"), ranks, identity))) {
  r <- q[[2L]]
  if (!identical(r$test, q[[3L]]) || !grepl(paste0(q[[3L]], " (two-sided)."), r$methods, fixed = TRUE)) wrong <- c(wrong, paste0(q[[1L]], ": ", r$test, "\n  ", r$methods))
  if (!isTRUE(all.equal(r$comparisons$p_adjusted, q[[4L]](r$comparisons$p)))) wrong <- c(wrong, paste0(q[[1L]], ": another adjustment"))
}
# A gap in a table of one measure: the test's line and the Methods name the
# model that ran, also when it was picked, after averaged wells, and alone
# where two groups leave nothing for a test or an adjustment after it.
model <- "a mixed model with each experiment's own level"
gap <- wide
gap[3L, 3L] <- NA
for (q in list(
  list("three groups", gap, "experiment", NULL, paste0(model, ", then Dunnett's test"), "dunnett"),
  list("picked", gap, "experiment", "mixed", paste0(model, ", then Dunnett's test"), "dunnett"),
  list("two groups", gap[1:3], "experiment", NULL, model, ""),
  list("wells", rbind(gap, gap), "well", NULL, paste0("the wells averaged, then ", model, ", then Dunnett's test"), "dunnett"))) {
  utils::write.table(q[[2L]], "gap.tsv", sep = "\t", na = "", row.names = FALSE, quote = FALSE)
  r <- sandhill_compare$run(list(table = "gap.tsv", row_names = TRUE, groups = as.list(names(q[[2L]])[-1L]), one_row_is = q[[3L]], test = q[[4L]]))
  if (!identical(r$test, q[[5L]]) || !grepl(paste0(" by ", q[[5L]], " (two-sided"), r$methods, fixed = TRUE) ||
      !grepl("Exp 3 has no value for R1881; the mixed model used every other value.", r$methods, fixed = TRUE) ||
      grepl("each with every group", r$methods, fixed = TRUE) || !any(r$checks$kind == "gap_mixed") || !all(r$comparisons$correction == q[[6L]]))
    wrong <- c(wrong, paste0("a gap, ", q[[1L]], ": ", r$test, "\n  ", r$methods))
  if (!nzchar(q[[6L]]) && !isTRUE(all.equal(r$comparisons$p_adjusted, r$comparisons$p))) wrong <- c(wrong, "two groups: an adjusted p")
}
full$Experiment <- sub("Exp [34]", "", full$Experiment)
unnamed <- tryCatch({ case("no names", character()); "ran" }, error = conditionMessage)
if (!grepl("KLK3, Vehicle: two values have no name. Name the experiment each is from.", unnamed, fixed = TRUE)) wrong <- c(wrong, paste("no names:", unnamed))
if (length(wrong)) stop(paste(wrong, collapse = "\n"))
"#,
    );
}

/// A sample typed twice counted as two, and the p-value came out smaller without a
/// word (Juanjose, 2026-12-30). Now the page says which samples, experiments,
/// people or rows read the same, in every kind of table that counts each, and no
/// number changes. Those that agree by chance have no such warning, nor
/// repeats that are averaged first. Then any groups.
#[test]
fn samples_typed_more_than_once_are_told() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let cases = std::env::var("PROPTEST_CASES").unwrap_or_else(|_| "256".into());
    let code = format!("cases <- {cases}L\n")
        + r#"
run <- function(...) suppressWarnings(sandhill_compare$run(list(...)))
tab <- function(d) { write.table(d, "t.tsv", sep = "\t", row.names = FALSE, quote = FALSE, na = ""); "t.tsv" }
# `who`: what is said of them, up to "typed more than once"; none for no warning.
told <- function(name, r, who = NULL, one = "sample", so = "the p-value can come out too small") {
  want <- if (!is.null(who)) paste0(who, ", as when one ", one, " is typed more than once. Each counts as a separate ", one, ", so ", so,
                                    ". If they are copies, type each ", one, " once", if (one == "sample") ": a sample measured again is still one sample", ".")
  of <- r$checks[r$checks$kind == "copies", ]
  if (!isTRUE(r$can_test) || !identical(as.character(of$text), as.character(want)) || any(of$level != "warn")) stop(name, ": ", paste(c(r$why, of$text), collapse = " | "))
  invisible(r)
}
many <- "the p-values can come out too small"
same <- " read exactly the same"

# Groups side by side. Rows typed again, with their names or without.
w <- data.frame(WT = c(1.21, 1.34, 1.08), KO = c(2.35, 1.87, 2.12), Res = c(1.45, 1.61, 1.33)); g <- names(w)
two <- g[1:2]
wide <- function(d, ..., names = FALSE) run(table = tab(d), row_names = names, groups = setdiff(base::names(d), "Name"), ...)
named <- function(d, by) cbind(Name = by, d)
told("three real ones", wide(w))
twice <- told("all of them", wide(rbind(w, w)), paste0("Rows 1 and 4, 2 and 5, and 3 and 6", same, " in every group"), so = many)
stopifnot(identical(twice$comparisons$p, sandhill_stats$compare_groups(list(value = unlist(rbind(w, w)), group = rep(g, each = 6)), list(groups = g))$comparisons$p))
told("all three times", wide(rbind(w, w, w)[two]), paste0("Rows 1, 4 and 7; 2, 5 and 8; and 3, 6 and 9", same, " in both groups"))
told("many", wide(rbind(w, w + .11, w, w + .11)), paste0("Rows 1 and 7, 2 and 8, 3 and 9, 4 and 10, and 2 more such sets", same, " in every group"), so = many)
told("one, by its names", wide(named(rbind(w, w[2, ]), c("D1", "D2", "D3", "D9")), names = TRUE), paste0("D2 and D9", same, " in every group"), so = many)
told("pasted with their names", wide(named(rbind(w, w), rep(paste0("D", 1:3), 2)), names = TRUE), paste0("Rows 1 and 4, 2 and 5, and 3 and 6", same, " in every group"), so = many)
told("no test", wide(rbind(w, w), compare = "describe"), paste0("Rows 1 and 4, 2 and 5, and 3 and 6", same, " in every group"), so = "there seem to be more of them than there are")
told("one group", wide(data.frame(WT = c(1.213, 1.342, 1.081, 1.213, 1.342, 1.081), KO = c(2.351, 1.872, 2.124, 2.011, 1.954, 2.233))), paste0("In WT, rows 1 and 4, 2 and 5, and 3 and 6", same))
light <- data.frame(WT = c(121345, 134211, 118233, 121345), KO = c(235411, 187345, 212988, 200114))
told("one long whole number", wide(light), paste0("In WT, rows 1 and 4", same))
told("the same, one off", wide(replace(light, 1, c(121345, 134211, 118233, 121346))))
# By chance: one value, coarse steps, and those that a change of unit or a control hides.
told("one value", wide(data.frame(WT = c(1.21, 1.34, 1.08, 1.21), KO = c(2.35, 1.87, 2.12, 1.99))))
told("to 0.5", wide(round(2 * rbind(w, w)[two]) / 2))
told("creatinine in umol/L", wide(data.frame(A = c(71.60, 72.49, 81.33, 71.60, 72.49), B = c(56.58, 51.27, 56.58, 60.11, 51.27))))
told("colonies by their control", wide(data.frame(A = signif(c(12, 14, 12, 11, 14, 11) / 13, 4), B = signif(c(21, 25, 21, 25, 19, 19) / 13, 4))))
told("colonies by 7", wide(data.frame(A = c(2.571, 2, 2), B = c(1.143, 1.286, 1.286))))
told("written to their tens", wide(data.frame(A = c(71, 72, 62, 60, 59, 65), B = c(110, 110, 99, 110, 110, 160))))
lod <- data.frame(Arm = rep(two, each = 4), IL6 = c(.5, .5, .5, .71, 3.12, 4.55, 2.98, 3.76), TNF = c(1.2, 1.2, 1.2, 1.2, 8.13, 7.42, 9.91, 6.87), IL10 = c(.3, .3, .3, .3, .3, .45, .51, .39))
told("below the detection limit", run(table = tab(lod), group_column = "Arm", measures = c("IL6", "TNF", "IL10"), groups = two))
arm <- function(IL6, TNF) run(table = tab(data.frame(Arm = rep(two, each = length(IL6) / 2), IL6, TNF)), group_column = "Arm", measures = c("IL6", "TNF"), groups = two)
told("two values to three digits", arm(c(8.401, 6.18, 7.526, 8.401, 9.112, 10.34, 11.27, 9.871), c(8.547, 7.223, 8.644, 8.547, 7.918, 9.013, 10.22, 6.904)))
told("values that other samples have too", arm(c(20.13, 12.4, 12.4, 20.13, 16.55, 12.4, 18.38, 12.4), c(10.78, 12.4, 12.4, 10.78, 7.12, 21.32, 12.22, 7.12)))
told("measures that go together", arm(c(10, 10, 10, 21, 12, 14, 13, 19, 14, 8), c(10, 10, 10, 22, 12, 14, 13, 19, 15, 9)))
# Repeats that are averaged first can't count twice; an experiment under a name of its own can.
told("one experiment again", wide(named(rbind(w, w[1, ]), paste("Exp", 1:4)), names = TRUE, one_row_is = "experiment"), paste0("Exp 1 and Exp 4", same, " in every group"), "experiment", many)
told("each divided by its control", wide(named(data.frame(WT = 1, KO = c(1.94, 1.4, 1.96, 1.94), Res = c(1.2, 1.2, 1.23, 1.2)), paste("Exp", 1:4)), names = TRUE, one_row_is = "experiment"))
wells <- data.frame(WT = c(1.21, 1.25, 1.34, 1.31, 1.08, 1.11, 1.25, 1.21), KO = c(2.35, 2.41, 1.87, 1.92, 2.12, 2.05, 2.41, 2.35))
told("wells in another order", wide(named(wells, rep(paste("Exp", 1:4), each = 2)), names = TRUE, one_row_is = "well"), paste0("Exp 1 and Exp 4", same, " in both groups"), "experiment")
told("wells of one experiment", wide(named(wells[c(1, 1, 3, 3, 5, 5), ], rep(paste("Exp", 1:3), each = 2)), names = TRUE, one_row_is = "well"))
quiet <- function(r) stopifnot(is.data.frame(r$checks), !any(r$checks$kind == "copies"))
quiet(wide(rbind(w, w), one_row_is = "repeat"))
quiet(wide(data.frame(WT = c(4.69, 4.69, 4.8), KO = "", Res = c(5.1, 5.3, 5.2))))
# Several measures, each row a sample.
long <- data.frame(ID = paste0("P", 1:10), Arm = rep(two, each = 5), IL6 = c(12.1, 14.5, 11.2, 12.1, 13.3, 22.4, 25.1, 19.8, 24.2, 22.4), TNF = c(101.2, 98.4, 120.1, 101.2, 111, 155, 160.4, 149.2, 151.1, 155))
several <- function(d, ...) run(table = tab(d), group_column = "Arm", measures = c("IL6", "TNF"), groups = two, ...)
told("two measures", several(long), paste0("In WT, rows 1 and 4; in KO, rows 6 and 10", same, " in every measure"), so = many)
told("two measures, by name", several(long, block_column = "ID"), paste0("In WT, P1 and P4; in KO, P6 and P10", same, " in every measure"), so = many)
told("alike in one of the two", several(replace(long, "TNF", long$TNF + 1:10 / 10)))
told("one is empty", run(table = tab(data.frame(Arm = rep(g, each = 2), IL6 = c(4.69, 4.69, "", "", 5.1, 5.3))), group_column = "Arm", measures = "IL6", groups = c("WT", "Res")))
# Two things varied: a sample is a column.
m <- rbind(c(10.12, 9.87, 11.4), c(12.9, 13.31, 11.95), c(15.02, 14.4, 16.13))
grid <- function(b, reps = seq_len(ncol(b)), repeat_is = "sample") {
  force(reps); b <- cbind(b, b + 4.1)
  writeLines(c(paste(c("", rep(two, each = ncol(b) / 2)), collapse = "\t"), paste(c("", rep(reps, 2)), collapse = "\t"), paste(c("0 h", "6 h", "24 h"), apply(b, 1L, paste, collapse = "\t"), sep = "\t")), "t.tsv")
  run(table = "t.tsv", repeat_is = repeat_is, row_name = "Time", column_name = "Cells") }
told("three samples a place", grid(m))
again <- paste0("In WT and KO, samples 1 and 4", same, " in every row")
told("a sample again", grid(cbind(m, m[, 1])), again, so = many)
told("with its name", grid(cbind(m, m[, 1]), c(1:3, 1)), again, so = many)
told("without names", grid(cbind(m, m[, 1]), rep("", 4)), again, so = many)
told("a subject again", grid(cbind(m, m[, 1]), paste0("S", 1:4), "subject"), paste0("In WT and KO, S1 and S4", same, " in every row"), "subject", many)
told("an experiment again", grid(cbind(m, m[, 1]), paste0("E", 1:4), "experiment"), paste0("E1 and E4", same, " in every place"), "experiment", many)
told("an experiment under its own name", grid(cbind(m, m[, 1]), paste0("E", c(1:3, 1)), "experiment"))
quiet(grid(cbind(m, m[, 1]), 1:4, "repeat"))
# A line, and people followed until an event.
xy <- data.frame(ID = paste0("P", 1:6), AR = c(12.1, 15.3, 18.8, 22.4, 25.9, 31.2), PSA = c(3.41, 4.02, 4.95, 5.17, 6.6, 7.2))
line <- function(d) run(table = tab(d), values_name = "PSA", xy = list(kind = "line", x_column = 1L, names_column = 0L, x_name = "AR", row_word = "patient", rows_word = "patients", series = list(list(name = "PSA", columns = 2L, reps = "PSA"))))
told("a line", line(xy))
told("three patients again", line(rbind(xy, transform(xy[1:3, ], ID = paste0("P", 7:9)))), paste0("P1 and P7, P2 and P8, and P3 and P9", same, " in AR and PSA"), "patient", "the p-value can come out too small and the interval too narrow")
told("doses done twice", line(transform(rbind(xy, xy), ID = paste0("P", 1:12), AR = rep(c(5, 10, 20), 4), PSA = round(c(PSA[1:6], PSA[7:12] + .1), 1))))
if (requireNamespace("survival", quietly = TRUE)) {
  days <- data.frame(Days = c(306, 455, 1010, 210, 567, 613, 707, 61, 88, 301, 81, 624), Dead = c(1, 1, 0, 1, 1, 1, 1, 1, 1, 1, 0, 1), Arm = rep(c("1", "2"), c(4, 8)))
  followed <- function(d, by = 2L) run(table = tab(d), survival = list(time_column = 0L, event_column = 1L, group_column = by, event_value = "1", person_word = "patient", people_word = "patients"))
  told("patients", followed(days))
  told("four patients again", followed(rbind(days, days[1:4, ])), paste0("In Group 1, rows 1 and 13, 2 and 14, 3 and 15, and 4 and 16", same, " in time and event"), "patient")
  told("one curve", followed(rbind(days, days), NULL), paste0("Rows 1 and 13, 2 and 14, 3 and 15, 4 and 16, and 8 more such sets", same, " in time and event"), "patient", "there seem to be more of them than there are")
  told("the same days, not the same end", followed(rbind(days, transform(days[1:4, ], Dead = 1 - Dead))))
  told("looked at every 50 days", followed(transform(rbind(days, days), Days = 50 * ceiling(Days / 50))[1:14, ]))
}

# Any groups: what is named reads the same to the last digit; a whole table typed
# again is told where the steps are fine; and samples of their own hardly ever are,
# in whatever steps, also behind a control.
seen <- c(real = 0, falsely = 0, typed = 0, found = 0)
for (i in seq_len(cases)) {
  set.seed(i)
  k <- sample(2:4, 1L); n <- sample(2:8, 1L); fine <- i %% 2 == 0
  v <- matrix(10^runif(1, -1, 3) * exp(rnorm(n * k, rep(rnorm(k, 0, .4), each = n), runif(1, .05, .3))), n, k)
  v <- signif(v, if (fine) 5L else sample(2:3, 1L))
  if (i %% 3 == 0) v <- signif(v / switch(sample(3L, 1L), v[, 1L], mean(v[, 1L]), 0.0884), sample(3:6, 1L))
  copies <- i %% 4 < 2
  if (copies) v <- rbind(v, v)
  rownames(v) <- seq_len(nrow(v)); names <- c("A", "B", "C", "D")[seq_len(k)]
  whole <- sandhill_compare$typed_again(list(v), below = 0.0005)
  each <- sandhill_compare$typed_again(lapply(stats::setNames(seq_len(k), names), function(j) v[, j, drop = FALSE]), below = 0.0005)
  for (set in unlist(whole, recursive = FALSE)) stopifnot(length(set) > 1L, NROW(unique(v[set, ])) == 1L)
  for (one in names(each)) for (set in each[[one]]) stopifnot(length(set) > 1L, length(unique(v[set, match(one, names)])) == 1L)
  said <- length(whole) || length(each)
  if (copies && fine && i %% 3 && n > 2L && !said) stop(sprintf("case %d: a table typed twice isn't told: %s", i, toString(v)))
  seen <- seen + c(!copies, !copies && said, copies, copies && said)
}
if (seen[["falsely"]] > 2 + seen[["real"]] / 500) stop("told falsely: ", paste(names(seen), seen, collapse = ", "))
cat(paste(names(seen), seen, collapse = ", "), "\n")
"#;
    r_code(&rscript, dir.path(), &code);
}

/// What R can't work out (Juanjose, 2026-12-27) is said in plain words:
/// what happened, that nothing was calculated or put in its place, and what
/// one can do, with R's own words beside them, the same as R gives when it
/// is asked directly. In every kind of table, once each.
#[test]
fn what_r_cannot_work_out_is_said_and_no_other_test_takes_its_place() {
    let Some(rscript) = rscript().filter(|r| common::r_has(r, &["survival"])) else {
        return;
    };
    let dir = common::tempdir().unwrap();
    r_code(
        &rscript,
        dir.path(),
        r#"
wrong <- character()
tab <- function(lines) { writeLines(lines, "t.tsv"); "t.tsv" }
none <- "No p-value or interval was calculated, and no other test was used instead."
decimals <- "Look whether some values were copied or worked out from others, and enter them as they were measured, with all their decimals."
flat <- function(what, same) paste(what, paste0(same, ", so there is no scatter to hold a difference against."), none, decimals)
r_says <- function(x) tryCatch({ x; "nothing" }, error = conditionMessage)
# `r_own`: R's words when it is asked without Sandhill.
case <- function(what, r, why, r_own) {
  if (!identical(r$can_test, FALSE) || !identical(r$why, why)) wrong <<- c(wrong, paste0(what, ":\n  ", r$why, r$sentence, "\n  ", why))
  if (!(if (startsWith(r_own, "^")) grepl(r_own, r$r_words) else identical(r$r_words, r_own))) wrong <<- c(wrong, paste0(what, ", R's words: ", r$r_words, " | ", r_own))
  if (NROW(r$comparisons) || nzchar(r$methods) || length(r$figures)) wrong <<- c(wrong, paste0(what, ": something else is given"))
}
groups <- function(lines, ...) sandhill_compare$run(list(table = tab(lines), row_names = TRUE, ...))

# Every experiment moves by the same amount: the mixed model stops, or ends
# with p < 0.0001 made of rounding, by the last digit.
additive <- "Every experiment changes in exactly the same way"
# R's own words of a fit without scatter: how little it left, or its warning.
perfect <- function(model, df) sprintf("^lm\\(value ~ %s\\): Residual standard error: [0-9.e-]+ on %d degrees of freedom(; essentially perfect fit: summary may be unreliable)?$", gsub("+", "\\+", model, fixed = TRUE), df)
for (gap in list(c("\tA\tB\tC", "Exp 1\t5\t6\t7", "Exp 2\t6\t\t8", "Exp 3\t7\t8\t9"),
                 c("\tA\tB\tC", "Exp 1\t10.1\t10.4\t12", "Exp 2\t7.3\t\t9.2", "Exp 3\t8.9\t9.2\t10.8")))
  case("a gap", groups(gap, one_row_is = "experiment", compare = "every pair"),
       flat("The mixed model can't be worked out for these values.", additive), perfect("group + block", 3L))
two <- c("\tVehicle\tVehicle\tVehicle\tDrug\tDrug\tDrug", "\t1\t2\t3\t1\t2\t3")
subjects <- c(two, "WT\t1\t2\t3\t2\t3\t4", "KO\t3\t4\t5\t4\t5\t6")
case("two things, a subject", groups(subjects, repeat_is = "subject"),
     flat("The mixed model can't be worked out for these values.", "Every subject changes in exactly the same way"), perfect("subject + cell", 4L))

# A model that R itself stops looking for, here after one step: what one can
# do depends on the table.
gap <- c("\tA\tB\tC", "Exp 1\t5\t6\t7", "Exp 2\t6\t\t8.4", "Exp 3\t7\t8.4\t9.1", "Exp 4\t5.2\t6.9\t7.1")
wells <- c("Group\tExperiment\tV", paste(rep(c("A", "B", "C"), each = 6), rep(paste("Exp", 1:3), each = 2), c(5, 5.3, 6, 6.4, 7, 6.6, 6, 6.5, 7.2, 7, 8.4, 8.1, 7, 7.7, 8.4, 8, 9.1, 9.5), sep = "\t"))
nested <- function() { writeLines(wells, "w.tsv"); sandhill_compare$run(list(table = "w.tsv", one_row_is = "well", block_column = "Experiment", group_column = "Group",
  measures = list("V"), groups = list("A", "B", "C"), compare = "every pair", test = "mixed")) }
subjects <- c(two, "WT\t1\t2\t3\t2.2\t3.1\t4.5", "KO\t3\t4.4\t5\t4\t5.6\t6")
fits <- list(groups(gap, one_row_is = "experiment", compare = "every pair"), nested(), groups(subjects, repeat_is = "subject"))
for (r in fits) if (!isTRUE(r$can_test) || !is.null(r$r_words)) wrong <- c(wrong, paste("a model with an answer:", r$why))
control <- nlme::lmeControl
utils::assignInNamespace("lmeControl", function(...) control(msMaxIter = 1, msMaxEval = 1), "nlme")
stopped <- function(own, next_step) paste("The mixed model could not be fitted to these values.", sprintf("R found no answer for how much the %s differ from each other.", own), none, next_step)
d <- data.frame(v = c(5, 6, 7, 6, 8.4, 7, 8.4, 9.1, 5.2, 6.9, 7.1), g = factor(c("A", "B", "C", "A", "C", "A", "B", "C", "A", "B", "C")), e = factor(c(1, 1, 1, 2, 2, 3, 3, 3, 4, 4, 4)))
own <- gsub("\\s*\n\\s*", " ", r_says(nlme::lme(v ~ g, random = ~ 1 | e, data = d, method = "REML")))
stopifnot(startsWith(own, "nlminb problem"))
case("a gap, stopped", groups(gap, one_row_is = "experiment", compare = "every pair"), stopped("experiments",
     "Type the missing value if it exists, or leave out the rest of Exp 2: the experiments that have every group are then compared without this model."), own)
case("wells, stopped", nested(), stopped("experiments and their cultures", "The suggested test in Change… averages each experiment's wells first, and needs no such model."), own)
case("a subject, stopped", groups(subjects, repeat_is = "subject"), stopped("subjects",
     "Look for a value typed in the wrong row or twice; with more subjects the model may find its answer."), own)
utils::assignInNamespace("lmeControl", control, "nlme")

# Tests that need scatter.
case("Welch's", groups(c("\tA\tB", "\t5\t6", "\t5\t6", "\t5\t6")),
     flat("Welch's t-test can't be worked out for these values.", "The values of each group are all the same"), r_says(t.test(c(5, 5, 5), c(6, 6, 6))))
case("paired", groups(c("\tA\tB", "Exp 1\t5\t6", "Exp 2\t6\t7", "Exp 3\t7\t8"), one_row_is = "experiment"),
     flat("The paired t-test can't be worked out for these values.", additive), r_says(t.test(c(1, 1, 1))))
case("ANOVA", groups(c("\tA\tB\tC", "\t5\t6\t7", "\t5\t6\t7", "\t5\t6\t7")),
     flat("The ANOVA can't be worked out for these values.", "The values of each group are all the same"), perfect("group", 6L))
case("ranks", groups(c("\tA\tB\tC", "\t5\t5\t5", "\t5\t5\t5", "\t5\t5\t5"), test = "kruskal"),
     flat("The Kruskal-Wallis test can't be worked out for these values.", "Every value is the same"), "p-value = NaN")
case("a number", groups(c("\tA", "\t5", "\t5", "\t5"), compare = "number", number = 1),
     flat("The one-sample t-test can't be worked out for these values.", "Every value is the same"), r_says(t.test(c(5, 5, 5), mu = 1)))
case("two things", groups(c(two, "WT\t1\t1\t1\t2\t2\t2", "KO\t3\t3\t3\t4\t4\t4"), repeat_is = "sample"),
     flat("The two-way ANOVA can't be worked out for these values.", "The values of each place are all the same"), perfect("cell", 8L))
# One flat group of two still has an answer.
r <- groups(c("\tA\tB", "\t5\t6", "\t5\t7", "\t5\t8"))
if (!isTRUE(r$can_test) || !is.null(r$r_words)) wrong <- c(wrong, paste("has an answer:", r$why))

# Several measures: the one without an answer is named, the others wait.
writeLines(c("Group\tExperiment\tKLK3\tFKBP5", "A\t1\t5\t1.2", "B\t1\t6\t3.1", "A\t2\t6\t1.9", "B\t2\t7\t3.3", "A\t3\t7\t1.4", "B\t3\t8\t4.2"), "m.tsv")
case("a measure", sandhill_compare$run(list(table = "m.tsv", one_row_is = "experiment", block_column = "Experiment", group_column = "Group",
                                            measures = list("KLK3", "FKBP5"), groups = list("A", "B"), control = "A", compare = "control")),
     paste0("KLK3: ", flat("The paired t-test can't be worked out for these values.", additive),
            " The other measures wait for it, as every p-value is adjusted across all of them."), paste("KLK3:", r_says(t.test(c(1, 1, 1)))))

# Dunnett's test without the kit that works it out: never Holm's under its name.
at <- environment(sandhill_stats$dunnett_any)
assign("requireNamespace", function(package, ...) if (package == "mvtnorm") FALSE else base::requireNamespace(package, ...), envir = at)
assign("loadNamespace", function(package, ...) base::loadNamespace(if (package == "mvtnorm") "mvtnorm.missing" else package, ...), envir = at)
# (Up to four groups never need it; these gaps in five do.)
r <- groups(gap, one_row_is = "experiment", compare = "control", control = "A")
if (!grepl("mixed model", r$test)) wrong <- c(wrong, paste("no mvtnorm, three groups:", r$why, r$test))
gap <- c("\tA\tB\tC\tD\tE", "Exp 1\t5\t6\t7\t6.6\t5.2", "Exp 2\t6\t\t\t7.7\t6.3", "Exp 3\t7\t8.3\t9\t8.2\t7.4", "Exp 4\t6.5\t8\t8.2\t8.4\t6.4", "Exp 5\t6.1\t7.2\t\t\t6.6")
r <- groups(gap, one_row_is = "experiment", compare = "control", control = "A", test = "mixed")
if (!identical(r$can_test, FALSE) || !startsWith(r$why, "Dunnett's test here needs the Statistics kit: get it in R and Python. No p-value") || !grepl("mvtnorm", r$r_words))
  wrong <- c(wrong, paste("no mvtnorm:", r$why, r$sentence, r$test))
# A gap then leaves its experiment out, as without nlme, and says so (Q1102).
r <- groups(gap, one_row_is = "experiment", compare = "control", control = "A")
if (!isTRUE(r$can_test) || !identical(r$left_out_blocks$block, c("Exp 2", "Exp 5")) || !any(grepl("get the Statistics kit", r$checks$text, fixed = TRUE))) wrong <- c(wrong, paste("no mvtnorm, a gap:", r$why, r$test))
rm("requireNamespace", envir = at)

# Curves: a line without one is named, and nothing is compared with the next.
dose <- c(1, 3, 10, 30, 100, 300, 1000)
wave <- c(0.8, -1.1, 0.4, 1.3, -0.7, 0.2, -0.5)
hill <- function(ic, k) round(100 / (1 + dose / ic) + k * wave, 3)
even <- rep(100, 7)
curves <- function(...) {
  m <- cbind(dose, ...)
  tab(c("Dose\tE1\tE2\tE1\tE2", apply(m, 1, paste, collapse = "\t")))
  sandhill_compare$run(list(table = "t.tsv", values_name = "Viability", unit = "%", xy = list(kind = "curve", x_name = "Dose", x_unit = "nM", repeat_is = "experiment",
    model = "dose4", series = list(list(name = "LNCaP", columns = list(1, 2), reps = list("Exp 1", "Exp 2")), list(name = "PC-3", columns = list(3, 4), reps = list("Exp 1", "Exp 2"))))))
}
own <- "singular gradient matrix at initial parameter estimates"
r <- curves(even, hill(26, -1), hill(80, 0.7), hill(120, -0.8))
said <- r$checks$text[r$checks$kind == "fit"]
if (!identical(said, "LNCaP has no curve: “Dose and response, four numbers” could not be fitted to its values in Exp 1, as when they hardly change along X. So it has no IC50, and nothing is compared: the others are compared with it. Look for a value typed in the wrong row, or pick another curve in Change…."))
  wrong <- c(wrong, paste("the first line:", said))
if (!startsWith(r$sentence, "PC-3: half of ") || !endsWith(r$sentence, "No curve could be fitted to LNCaP.") || NROW(r$xy$comparisons) || r$r_words != paste("LNCaP, Exp 1:", own))
  wrong <- c(wrong, paste("the first line's sentence:", r$sentence, r$r_words))
if (!grepl("No curve could be fitted to LNCaP.", r$methods, fixed = TRUE)) wrong <- c(wrong, paste("the first line's methods:", r$methods))
r <- curves(hill(20, 1), hill(26, -1), even, hill(120, -0.8))
if (!grepl("PC-3 has no curve", paste(r$checks$text, collapse = " ")) || !startsWith(r$sentence, "LNCaP: half of ")) wrong <- c(wrong, paste("the second line:", r$sentence))
r <- curves(even, even, even, even)
if (!identical(r$why, "No curve could be fitted to these values. “Dose and response, four numbers” does not describe them, as when they hardly change along X. No IC50 was calculated, and no other curve was tried. Look for a value typed in the wrong row, or pick another curve in Change….") || !grepl(own, r$r_words))
  wrong <- c(wrong, paste("no line has a curve:", r$why))
r <- curves(hill(20, 1), hill(20, 1), hill(80, 1), hill(80, 1))
if (!startsWith(r$why, "LNCaP and PC-3 can't be compared by these experiments. Their IC50s differ in exactly the same way in every experiment") || r$r_words != "data are essentially constant") wrong <- c(wrong, paste("copied experiments:", r$why, r$sentence))
# Standards that are all the same. R's R² of them is 0/0 where the numbers'
# rounding leaves nothing: of zeros on every computer, of any number on
# GitHub's.
for (v in c(0, 0.1, 2)) for (xs in list(c(0, 1, 10, 100, 1000, ""), c(1, 2, 4, 8, 10, ""))) for (model in list(NULL, "standard4", "standard_line")) {
  at <- paste("standards of", v, "up to", xs[5], model)
  xy <- list(kind = "standard", x_name = "Conc", series = list(list(name = "A450", columns = list(1, 1))))
  xy$model <- model
  standard <- sandhill_compare$run(list(table = tab(c("Conc\tA\tA", paste(xs, c(rep(v, 5), 0.4), c(rep(v, 5), 0.5), sep = "\t"))), values_name = "A450", xy = xy))
  if (!identical(standard$why, paste("The standard curve could not be fitted to these standards. They all have the same value, so a sample's value says nothing of its amount.",
      "No sample was read off, and no other curve was tried. Look whether the right columns are the standards, or a value was typed in the wrong row.")) || !nzchar(standard$r_words))
    wrong <- c(wrong, paste0(at, ": ", standard$why, standard$sentence))
}
xy$model <- "standard4"
standard <- sandhill_compare$run(list(table = tab(c("Conc\tA", paste(c(1, 3, 10, 30, 100, 300, ""), c(0.1, 0.12, 0.09, 0.11, 0.1, 0.12, 0.3), sep = "\t"))), values_name = "A450", xy = xy))
# R's nls finds these a curve or none by how a computer rounds the last digit.
# Either way nothing is read off them, and the reason is said.
if (nzchar(standard$why)) {
  if (!startsWith(standard$why, "The standard curve could not be fitted to these standards. Four numbers do not describe them") || !nzchar(standard$r_words))
    wrong <- c(wrong, paste("standards that hardly change:", standard$why))
} else if (!startsWith(standard$sentence, "These standards can't tell a low amount from a high one") || any(standard$xy$unknowns$status != "not read off"))
  wrong <- c(wrong, paste("standards that hardly change, with a curve:", standard$sentence))

# Times: a ratio without a limit is said, and everyone at one time.
times <- function(time, event, ...) sandhill_compare$run(list(table = tab(c("Months\tDied\tArm", paste(time, event, rep(c("A", "B"), each = 4), sep = "\t"))),
  survival = list(time_column = 0, event_column = 1, group_column = 2, event_value = "1", event_word = "died", ...)))
r <- times(c(3, 5, 8, 9, 10, 12, 14, 15), c(1, 1, 1, 0, 0, 0, 0, 0))
own <- tryCatch(survival::coxph(survival::Surv(c(3, 5, 8, 9, 10, 12, 14, 15), c(1, 1, 1, 0, 0, 0, 0, 0)) ~ rep(c("A", "B"), each = 4)), warning = conditionMessage)
said <- r$checks$text[r$checks$kind == "hazard"]
if (!isTRUE(r$can_test) || length(said) != 1L || !grepl("A and B have no hazard ratio: no one in B died, and Cox's model needs events in both. The log-rank test does not need it; Mantel–Haenszel's ratio, in Change…, can be worked out here.", said, fixed = TRUE) ||
    !identical(trimws(r$r_words), trimws(own)) || any(grepl("one hazard ratio describes them", r$checks$text))) wrong <- c(wrong, paste("no event in B:", said, "|", r$r_words, "|", own))
# Nothing on the page or in Methods claims a ratio that is not there, with
# the group without an event first as well.
no_claim <- function(what, r, why) {
  if (!any(grepl("Only 3 events in all: the test is rough with fewer than 10 events.", r$checks$text, fixed = TRUE)) ||
      !grepl(paste0("by the log-rank test. No hazard ratio is given: ", why, "."), r$methods, fixed = TRUE) || grepl("coxph|NA", r$methods))
    wrong <<- c(wrong, paste0(what, ": ", paste(r$checks$text, collapse = " / "), " | ", r$methods))
}
no_claim("no event in B", r, "no one in B died, and Cox's model needs events in both")
no_claim("no event in A", times(c(10, 12, 14, 15, 3, 5, 8, 9), c(0, 0, 0, 0, 1, 1, 1, 0)), "no one in A died, and Cox's model needs events in both")
# Cox's model is named where one of its ratios is in the result, beside
# Mantel–Haenszel's too, and nowhere else.
for (method in c("cox", "mantel_haenszel")) for (died in list(c(1, 1, 1, 0, 1, 1, 0, 0), c(1, 1, 1, 0, 0, 0, 0, 0))) {
  r <- times(c(3, 5, 8, 9, 6, 12, 14, 15), died, hazard = method)
  if (is.finite(r$survival$pairs$cox) != (sum(died) == 5) || grepl("(survfit, coxph); ", r$methods, fixed = TRUE) != (sum(died) == 5) ||
      !grepl(paste0("; the log-rank test ", if (method == "cox") "was" else "and the Mantel–Haenszel hazard ratios were", " worked out by Sandhill's own R code. "), r$methods, fixed = TRUE) ||
      grepl("survdiff", r$methods))
    wrong <- c(wrong, paste("Cox named,", method, sum(died), "deaths:", r$survival$pairs$cox, r$methods))
}
# Three groups: Methods except the pairs without a ratio, and no sentence
# has an NA in it.
three <- sandhill_compare$run(list(table = tab(c("Months\tDied\tArm", paste(c(1:6, 11:16, 21:26), rep(c(1, 1, 0), c(6, 6, 6)), rep(c("A", "B", "C"), each = 6), sep = "\t"))),
  survival = list(time_column = 0, event_column = 1, group_column = 2, event_value = "1", event_word = "died")))
without <- sum(!is.finite(three$survival$pairs$hazard_ratio))
if (without != sum(three$checks$kind == "hazard") || without < 2L || grepl("coxph", three$methods) != (without < 3L) || grepl("ratio NA", three$sentence) ||
    !(if (without == 3L) grepl("No hazard ratio is given: ", three$methods, fixed = TRUE) else grepl(", except for ", three$methods, fixed = TRUE)))
  wrong <- c(wrong, paste("three groups:", without, three$sentence, three$methods))
r <- times(rep(5, 8), rep(1, 8))
if (!identical(r$can_test, FALSE) || !startsWith(r$why, "The log-rank test can't be worked out for these times. Each time someone died, everyone still followed did, or only one group was still followed, so there is nothing to compare. No p-value") || !nzchar(r$r_words))
  wrong <- c(wrong, paste("everyone at one time:", r$why, r$sentence))
if (length(wrong)) stop(paste(wrong, collapse = "\n"))
"#,
    );
}

fn two_way_spec(table: &str) -> CompareSpec {
    CompareSpec {
        table: table.into(),
        groups: vec!["Vehicle".into(), "R1881".into(), "R1881 + Enza".into()],
        row_names: true,
        one_row_is: OneRowIs::Sample,
        compare: CompareWith::Control,
        control: Some("Vehicle".into()),
        pairs: Vec::new(),
        correction: None,
        compare_as: CompareAs::Ratios,
        test: None,
        left_out: Vec::new(),
        values_name: Some("Viable cells after 5 days".into()),
        unit: Some("thousands".into()),
        options: GroupFigureOptions::default(),
        output: Some("results/stats/viable-cells".into()),
        figure: Some(CompareFigure {
            file: "results/figures/viable-cells-by-group.png".into(),
            format: "png".into(),
            width: 6.0,
            height: 4.0,
            grows: false,
            dpi: 100,
            label: String::new(),
            relative: String::new(),
        }),
        sandhill: Some("0.1.0".into()),
        measures: Vec::new(),
        group_column: None,
        block_column: None,
        repeat_is: Some(RepeatIs::Experiment),
        inside: Some(Inside::Rows),
        rows: vec!["LNCaP".into(), "PC-3".into()],
        row_name: Some("Cell line".into()),
        column_name: Some("Treatment".into()),
        xy: None,
        survival: None,
        counts: None,
        as_groups: None,
    }
}

/// `brackets_wrong(plot, width, height, places)`: what is wrong with how a
/// figure's brackets stand, by where each part is drawn, in points; with
/// `places`, each place along the x axis has the same brackets.
const BRACKETS_WRONG: &str = r#"
brackets_wrong <- function(plot, width, height, places) {
  grDevices::pdf(NULL, width, height)
  on.exit(grDevices::dev.off())
  built <- ggplot2::ggplot_build(plot)
  parts <- ggplot2::ggplot_gtable(built)
  free <- function(sizes, all, axis) {
    panel <- grid::unitType(sizes) == "null"
    (all * 72 - sum(grid::convertUnit(sizes[!panel], "points", axis, "dimension", valueOnly = TRUE))) / sum(panel)
  }
  wide <- free(parts$widths, width, "x")
  high <- free(parts$heights, height, "y")
  kinds <- vapply(plot$layers, function(l) class(l$geom)[1L], "")
  lines <- built$data[kinds == "GeomSegment"]
  said <- character()
  add <- function(wrong, what) if (any(wrong)) said <<- unique(c(said, what))
  for (panel in unique(lines[[1L]]$PANEL)) {
    ranges <- built$layout$panel_params[[as.integer(panel)]]
    x <- function(v) (v - ranges$x.range[1L]) / diff(ranges$x.range) * wide
    y <- function(v) (v - ranges$y.range[1L]) / diff(ranges$y.range) * high
    own <- function(layer) layer[layer$PANEL == panel, , drop = FALSE]
    # Each p's words, in the box they fill (vjust -0.4).
    w <- own(built$data[[which(kinds == "GeomText")]])
    grobs <- lapply(seq_len(nrow(w)), function(i) grid::textGrob(w$label[i], gp = grid::gpar(fontsize = w$size[i] * ggplot2::.pt)))
    half <- vapply(grobs, function(g) grid::convertWidth(grid::grobWidth(g), "points", TRUE), 1) / 2
    tall <- vapply(grobs, function(g) grid::convertHeight(grid::grobHeight(g), "points", TRUE), 1)
    left <- x(w$x) - half; right <- x(w$x) + half
    low <- y(w$y) + 0.4 * tall; top <- y(w$y) + 1.4 * tall
    add(left < 0 | right > wide | top > high, "a p is cut off")
    for (i in seq_len(nrow(w))[-1L]) for (j in seq_len(i - 1L))
      add(left[i] < right[j] && right[i] > left[j] && low[i] < top[j] && top[i] > low[j], "a p over another p")
    for (part in lapply(lines, own)) for (i in seq_len(nrow(part))) {
      across <- x(c(part$x[i], part$xend[i])); up <- range(y(c(part$y[i], part$yend[i])))
      add(across[1L] < right & across[2L] > left & up[1L] < top & up[2L] > low, "a line through a p")
    }
    b <- own(lines[[1L]])
    heights <- sort(unique(round(b$y, 6)))
    add(length(heights) > 2L && diff(range(diff(heights))) > 1e-4, "uneven steps")
    for (i in seq_len(nrow(b))) for (j in seq_len(nrow(b))) if (i != j && b$x[i] < b$xend[j] && b$xend[i] > b$x[j]) {
      add(abs(b$y[i] - b$y[j]) < 1e-6, "one bracket on another")
      add(b$y[i] > b$y[j] && b$xend[i] - b$x[i] < b$xend[j] - b$x[j] - 1e-6, "a shorter bracket over a longer one")
    }
    by_place <- split(round(b$y, 6), floor((b$x + b$xend) / 2 + 0.5))
    add(places && length(unique(lapply(unname(by_place), sort))) > 1L, "places unalike")
    dots <- unlist(lapply(built$data[kinds %in% c("GeomPoint", "GeomErrorbar")], function(d) { d <- own(d); c(d$y, d$ymax) }))
    add(max(dots, na.rm = TRUE) >= min(own(lines[[2L]])$yend), "a line through a dot")
  }
  said
}
"#;

/// How many repeats a table of two things varied is said to have, held to
/// what R worked with (its own degrees of freedom), whatever they are named.
const COUNTS: &str = r#"
source("quick.R")
cells <- list(LNCaP = c(52.2, 56.4, 36.8, 48.0, 98.1, 127.1, 82.1, 101.5, 61.4, 73.2, 39.5, 58.3),
              "PC-3" = c(197.7, 265.6, 164.7, 201.2, 182.9, 270.2, 144.7, 190.3, 166.7, 248.6, 147.4, 180.9))
groups <- c("Vehicle", "R1881", "R1881 + Enza")
exps <- rep(paste("Exp", 1:4), 3)
out_of <- function(rows, exp) unlist(lapply(rows, function(r) lapply(groups, function(g)
  list(row = r, group = paste(g, exp, sep = " · "), reason = "a spill"))), recursive = FALSE)
one <- out_of("LNCaP", "Exp 4")[1L]
wrong <- character()
case <- function(what, reps, is, methods, dots, left = list()) {
  writeLines(c(paste(c("Treatment", rep(groups, each = 4)), collapse = "\t"), paste(c("Cell line", reps), collapse = "\t"),
               vapply(names(cells), function(n) paste(c(n, cells[[n]]), collapse = "\t"), "")), "counted.tsv")
  r <- sandhill_compare$run(list(table = "counted.tsv", row_names = TRUE, groups = as.list(groups), control = "Vehicle",
    rows = as.list(names(cells)), repeat_is = is, compare = "control", compare_as = "ratios", row_name = "Cell line",
    column_name = "Treatment", left_out = left, figure = list(format = "object", width = 6.4, height = 3.6)))
  add <- function(...) wrong <<- c(wrong, paste0(what, ", ", is, ": ", ...))
  if (!grepl(paste0("groups, ", methods, ". Values were compared"), r$methods, fixed = TRUE)) add(r$methods)
  caption <- gsub("\n", " ", sandhill_compare$kept$plot$labels$caption)
  if (!startsWith(dots, "Faint")) dots <- paste("Dots: every", dots)
  if (!startsWith(caption, paste0(dots, ". Line:"))) add(caption)
  if (any(r$checks$kind == "averaged") != startsWith(dots, "Faint")) add("the check on what is averaged")
  # The first number said, against R's: a place's values, the blocks, or
  # the subjects (whose degrees of freedom are theirs less the groups).
  said <- as.integer(regmatches(methods, regexpr("[0-9]+", methods)))
  used <- switch(is, sample = min(r$groups$n), experiment = r$anova$df1[r$anova$term == "block"] + 1,
                 subject = (r$comparisons$df[1L] + length(groups)) / length(groups))
  if (!isTRUE(all.equal(said, used))) add(said, " said, ", used, " used")
  r
}
# The interplay's F and degrees of freedom, against R's own model of the
# means. A mixed model is fitted in steps that stop within about a
# millionth of its answer, at a place that the processor's arithmetic
# decides: one F was 119.274867 here and 119.274885 on GitHub's Linux.
same <- function(what, r, own, within = 1.5e-8) if (!isTRUE(all.equal(unlist(r$anova[1L, c("statistic", "df1", "df2")], use.names = FALSE), own, tolerance = within)))
  wrong <<- c(wrong, paste0(what, ": the interplay is not that of the means"))
twice <- rep(c("Exp 1", "Exp 1", "Exp 2", "Exp 2"), 3)
means <- do.call(rbind, lapply(names(cells), function(n)
  transform(aggregate(v ~ g + e, data.frame(v = cells[[n]], g = rep(groups, each = 4), e = twice), mean), r = n)))
for (reps in list(exps, rep("Rep", 12), rep("", 12), paste("Patient", 1:12)))
  case(paste("named", reps[1L]), reps, "sample", "4 separate samples in each place", "value, 4 in each place")
case("one left out", exps, "sample", "3 to 4 separate samples in each place", "value, 3 to 4 in each place", one)
# Each row is said to be compared on its own only where the rows are.
for (inside in c("rows", "cells", "main")) {
  r <- sandhill_compare$run(list(table = "counted.tsv", row_names = TRUE, groups = as.list(groups), rows = as.list(names(cells)),
    repeat_is = "sample", compare = if (inside == "cells") "every pair" else "control", compare_as = "ratios", inside = inside))
  own <- any(grepl("each row is compared on its own", r$checks$text, fixed = TRUE))
  if (own != (inside == "rows")) wrong <- c(wrong, paste("inside", inside, ":", paste(r$checks$text, collapse = " ")))
}
# Chosen pairs inside each row: what adjusted them there, then Holm's.
for (n in 1:2) {
  r <- sandhill_compare$run(list(table = "counted.tsv", row_names = TRUE, groups = as.list(groups), rows = as.list(names(cells)), row_name = "Cell line",
    repeat_is = "sample", compare = "pairs", pairs = list(groups[1:2], groups[2:3])[1:n], compare_as = "ratios"))
  words <- c("the chosen pair", "the chosen pairs with Holm's adjustment")[n]
  if (r$test != paste("Two-way ANOVA, then", words, "inside each cell line; Holm's across the cell lines")) wrong <- c(wrong, r$test)
  first <- unlist(lapply(split(r$comparisons$p, factor(r$comparisons$row, names(cells))), p.adjust, "holm"), use.names = FALSE)
  if (!isTRUE(all.equal(r$comparisons$p_adjusted, first)) || !isTRUE(all.equal(r$comparisons$p_across, p.adjust(first, "holm")))) wrong <- c(wrong, paste(n, "chosen: another adjustment"))
}
case("used again in another group", exps, "experiment", "in 4 independent experiments, each with every place", "value of the 4 experiments, joined")
case("one without a name", sub("Exp 4", "", exps), "experiment", "in 4 independent experiments, each with every place",
     "value of the 4 experiments, joined")
case("one left out", exps, "experiment", "in 4 independent experiments", "value of the 4 experiments, joined", one)
case("a whole one left out", exps, "experiment", "in 3 independent experiments, each with every place", "value of the 3 experiments, joined",
     out_of(names(cells), "Exp 4"))
r <- case("twice in a place", twice, "experiment",
          "in 2 independent experiments, each with every place; 24 values in all, those of one experiment in a place averaged first",
          "Faint dots: every value. Dots: the 2 experiments' means, joined")
own <- anova(lm(log2(v) ~ e + r * g, means))
same("experiments", r, c(own["r:g", "F value"], own["r:g", "Df"], own["Residuals", "Df"]))
if (requireNamespace("nlme", quietly = TRUE)) {
  for (reps in list(exps, paste("Patient", 1:12))) case(paste("named", reps[1L]), reps, "subject",
    "with 4 subjects in each group, each followed down the cell lines", "subject, 4 in each treatment, joined")
  case("a whole one left out", exps, "subject", "with 3 subjects in each group, each followed down the cell lines",
       "subject, 3 in each treatment, joined", out_of(names(cells), "Exp 4"))
  r <- case("twice in a place", twice, "subject",
            "with 2 subjects in each group, each followed down the cell lines; 24 values in all, those of one subject in a place averaged first",
            "Faint dots: every value. Dots: each subject's mean, 2 in each treatment, joined")
  own <- nlme::anova.lme(nlme::lme(log2(v) ~ r * g, random = ~ 1 | s, transform(means, s = paste(g, e))))
  same("subjects", r, c(own["r:g", "F-value"], own["r:g", "numDF"], own["r:g", "denDF"]), within = 1e-5)
}
# Without names nothing says which values are of one experiment.
unnamed <- tryCatch({ case("no names", rep(c("Exp 1", "Exp 1", "", ""), 3), "experiment", "", ""); "ran" }, error = conditionMessage)
if (!grepl("two values have no name. Name the experiment each is from.", unnamed, fixed = TRUE)) wrong <- c(wrong, paste("no names:", unnamed))
# One name for every repeat: nothing to compare inside, said in words.
for (is in c("experiment", "subject")) {
  values <- expand.grid(rep = "Rep", well = 1:2, group = groups, row = names(cells), stringsAsFactors = FALSE)
  values$value <- seq_len(nrow(values))
  r <- sandhill_stats$two_way(values, list(rows = names(cells), groups = groups, repeat_is = is))
  if (isTRUE(r$can_test) || !grepl(paste("Name the", is), r$why, fixed = TRUE)) wrong <- c(wrong, paste("one name,", is))
}
if (length(wrong)) stop(paste(wrong, collapse = "\n"))
"#;

/// The drawing's two things varied through the request the app sends:
/// the interplay, Dunnett's inside each cell line, Holm's across them, a
/// figure, and the script outside Sandhill writing the same comparisons.
/// Every pair's brackets stand in even steps, clear of the words and dots,
/// and the repeats are said as R counted them.
#[test]
fn two_things_varied_runs_as_a_request_and_as_its_script() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    std::fs::create_dir_all(folder.join("tables")).unwrap();
    std::fs::write(
        folder.join("tables/viable-cells.tsv"),
        "Cell line\tVehicle\tVehicle\tVehicle\tR1881\tR1881\tR1881\tR1881 + Enza\tR1881 + Enza\tR1881 + Enza\n\
         \tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\tExp 1\tExp 2\tExp 3\n\
         LNCaP\t52.2\t56.4\t36.8\t98.1\t127.1\t82.1\t61.4\t73.2\t39.5\n\
         PC-3\t197.7\t265.6\t164.7\t182.9\t270.2\t144.7\t166.7\t248.6\t147.4\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("tables/psa.tsv"),
        "\tVehicle\tR1881\tR1881 + Enza\tEnza\nExp 1\t5.2\t39.0\t12.4\t4.9\n\
         Exp 2\t2.3\t17.8\t5.9\t2.6\nExp 3\t3.3\t30.3\t9.0\t3.1\nExp 4\t3.1\t22.9\t10.0\t3.6\n",
    )
    .unwrap();
    // One well far above the experiments' means.
    std::fs::write(
        folder.join("tables/wells.tsv"),
        "\tVehicle\tR1881\tR1881 + Enza\tEnza\nExp 1\t4.2\t9.0\t6.4\t4.9\nExp 1\t5.1\t8.1\t7.7\t3.7\n\
         Exp 2\t3.3\t7.8\t80\t2.6\nExp 2\t2.7\t8.8\t5.2\t3.1\nExp 3\t3.3\t10.3\t6.0\t3.1\nExp 3\t4.0\t9.1\t7.1\t4.4\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("tables/measures.tsv"),
        "Experiment\tGroup\tIL-6\tTNF\tIL-10\nExp 1\tVehicle\t27.6\t5.2\t5.2\nExp 1\tR1881\t2189.7\t389.5\t6.1\n\
         Exp 1\tR1881 + Enza\t25.2\t148.4\t4.8\nExp 2\tVehicle\t16.6\t19.4\t3.5\nExp 2\tR1881\t3137.8\t1282.2\t4.4\n\
         Exp 2\tR1881 + Enza\t28\t251.1\t3.9\nExp 3\tVehicle\t36.4\t23.3\t5.2\nExp 3\tR1881\t4188.6\t781.2\t4.9\n\
         Exp 3\tR1881 + Enza\t45.7\t677.1\t6.3\n",
    )
    .unwrap();
    std::fs::write(folder.join("brackets.R"), BRACKETS_WRONG).unwrap();
    let spec = two_way_spec("tables/viable-cells.tsv");
    std::fs::write(folder.join("quick.R"), sandhill_daemon::quick::run::SCRIPT).unwrap();
    std::fs::write(folder.join("counts.R"), COUNTS).unwrap();
    let out = Command::new(&rscript)
        .args(["--vanilla", "counts.R"])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let request = QuickRequest::CompareGroups {
        spec: Box::new(spec.clone()),
        live: false,
        record: false,
    };
    let resolved =
        serde_json::to_value(sandhill_daemon::quick::run::resolve(folder, &request).unwrap())
            .unwrap();
    let mut no_row_name = resolved.clone();
    let settings = no_row_name["spec"].as_object_mut().unwrap();
    settings.remove("row_name");
    settings.remove("output");
    settings["options"]["axis_name"] = serde_json::json!("Viable cells");
    settings["figure"]["format"] = serde_json::json!("object");
    std::fs::write(
        folder.join("requests.json"),
        serde_json::to_string(&[resolved, no_row_name]).unwrap(),
    )
    .unwrap();
    std::fs::write(
        folder.join("test.R"),
        r#"source("quick.R")
options(warnPartialMatchDollar = TRUE, warn = 2L)
requests <- jsonlite::fromJSON("requests.json", simplifyVector = FALSE)
out <- lapply(requests, function(r) tryCatch(sandhill_quick(r), error = function(e) list(error = conditionMessage(e))))
axis <- ggplot2::ggplot_build(sandhill_compare$kept$plot)$layout$panel_params[[1L]]$y
# ggplot2 before 3.5.0 keeps it as `trans`.
transform <- if (is.null(axis$scale$get_transformation)) axis$scale$trans else axis$scale$get_transformation()
stopifnot(identical(transform$name, "log-2"))
# Every pair's brackets, with small and large words: the figure of two things
# varied (alike in each cell line), of one, its wells, and of three measures.
source("brackets.R")
drawn <- function(what, spec, size, marks = "p", places = !is.null(spec$rows)) {
  spec$options <- list(text_size = size, marks = marks)
  spec$figure$format <- "object"
  spec$output <- NULL
  if (!isTRUE(sandhill_compare$run(spec)$can_test)) stop(what, " could not be compared")
  said <- brackets_wrong(sandhill_compare$kept$plot, spec$figure$width, spec$figure$height, places)
  if (length(said)) stop(sprintf("%s, words of %g points: %s", what, size, paste(said, collapse = "; ")))
}
two <- requests[[2L]]$spec
two$compare <- "every pair"
groups <- c("Vehicle", "R1881", "R1881 + Enza", "Enza")
one <- list(table = "tables/psa.tsv", row_names = TRUE, groups = as.list(groups), one_row_is = "experiment",
            compare = "every pair", compare_as = "ratios", figure = list(width = 5, height = 4))
wells <- one
wells$table <- "tables/wells.tsv"
wells$one_row_is <- "well"
many <- list(table = "tables/measures.tsv", one_row_is = "experiment", block_column = "Experiment", group_column = "Group",
             measures = list("IL-6", "TNF", "IL-10"), groups = as.list(groups[1:3]), compare = "every pair",
             compare_as = "ratios", figure = list(width = 7.2, height = 4))
# The wells of an experiment, one of them far above its mean.
lines <- gsub("Exp 3", "Exp 2", readLines("tables/viable-cells.tsv"), fixed = TRUE)
writeLines(sub("36.8", "900", lines, fixed = TRUE), "tables/viable-wells.tsv")
two_wells <- two
two_wells$table <- "tables/viable-wells.tsv"
measured <- utils::read.delim("tables/measures.tsv", check.names = FALSE)
again <- measured
again$TNF[1L] <- 9000
utils::write.table(rbind(measured, again), "tables/measures-wells.tsv", sep = "\t", row.names = FALSE, quote = FALSE)
many_wells <- many
many_wells$table <- "tables/measures-wells.tsv"
for (size in c(6, 13, 20)) {
  drawn("two things varied, wells of experiments", two_wells, size)
  drawn("three measures, wells of experiments", many_wells, size)
  drawn("two things varied", two, size)
  drawn("one thing varied", one, size)
  drawn("wells of experiments", wells, size)
  drawn("three measures", many, size)
}
drawn("two things varied, in stars", two, 13, "stars")
# Every place with every other, of the most places that are marked: 15 p's.
six <- two
six$inside <- "cells"
stopifnot(length(six$rows) * length(six$groups) == 6L)
for (size in c(6, 13, 20)) drawn("every place", six, size, places = FALSE)
drawn("every place, in stars", six, 13, "stars", places = FALSE)
# The axis's ends typed in Options…, any: a low one, and a high one far over
# the brackets, draw them as clear of one another. Only one that leaves them
# too little place cuts them, as the axis cuts dots. A longer run:
# `SANDHILL_FIGURES`, `SANDHILL_SEED`.
pick <- function(x) x[[sample.int(length(x), 1L)]]
typed <- function(i) {
  set.seed(1000 * as.integer(Sys.getenv("SANDHILL_SEED", "3")) + i)
  tables <- list("two things varied" = two, "one thing varied" = one, "wells of experiments" = wells)
  what <- names(tables)[(i - 1L) %% 3L + 1L]
  spec <- tables[[what]]
  on_page <- i %% 4L == 0L
  size <- if (on_page) 8 else pick(c(6, 13, 20))
  spec$options <- list(text_size = size, kind = pick(c("dots", "bars", "box", "violin")), axis = pick(c("even", "doubling", "tenfold")), caption = runif(1L) < 0.7)
  spec$figure <- c(if (runif(1L) < 0.5) list(width = 10, height = 8) else spec$figure[c("width", "height")], list(format = "object", one_size = if (on_page) size))
  spec$output <- NULL
  run <- function(from = NULL, to = NULL) {
    spec$options$axis_from <- from
    spec$options$axis_to <- to
    r <- sandhill_compare$run(spec)
    stopifnot(isTRUE(r$can_test))
    p <- sandhill_compare$kept$plot
    y <- ggplot2::ggplot_build(p)$layout$panel_params[[1L]]$y.range
    list(plot = p, ends = y + c(1, -1) * diff(y) / 22, shown = y, said = r$drawn, methods = r$methods)
  }
  # A few times the values, or on an axis in steps, a thousand times.
  steps <- c(even = NA, doubling = 2, tenfold = 10)[[spec$options$axis]]
  back <- function(x) if (is.na(steps)) x else steps^x
  far <- if (is.na(steps)) function(shown) c(4, 100) * shown else function(shown) rep(log(1000, steps), 2L)
  auto <- run()
  shown <- diff(auto$ends)
  from <- if (runif(1L) < 0.5) signif(back(auto$ends[1L] + pick(c(runif(1L, 0, 0.3) * shown, -runif(1L) * far(shown)[1L]))), 5)
  if (!is.null(from)) auto <- run(from)
  to <- signif(back(auto$ends[2L] + pick(c(-runif(1L, 0, 0.5) * diff(auto$ends), runif(1L)^3 * far(shown)[2L]))), 5)
  fits <- (if (is.na(steps)) to else log(to, steps)) >= auto$ends[2L]
  drawn <- run(from, to)
  said <- brackets_wrong(drawn$plot, spec$figure$width, spec$figure$height, !is.null(spec$rows))
  # Options… says what the ends cut off: p-values, and dots, one for each value
  # of the table (and each experiment's mean of its wells).
  notes <- c(below = drawn$said$below %||% "", above = drawn$said$above %||% "")
  number <- function(note, what) { n <- regmatches(note, regexpr(paste0("[0-9]+(?= ", what, ")"), note, perl = TRUE)); if (length(n)) as.integer(n) else 0L }
  if (("a p is cut off" %in% said) != any(grepl("p-value", notes))) said <- c(said, paste0("its notes about the p-values are “", paste(notes, collapse = " "), "”"))
  cells <- if (is.null(spec$rows)) utils::read.delim(spec$table, row.names = NULL)[-1L] else utils::read.delim(spec$table, skip = 1L)[-1L]
  values <- if (what == "wells of experiments") rbind(cells, stats::aggregate(cells, list(utils::read.delim(spec$table, row.names = NULL)[[1L]]), mean)[-1L]) else cells
  values <- unlist(values, use.names = FALSE)
  if (!is.na(steps)) values <- log(values, steps)
  cut <- c(below = if (is.null(from)) 0L else sum(values < drawn$shown[1L]), above = sum(values > drawn$shown[2L]))
  own <- vapply(notes, number, 1L, "dots?")
  ends <- c(below = from %||% NA, above = to)
  if (length(ends) == 2L && !anyNA(ends) && from > to) ends[] <- rev(ends)
  for (end in names(ends)) if (nzchar(notes[[end]]) && !grepl(sprintf("(is|are) %s %s: the figure cuts (it|them) off[.]$", end, written(ends[[end]])), notes[[end]])) said <- c(said, paste0("the end is written otherwise: “", notes[[end]], "”"))
  # The same for a reader, in Methods and under the figure of any size (a page
  # says it in its legend), with or without the line about the dots.
  read <- sub(" (is|are) (above|below) (.*): the figure cuts (it|them) off[.]$", " \\1 \\2 \\3, where the axis \\2.", notes[nzchar(notes)])
  read <- sub("below[.]$", "starts.", sub("above[.]$", "ends.", sub(" is (above|below) ", " lies \\1 ", sub(" are (above|below) ", " lie \\1 ", read))))
  cap <- gsub("\n", " ", drawn$plot$labels$caption %||% "")
  if (on_page && grepl("where the axis", cap) || !on_page && !identical(paste(regmatches(cap, gregexpr("([0-9]+ (p-value|dot)s?|the ends? of [0-9]+ bars?)( |, )(?:(?!axis).)*where the axis (starts|ends)[.]", cap, perl = TRUE))[[1L]], collapse = " "), paste(read, collapse = " ")))
    said <- c(said, paste0("under it stands “", cap, "”"))
  for (words in sub("where the axis", "where the figure's axis", read)) if (!grepl(words, drawn$methods, fixed = TRUE)) said <- c(said, paste0("Methods: ", drawn$methods))
  if (!identical(own, cut)) said <- c(said, sprintf("%s dots are cut off, and it says “%s”", paste(cut, collapse = " and "), paste(notes, collapse = " ")))
  if (!fits) said <- setdiff(said, "a p is cut off")
  if (length(said)) sprintf("%d %s, %s, %s, words of %g points%s, from %s to %g: %s", i, what, spec$options$kind, spec$options$axis, size,
                            if (on_page) " on a page" else "", format(from %||% "automatic"), to, paste(said, collapse = "; "))
}
`%||%` <- function(a, b) if (is.null(a)) b else a
# A number as it was typed, every digit of it.
written <- function(x) sub("^-", "−", format(x, big.mark = ",", digits = 15L, scientific = FALSE, trim = TRUE))
wrong <- unlist(lapply(seq_len(as.integer(Sys.getenv("SANDHILL_FIGURES", "12"))), typed))
if (length(wrong)) stop(length(wrong), " figures with typed ends:\n", paste(wrong, collapse = "\n"))
# A 0 or less has no place on an axis in steps. Any table with some, of any
# figure: every p of the even axis stands over it, no line, column or shape is
# drawn without a value it is of, and what is missing is counted under it, in
# Methods and beside Scale as the table has it.
steps_with <- function(i) {
  set.seed(1000 * as.integer(Sys.getenv("SANDHILL_SEED", "3")) + i)
  tables <- list("one thing varied" = one, "two things varied" = two, "wells of experiments" = wells, "three measures" = many,
                 "two things varied, wells" = two_wells, "three measures, wells" = many_wells)
  what <- names(tables)[(i - 1L) %% length(tables) + 1L]
  spec <- tables[[what]]
  lines <- strsplit(readLines(spec$table), "\t", fixed = TRUE)
  first <- if (is.null(spec$measures)) 1L else 2L
  places <- expand.grid(line = seq(if (is.null(spec$rows)) 2L else 3L, length(lines)), column = seq(first + 1L, length(lines[[1L]])))
  for (k in sample.int(nrow(places), pick(c(1L, 2L, 6L)))) lines[[places$line[k]]][places$column[k]] <- pick(c("0", "-1.5", "-300"))
  writeLines(vapply(lines, paste, "", collapse = "\t"), "absent.tsv")
  spec$table <- "absent.tsv"
  spec$compare_as <- "differences"
  # The table's own answer: each place's dots, a mean of its wells.
  said <- do.call(rbind, lapply(seq_len(nrow(places)), function(k) {
    line <- lines[[places$line[k]]]
    column <- places$column[k]
    data.frame(value = as.numeric(line[column]), group = if (is.null(spec$measures)) NA else line[2L], place = if (!is.null(spec$measures)) paste(line[2L], column) else if (is.null(spec$rows)) lines[[1L]][column] else paste(line[1L], lines[[1L]][column]),
               rep = if (is.null(spec$rows)) line[1L] else lines[[2L]][column])
  }))
  # A group of the table that isn't compared isn't drawn either.
  if (!is.null(spec$measures) && runif(1L) < 0.5) {
    spec$groups <- spec$groups[1:2]
    said <- said[said$group %in% unlist(spec$groups), ]
  }
  absent <- any(said$value <= 0)
  dots <- stats::aggregate(value ~ rep + place, said, mean)
  dots <- split(dots$value, dots$place)
  spec$options <- list(kind = pick(c("dots", "bars", "box", "violin")), axis = pick(c("doubling", "tenfold")), line_at = pick(c("mean", "median")),
                       order = pick(c("table", "mean_up", "mean_down")), caption = pick(c(TRUE, FALSE)), significant_only = pick(c(TRUE, FALSE)))
  spec$figure$format <- "object"
  spec$output <- NULL
  kind <- spec$options$kind
  # A median stands where the values it is of do, and so do the quartiles.
  low <- function(v, part) sort(v)[floor((length(v) - 1L) * part + 1)] <= 0
  held <- vapply(dots, function(v) any(v <= 0), NA)
  no_line <- if (spec$options$line_at == "mean") held else vapply(dots, low, NA, 0.5)
  no_bar <- if (spec$options$line_at == "mean") held else no_line | vapply(dots, low, NA, 0.25)
  n <- c(value = sum(said$value <= 0), column = if (kind == "bars") sum(no_line), line = sum(no_line), bar = sum(no_bar), if (kind %in% c("box", "violin")) stats::setNames(sum(held), kind))
  n <- n[n > 0L]
  if (!absent) return(if (!is.null(sandhill_compare$run(spec)$drawn$no_place)) paste0(i, " ", what, ": counted a value that isn't compared"))
  words <- paste(n, ifelse(n == 1L, names(n), sub("boxs", "boxes", paste0(names(n), "s"))))
  if (length(n) > 1L) words <- paste(paste(words[-length(n)], collapse = ", "), "and", words[length(n)])
  words <- sprintf("This axis has no place for 0 or less: %s %s not drawn.", words, if (sum(n) == 1L) "is" else "are")
  about <- paste0(i, " ", what, ", ", paste(unlist(spec$options), collapse = ", "), ": ")
  labels <- function(p) sort(unlist(lapply(which(vapply(p$layers, function(l) inherits(l$geom, "GeomText"), NA)), function(k) ggplot2::layer_data(p, k)$label)))
  r <- sandhill_compare$run(spec)
  p <- sandhill_compare$kept$plot
  cap <- gsub("\n", " ", p$labels$caption)
  if (!identical(r$drawn$no_place, words) || !endsWith(cap, words) || (cap == words) == spec$options$caption) return(paste0(about, "not “", words, "” but “", r$drawn$no_place, "” and “", cap, "”"))
  if (!grepl(" Figures show the values, ", r$methods, fixed = TRUE) || !grepl(sub("^This", "The figure's", words), r$methods, fixed = TRUE)) return(paste0(about, r$methods))
  geoms <- vapply(p$layers, function(l) class(l$geom)[1L], "")
  drawn <- function(geom, column) unlist(lapply(which(geoms == geom), function(k) ggplot2::layer_data(p, k)[[column]]))
  of <- function(geom, k, column) sum(!is.na(ggplot2::layer_data(p, which(geoms == geom)[k])[[column]]))
  faint <- if (grepl("wells", what)) sum(said$value > 0) else 0L
  if (sum(!is.na(drawn("GeomPoint", "y")) & !is.na(drawn("GeomPoint", "x"))) != faint + sum(unlist(dots) > 0)) return(paste0(about, "other dots"))
  if (of("GeomErrorbar", 1L, "ymin") != sum(!no_bar) || of("GeomErrorbar", 2L, "ymin") != sum(!no_line)) return(paste0(about, "other lines or bars"))
  shapes <- switch(kind, bars = sum(!is.na(drawn("GeomCol", "ymax"))), box = length(drawn("GeomBoxplot", "middle")), violin = length(unique(paste(drawn("GeomViolin", "PANEL"), drawn("GeomViolin", "group")))), 0L)
  if (shapes != switch(kind, dots = 0L, bars = sum(!no_line), sum(!held))) return(paste0(about, "other shapes: ", shapes))
  if (any(is.infinite(c(drawn("GeomPoint", "y"), drawn("GeomLine", "y"), drawn("GeomErrorbar", "ymin"))))) return(paste0(about, "drawn at the axis's edge"))
  # The numbers beside brackets end where the values do: not over the
  # brackets, and not before them, though a panel beside it may show other
  # values, or no brackets.
  built <- ggplot2::ggplot_build(p)
  dots <- do.call(rbind, lapply(built$data[geoms %in% c("GeomPoint", "GeomErrorbar")], function(d) data.frame(PANEL = d$PANEL, high = if (is.null(d$ymax)) d$y else d$ymax)))
  for (k in unique(dots$PANEL)) {
    numbers <- built$layout$panel_params[[as.integer(k)]]$y$get_breaks()
    numbers <- sort(numbers[!is.na(numbers)])
    high <- max(dots$high[dots$PANEL == k], if (kind == "bars") 0, na.rm = TRUE)
    marked <- any(built$data[[which(geoms == "GeomText")[1L]]]$PANEL == k)
    # (Without brackets they are ggplot2's own.)
    if (marked && (length(numbers) < 2L || max(numbers) + max(diff(numbers)) < high || sum(numbers > high) > 1L)) return(paste0(about, "the axis's numbers are ", paste(signif(numbers, 3), collapse = ", ")))
  }
  wrong <- if ("GeomText" %in% geoms) brackets_wrong(p, spec$figure$width, spec$figure$height, !is.null(spec$rows) && !spec$options$significant_only)
  if (length(wrong)) return(paste0(about, paste(wrong, collapse = "; ")))
  p_values <- labels(p)
  spec$options$axis <- "even"
  even <- sandhill_compare$run(spec)
  if (!identical(p_values, labels(sandhill_compare$kept$plot)) || !identical(even$comparisons, r$comparisons)) return(paste0(about, "other p-values"))
  if (!is.null(even$drawn$no_place) || !grepl(" Figures show every value, ", even$methods, fixed = TRUE)) paste0(about, "an even axis has a place for all")
}
# (ggplot2 warns of the values of a group that isn't compared.)
wrong <- unlist(lapply(seq_len(as.integer(Sys.getenv("SANDHILL_FIGURES", "12"))), function(i) suppressWarnings(steps_with(i))))
if (length(wrong)) stop(length(wrong), " figures of 0 or less on an axis in steps:\n", paste(wrong, collapse = "\n"))
# Of measures beside one another, only the first with brackets: each axis has
# the numbers of its own values.
beside <- utils::read.delim("tables/measures.tsv", check.names = FALSE)
beside <- beside[beside$Group %in% groups[1:3], ]
beside[c("IL-6", "TNF")] <- list(c(20, 61, 300, 19, 58, 290, 21, 60, 280), c(110, 2900, 700, 1500, 240, 3000, 420, 900, 100))
utils::write.table(beside, "beside.tsv", sep = "\t", row.names = FALSE, quote = FALSE)
spec <- many
spec[c("table", "measures", "options")] <- list("beside.tsv", list("IL-6", "TNF"), list(axis = "doubling", significant_only = TRUE))
spec$figure$format <- "object"
r <- sandhill_compare$run(spec)
stopifnot(identical(r$comparisons$p_across < 0.05, rep(c(TRUE, FALSE), each = 3L)))
for (k in 1:2) {
  numbers <- 2^ggplot2::ggplot_build(sandhill_compare$kept$plot)$layout$panel_params[[k]]$y$get_breaks()
  high <- c(300, 3000)[k]
  if (max(numbers, na.rm = TRUE) < high / 4 || sum(numbers > 1.1 * high, na.rm = TRUE) > 1L) stop("the numbers of measure ", k, ": ", paste(numbers, collapse = ", "))
}
# A measure's name wider than its panel goes on more lines, one that fits stays
# as it is, and one that no size makes fit is said to be cut, under the figure
# and in Options…; so are p-values.
long <- "Relative luciferase activity"
one_word <- "HALLMARK.ANDROGEN.RESPONSE.UP"
beside[[long]] <- beside$TNF
beside[[one_word]] <- beside$TNF
beside[paste0("IL-", 7:10)] <- beside$TNF
utils::write.table(beside, "beside.tsv", sep = "\t", row.names = FALSE, quote = FALSE)
spec$options <- list()
for (case in list(list(5.8, long, 1L, NULL), list(3.6, long, 2:4, NULL), list(5.8, one_word, 1L, NULL), list(2.6, one_word, 1L, "measures' names"), list(3.4, paste0("IL-", 7:10), 1L, NULL), list(3.4, paste0("IL-", 7:10), 1L, "p-values", 2.7))) {
  spec$measures <- c(list("IL-6"), as.list(case[[2L]]))
  spec$figure$width <- case[[1L]]
  # So low that two rows of measures have no place either (as below).
  if (length(case) > 4L) spec$figure$height <- case[[5L]]
  r <- sandhill_compare$run(spec)
  drawn <- sandhill_compare$kept$plot
  name <- unlist(drawn$facet$params$labeller(data.frame(measure = case[[2L]][1L])))
  if (!length(strsplit(name, "\n")[[1L]]) %in% case[[3L]]) stop("a measure's name at ", case[[1L]], " inches: ", name)
  said <- if (!is.null(case[[4L]])) sprintf("figure is too narrow for its %s, which are cut.", case[[4L]])
  under <- gsub("\n", " ", drawn$labels$caption)
  if (is.null(said)) stopifnot(!grepl("too narrow", under), !grepl("too narrow", r$drawn$size %||% "")) else
    if (!endsWith(under, paste(" This", said)) || !endsWith(r$drawn$size %||% "", paste("The", said))) stop("what is cut at ", case[[1L]], " inches: ", under, " | ", r$drawn$size)
}
# Nor does it say so of names that show whole by a hair: one a little wider than
# its panel isn't clipped, and still stands clear of its neighbour's.
spec$measures <- as.list(c("IL-6", long, paste0("IL-", 7:10)))
for (width in seq(4, 4.3, 0.05)) {
  spec$figure$width <- width
  invisible(sandhill_compare$run(spec))
  drawn <- sandhill_compare$kept$plot
  names <- unlist(strsplit(unlist(drawn$facet$params$labeller(data.frame(measure = unlist(spec$measures)))), "\n"))
  widest <- max(sandhill_compare$widths_of(names, 1000)) / 1050 * drawn$theme$strip.text$size
  room <- sandhill_compare$measured({
    placed <- ggplot2::ggplotGrob(drawn)
    panels <- sort(placed$layout$l[grepl("^panel", placed$layout$name)])[1:2]
    size <- function(sides) sum(grid::convertWidth(sides[grid::unitType(sides) != "null"], "bigpts", valueOnly = TRUE))
    panel <- (width * 72 - size(placed$widths)) / 6
    c(panel = panel, apart = panel + size(placed$widths[(panels[1L] + 1L):(panels[2L] - 1L)]))
  })
  told <- grepl("measures' names", gsub("\n", " ", drawn$labels$caption))
  if (told == identical(drawn$theme$strip.clip, "off") || if (told) widest < 1.004 * room[["panel"]] else widest > 0.98 * room[["apart"]])
    stop("at ", width, " inches the widest name takes ", round(widest / room[["panel"]], 3), " of its panel: ", drawn$labels$caption)
}
# In a picture of few dots Cairo leaves out letters of under 7.6 dots: no word
# is made so small there, and what is cut then is said.
where <- environment(sandhill_compare$draw)
draws <- where$draw
where$draw <- function(p, f) few <<- p
spec$measures <- c(list("IL-6", long), as.list(paste0("IL-", 7:10)))
spec$figure <- list(format = "png", width = 3.4, height = 4, dpi = 72)
invisible(sandhill_compare$run(spec))
where$draw <- draws
marks <- Filter(function(l) inherits(l$geom, "GeomText"), few$layers)[[1L]]$aes_params$size * ggplot2::.pt
sizes <- c(marks, few$theme$strip.text$size, few$theme$axis.text.x$size, 0.75 * few$theme$text$size)
if (length(sizes) != 4L || any(sizes < 7.6) || !grepl("too narrow for its p-values and measures' names", gsub("\n", " ", few$labels$caption))) stop("words of ", paste(round(sizes, 1), collapse = ", "), " dots: ", few$labels$caption)
# None above 0: the answer and its p-values are there all the same.
writeLines(c("\tA\tB\tC", "1\t0\t-4\t-1", "2\t-5\t-2\t-3", "3\t-30\t-6\t-12"), "none.tsv")
for (marks in c("p", "none")) for (kind in c("dots", "bars", "box", "violin")) for (ends in list(list(), list(axis_from = 2, axis_to = 9))) {
  r <- sandhill_compare$run(list(table = "none.tsv", groups = list("A", "B", "C"), one_row_is = "sample", compare = "every pair", compare_as = "differences",
                                 options = c(list(axis = "doubling", kind = kind, marks = marks), ends), figure = list(format = "object")))
  stopifnot(isTRUE(r$can_test), grepl(": 9 values, ", r$drawn$no_place))
  invisible(ggplot2::ggplotGrob(sandhill_compare$kept$plot))
}
# Columns stand on 0 whatever ends are typed (Juanjose, 2026-12-28): one that
# would cut them off it is not used, so nothing is cut there.
writeLines(c("\tA\tB\tC", "1\t-10\t-40\t-31", "2\t-15\t-52\t-33", "3\t-13\t-60\t-42"), "minus.tsv")
for (case in list(list("tables/psa.tsv", 4, 50), list("tables/psa.tsv", 50, 4), list("tables/psa.tsv", 4, NULL), list("minus.tsv", NULL, -5), list("minus.tsv", -100, -5), list("minus.tsv", -5, -100))) {
  spec <- one
  if (case[[1L]] == "minus.tsv") spec[c("table", "groups")] <- list("minus.tsv", list("A", "B", "C"))
  spec$compare_as <- "differences"
  spec$options <- list(kind = "bars", marks = "none", axis_from = case[[2L]], axis_to = case[[3L]])
  spec$figure$format <- "object"
  r <- sandhill_compare$run(spec)
  shown <- ggplot2::ggplot_build(sandhill_compare$kept$plot)$layout$panel_params[[1L]]$y.range
  if (shown[1L] > 0 || shown[2L] < 0 || !is.null(r$drawn)) stop("columns cut off their foot: ", paste(case, collapse = " "), ", ", paste(unlist(r$drawn), collapse = " "))
}
# Text larger than a figure has room for: Options… says how large it is drawn.
for (spec in list(one, two, many)) for (size in c(9, 13, 28.25)) {
  spec$options <- list(text_size = size)
  spec$figure$format <- "object"
  spec$output <- NULL
  said <- sandhill_compare$run(spec)$drawn$size
  drawn <- ggplot2::calc_element("text", sandhill_compare$kept$plot$theme)$size
  right <- if (drawn < size) sprintf("%g points would leave the figure too little room: its words are drawn at %s.", size, sandhill_compare$num(round(drawn, 1)))
  if (!identical(said, right) || (size > 28) != (drawn < size)) stop(size, " points, drawn at ", drawn, ": ", said)
}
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
    let unnamed: GroupResult = serde_json::from_value(replies[1]["facts"].clone())
        .unwrap_or_else(|e| panic!("{e}: {:?}", replies[1]));
    assert!(
        unnamed.methods.contains("Holm's across the rows"),
        "{}",
        unnamed.methods
    );
    assert!(
        r.test
            .starts_with("Two-way ANOVA with the experiment as a block"),
        "{}",
        r.test
    );
    assert_eq!(r.anova[0].term, "interplay");
    assert!(r.anova[0].p.unwrap() < 1e-4);
    assert_eq!(r.comparisons.len(), 4);
    let lncap = &r.comparisons[0];
    assert_eq!(lncap.row.as_deref(), Some("LNCaP"));
    // The drawing's numbers (phase2.py, worked out apart from the engine).
    assert!(
        (lncap.estimate.unwrap() - 2.1140736).abs() < 1e-6,
        "{lncap:?}"
    );
    assert!(
        (lncap.p_adjusted.unwrap() - 7.784026e-07).abs() < 1e-10,
        "{lncap:?}"
    );
    assert!((r.comparisons[1].p_across.unwrap() - 0.1555090).abs() < 1e-6);
    assert!(
        r.methods.contains("Holm's across the cell lines"),
        "{}",
        r.methods
    );
    assert!(
        folder
            .join("results/figures/viable-cells-by-group.png")
            .is_file()
    );
    let tsv =
        std::fs::read_to_string(folder.join("results/stats/viable-cells/comparisons.tsv")).unwrap();

    // The script outside Sandhill: the same comparisons.
    std::fs::create_dir_all(folder.join("scripts")).unwrap();
    std::fs::write(
        folder.join("scripts/sandhill-stats.R"),
        sandhill_daemon::quick::compare_script::STATS_R,
    )
    .unwrap();
    std::fs::write(
        folder.join("scripts/viable.R"),
        sandhill_daemon::quick::compare_script::compare_script(&spec, "viable-cells", "2026-12-09"),
    )
    .unwrap();
    let out = Command::new(&rscript)
        .args(["--vanilla", "scripts/viable.R"])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("results/redrawn/comparisons.tsv")).unwrap(),
        tsv,
        "the script's comparisons differ from Sandhill's"
    );
}

/// The gate (Q1073, Q1085): the image Guide's Compare groups on the engine
/// gives the numbers `compare.R` gave on main before the move
/// (`tests/fixtures/image-compare-gate.json`, recorded from it with the
/// same data, `image-compare-gate.R`): every number to 1e-9, but Dunnett's,
/// whose old p came from random numbers, to 0.001 in p and 0.002 in its
/// interval. The mixed model and Holm's across measures changed by
/// answer (Q1148, Q1147) and are left out.
#[test]
fn the_image_guides_numbers_stay_within_the_gate() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let code = format!(
        "source('{compare}')\ngate_out <- 'new.json'\nsource('{gate}')\n",
        compare = root
            .join("crates/daemon/assets/quick/images/compare.R")
            .display(),
        gate = root.join("tests/fixtures/image-compare-gate.R").display()
    );
    r_code(&rscript, dir.path(), &code);
    let new: Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("new.json")).unwrap()).unwrap();
    let old: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("tests/fixtures/image-compare-gate.json")).unwrap(),
    )
    .unwrap();
    for (design, rows) in old.as_object().unwrap() {
        let mine = new[design].as_array().unwrap();
        assert_eq!(rows.as_array().unwrap().len(), mine.len(), "{design}");
        for row in rows.as_array().unwrap() {
            let same = |r: &&Value| {
                ["measure", "test", "comparison"]
                    .iter()
                    .all(|k| r[*k] == row[*k])
            };
            let got = mine
                .iter()
                .find(same)
                .unwrap_or_else(|| panic!("{design}: no {row}"));
            let dunnett = row["test"] == "Dunnett";
            for (field, tol) in [
                ("p_value", if dunnett { 1e-3 } else { 1e-9 }),
                ("difference", 1e-9),
                ("ci_low", if dunnett { 2e-3 } else { 1e-9 }),
                ("ci_high", if dunnett { 2e-3 } else { 1e-9 }),
            ] {
                if let (Some(a), Some(b)) = (row[field].as_f64(), got[field].as_f64()) {
                    assert!(
                        (a - b).abs() <= tol,
                        "{design} {row}: {field} {b} against {a}"
                    );
                }
            }
        }
    }
}

/// Whether a caption's lines part what is read together ("p = 0.05", "95%
/// interval", "10 nM"), found without the engine's own rule.
const PARTED: &str = r#"
parted <- function(lines) {
  before <- lines[-length(lines)]; after <- lines[-1L]
  unit <- grepl("^[[:alpha:]%°]\\S{0,14}( |$)", after)
  number <- "[−+-]?[0-9.]\\S{0,13}( |$)"
  any(grepl("(^|[ (])\\S{1,10} [=<>≤≥≈]$", before) & grepl(paste0("^", number), after),
      grepl("(^|[ (])\\S{1,10}$", before) & grepl(paste0("^[=<>≤≥≈] ", number), after),
      grepl("(^|[ (])[−+-]?[0-9]([0-9.,]{0,7}[0-9])?%?$", before) & !grepl("[=<>≤≥≈] \\S+$", before) & unit)
}
"#;

/// The line under a figure and the Methods say what the figure draws: every
/// kind, line, bar and axis of Options…, each read back from the drawn
/// figure and worked out again from the numbers (Juanjose, 2026-12-27). Its
/// lines never part a number from what it goes with (2026-12-28).
#[test]
fn the_words_about_a_figure_say_what_it_draws() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/written-numbers.json"),
        dir.path().join("written.json"),
    )
    .unwrap();
    let code = r#"
# A number is written as Sandhill's tables write it (the app's `written.rs`
# holds the same list).
for (case in jsonlite::fromJSON("written.json", simplifyVector = FALSE)) with(sandhill_compare, {
  x <- case[[1L]]
  own <- c(num(x), num(x, 2L), num(x, 6L), sig2(x), fixed(x, 2L), fixed(x, 0L), if (abs(x) <= 1) pct(x) else "no share", pword(x))
  if (!identical(own, unlist(case[[2L]]))) stop("written otherwise in a table: ", paste(own, collapse = " | "), " / ", paste(unlist(case[[2L]]), collapse = " | "))
})
kept <- environment(sandhill_compare$draw)$kept
line_of <- list("the mean" = mean, "the geometric mean" = function(v) exp(mean(log(v))), "the median" = stats::median)
spread <- function(v, k) mean(v) + c(-1, 1) * k * sd(v)
t95 <- function(v) qt(0.975, length(v) - 1) / sqrt(length(v))
on_logs <- function(f) function(v) exp(f(log(v)))
bar_of <- list("the SD" = function(v) spread(v, 1), "the SEM" = function(v) spread(v, 1 / sqrt(length(v))),
  "its 95% interval" = function(v) spread(v, t95(v)), "the quartiles" = function(v) quantile(v, c(0.25, 0.75), names = FALSE))
said_of <- function(text, line, bar) {
  m <- regmatches(text, regexec(paste0(line, " (.+?)", bar, " (.+?)[.,]"), text, perl = TRUE))[[1L]]
  if (length(m) != 3L || !m[2L] %in% names(line_of)) stop("no line or bar in: ", text)
  logs <- m[2L] == "the geometric mean"
  words <- sub("^its S", "the S", sub("confidence interval", "interval", m[3L]))
  if (grepl("SD|SEM", words)) { if (logs != endsWith(words, " on the log scale")) stop("which scale? ", text); words <- sub(" on the log scale", "", words) }
  if (!words %in% names(bar_of)) stop("no such bar: ", text)
  list(line = line_of[[m[2L]]], bar = if (logs) on_logs(bar_of[[words]]) else bar_of[[words]])
}
`%||%` <- function(a, b) if (is.null(a)) b else a
close <- function(a, b) length(a) == length(b) && all(is.finite(a)) && max(abs(a - b)) < 1e-6 * max(abs(b))
look <- function(s, values) {
  r <- sandhill_compare$run(s)
  stopifnot(isTRUE(r$can_test))
  p <- kept$plot
  geoms <- vapply(p$layers, function(l) class(l$geom)[1L], "")
  back <- switch(if (inherits(p$scales$get_scales("y"), "Scale")) p$scales$get_scales("y")$trans$name %||% p$scales$get_scales("y")$transformation$name else "even",
                 "log-2" = , log2 = function(x) 2^x, "log-10" = , log10 = function(x) 10^x, identity)
  bars <- lapply(which(geoms == "GeomErrorbar"), function(i) { d <- ggplot2::layer_data(p, i); d <- d[order(d$x), ]; cbind(back(d$ymin), back(d$ymax)) })
  if (parted(strsplit(p$labels$caption, "\n")[[1L]])) stop("the line under it parts a number from what it goes with: ", p$labels$caption)
  cap <- gsub("\n", " ", p$labels$caption)
  about <- paste0(paste(unlist(s$options), collapse = ", "), " | ", cap, " | ", r$methods)
  for (said in list(said_of(cap, "ine:", "\\. Bar:"), said_of(r$methods, "Figures show every value,", " and"))) {
    if (!close(bars[[1L]], t(vapply(values, said$bar, numeric(2))))) stop("the bar isn't that: ", about)
    if (!close(bars[[2L]][, 1L], vapply(values, said$line, 1))) stop("the line isn't that: ", about)
  }
  has <- function(w, text) grepl(w, text, fixed = TRUE)
  drawn <- c(GeomCol = "Column and line:", GeomBoxplot = "Box:", GeomViolin = "Violin:", GeomLine = ", joined")
  for (g in names(drawn)) if ((g %in% geoms) != has(drawn[[g]], cap)) stop(g, ": ", about)
  if (("GeomCol" %in% geoms && !identical(back, identity)) != has("The columns do not start at 0: this axis has none.", cap)) stop("the columns' foot: ", about)
  if (("GeomBoxplot" %in% geoms) != has("over a box", r$methods) || ("GeomViolin" %in% geoms) != has("over a violin", r$methods)) stop("Methods: ", about)
  if ("GeomBoxplot" %in% geoms) {
    d <- ggplot2::layer_data(p, which(geoms == "GeomBoxplot"))
    box <- function(v) { q <- quantile(v, c(0.25, 0.5, 0.75), names = FALSE); far <- 1.5 * (q[3L] - q[1L]); c(min(v[v >= q[1L] - far]), q, max(v[v <= q[3L] + far])) }
    to <- if (identical(back, identity)) identity else if (back(1) == 2) log2 else log10
    if (!close(unlist(d[order(d$x), c("ymin", "lower", "middle", "upper", "ymax")]), c(t(vapply(values, function(v) box(to(v)), numeric(5)))))) stop("the box isn't that: ", about)
  }
  r
}
# Any words at any width: the same words, none parted, no line past the edges.
# SANDHILL_CAPTIONS asks for more of them, SANDHILL_SEED for others.
set.seed(as.integer(Sys.getenv("SANDHILL_SEED", "1")))
some <- c("Dots:", "every", "experiment,", "Bar:", "its", "R1881", "siRNA-2", "(10", "nM)", "Enzalutamide", "µM", "%", "°C", "a", "Holm's.", "wells", "interval.")
numbers <- c("0.05", "0.0001", "12", "1,200", "95%", "−0.7", "1e-6", "0.05.", "10,", ".05", "100000000000000000")
for (i in seq_len(as.integer(Sys.getenv("SANDHILL_CAPTIONS", "1000")))) {
  text <- paste(unlist(lapply(seq_len(sample(4:30, 1L)), function(i) switch(sample(4L, 1L), sample(some, 1L), sample(some, 1L), sample(numbers, 1L),
    paste(sample(c("p", "n", "F(2,", "averylongwordindeed"), 1L), sample(c("=", "<", "≤"), 1L), sample(numbers, 1L))))), collapse = " ")
  s <- list(figure = list(width = runif(1L, 1.2, 8)), options = list(text_size = runif(1L, 6, 40)))
  lines <- sandhill_compare$caption_lines(text, s, 5, 10)
  room <- max(floor((s$figure$width * 72 - 10) / (s$options$text_size * 0.75 * 0.55)), 30) - 1
  if (!identical(paste(lines, collapse = " "), text) || parted(lines) || max(nchar(lines)) > max(room, nchar(strsplit(text, " ")[[1L]])))
    stop("a line under a figure ", room, " letters wide: ", paste(lines, collapse = " / "))
}
g <- list(Vehicle = c(4.1, 9.7, 5.2, 7.9, 6.3), R1881 = c(88, 131, 60, 97, 240), Enza = c(14, 31, 22, 17, 90))
# The figures of one table and of X and Y, from a column's width to a page's.
writeLines(c("\tX\tY", sprintf("%d\t%s\t%s", 1:9, 1:9, c(2.1, 3.9, 6.2, 7.8, 10.1, 12.2, 13.8, 16.1, 18))), "xy.tsv")
writeLines(c("\tVehicle\tR1881\tEnza", sprintf("Exp %d\t%s\t%s\t%s", 1:5, g[[1]], g[[2]], g[[3]])), "groups.tsv")
for (width in seq(2.6, 6, 0.4)) for (s in list(
  list(table = "groups.tsv", groups = as.list(names(g)), one_row_is = "sample", compare = "control", control = "Vehicle", compare_as = "ratios", options = list(significant_only = TRUE)),
  list(table = "xy.tsv", xy = list(kind = "line", x_column = 1L, names_column = 0L, row_word = "person", rows_word = "people", series = list(list(name = "Y", columns = 2L, reps = "Y")))))) {
  s$figure <- list(format = "object", width = width)
  sandhill_compare$run(s)
  if (parted(strsplit(kept$plot$labels$caption, "\n")[[1L]])) stop("parted at ", width, " inches: ", kept$plot$labels$caption)
}
writeLines(c("\tVehicle\tR1881\tEnza", sprintf("Exp %d\t%s\t%s\t%s", 1:5, g[[1]], g[[2]], g[[3]])), "groups.tsv")
picks <- c(list(list(line_at = "median")), lapply(c("ci", "sd", "sem"), function(b) list(bar = b)))
kinds <- c("dots", "bars", "box", "violin")
n <- 0L
for (axis in list(NULL, "even", "doubling", "tenfold")) for (pick in picks) for (kind in kinds) {
  n <- n + 1L
  look(list(table = "groups.tsv", groups = as.list(names(g)), one_row_is = c("sample", "experiment")[1L + (n %/% 3L) %% 2L], compare = "control", control = "Vehicle",
            compare_as = if (is.null(axis) || n %% 2L) "ratios" else "differences", values_name = "PSA",
            options = c(pick, list(kind = kind, axis = axis, join = n %% 5L > 1L)), figure = list(format = "object")), g)
}
# Two wells an experiment: the lines join their means, and may be left out.
writeLines(c("\tVehicle\tR1881\tEnza", unlist(lapply(c(0.9, 1.1), function(k) sprintf("Exp %d\t%s\t%s\t%s", 1:5, k * g[[1]], k * g[[2]], k * g[[3]])))), "wells.tsv")
for (join in c(TRUE, FALSE)) {
  look(list(table = "wells.tsv", row_names = TRUE, groups = as.list(names(g)), one_row_is = "well", compare = "control", control = "Vehicle", compare_as = "ratios", values_name = "PSA",
            options = list(join = join), figure = list(format = "object")), g)
  stopifnot(join == any(vapply(kept$plot$layers, function(l) inherits(l$geom, "GeomLine"), NA)))
}
# As measured, the axis is even; a rank test's line is the median unless picked.
for (test in c("anova", "kruskal")) {
  r <- look(list(table = "groups.tsv", groups = as.list(names(g)), one_row_is = "sample", compare = "control", control = "Vehicle", test = test,
                 compare_as = "differences", options = list(), figure = list(format = "object")), g)
  stopifnot(grepl(if (test == "anova") "the mean and its 95% confidence interval" else "the median and the quartiles", r$methods))
}
# Two things varied has the same kinds (the plan's section 4), each shape at
# its own place in the cluster, apart from the one beside it; columns stand
# on 0, or on 1 of an axis in steps.
drew <- character()
two <- list("LNCaP shNC" = c(100, 130, 82, 111, 95), "LNCaP shAR" = c(31, 44, 25, 38, 52), "PC3 shNC" = c(97, 118, 105, 88, 140), "PC3 shAR" = c(90, 81, 122, 76, 101))
writeLines(c(paste(c("", rep(c("shNC", "shAR"), each = 5)), collapse = "\t"), paste(c("", rep(paste("Exp", 1:5), 2)), collapse = "\t"),
             paste(c("LNCaP", two[[1]], two[[2]]), collapse = "\t"), paste(c("PC3", two[[3]], two[[4]]), collapse = "\t")), "two.tsv")
for (axis in list(NULL, "even", "doubling", "tenfold")) for (pick in picks) {
  n <- n + 1L
  look(list(table = "two.tsv", layout = "two_way", rows = list("LNCaP", "PC3"), groups = list("shNC", "shAR"), row_name = "Cell line", column_name = "Knockdown", repeat_is = "experiment",
            compare = "control", control = "shNC", compare_as = if (is.null(axis) || n %% 2L) "ratios" else "differences",
            options = c(pick, list(kind = kinds[1L + (n %/% 2L) %% 4L], axis = axis)), figure = list(format = "object")), two)
  geoms <- vapply(kept$plot$layers, function(l) class(l$geom)[1L], "")
  shape <- which(geoms %in% c("GeomCol", "GeomBoxplot", "GeomViolin"))
  drew <- c(drew, geoms[shape])
  if (length(shape)) {
    d <- ggplot2::layer_data(kept$plot, shape)
    d <- d[order(d$x), ]
    at <- unique(data.frame(from = as.numeric(d$xmin), to = as.numeric(d$xmax)))
    if (nrow(at) != 4L || any(at$from[-1L] <= at$to[-4L])) stop(geoms[shape], ": the places touch")
    if (geoms[shape] == "GeomCol" && any(pmin(abs(d$ymin), abs(d$ymax)) > 1e-9)) stop("a column off its foot")
  }
}
stopifnot(n == 80L, setequal(drew, c("GeomCol", "GeomBoxplot", "GeomViolin")))
# Its groups' order by the mean moves the dots, the line and the brackets
# together in every cluster, each group keeping its colour; those above 0.05
# are left out of the marks, and the line under the figure says so.
marks_of <- function() { i <- which(vapply(kept$plot$layers, function(l) inherits(l$geom, "GeomText"), NA)); if (length(i)) ggplot2::layer_data(kept$plot, i) }
colours_at <- function() { d <- ggplot2::layer_data(kept$plot, which(vapply(kept$plot$layers, function(l) inherits(l$geom, "GeomPoint"), NA))); d <- d[order(d$x), ]; unique(d$fill[d$x < 1.5]) }
two_with <- function(options, values, kind = "dots") look(list(table = "two.tsv", rows = list("LNCaP", "PC3"), groups = list("shNC", "shAR"), row_name = "Cell line",
  column_name = "Knockdown", repeat_is = "experiment", compare = "control", control = "shNC", compare_as = "differences", options = c(options, list(kind = kind)),
  figure = list(format = "object")), values)
r <- two_with(list(), two)
colours <- colours_at()
marked <- marks_of()
stopifnot(nrow(marked) == 2L, r$comparisons$p_across[1L] < 0.05, r$comparisons$p_across[2L] >= 0.05)
turned <- two[c(2L, 1L, 4L, 3L)]
for (kind in kinds) {
  again <- two_with(list(order = "mean_up"), turned, kind)
  if (!identical(colours_at(), rev(colours)) || !identical(again$comparisons, r$comparisons)) stop("lowest first, ", kind)
  if (!identical(ggplot2::ggplot_build(kept$plot)$plot$scales$get_scales("fill")$breaks, c("shAR", "shNC"))) stop("the names over the figure, ", kind)
  two_with(list(order = "mean_down"), two, kind)
  if (!identical(colours_at(), colours)) stop("highest first, ", kind)
}
for (order in c("table", "mean_up")) {
  two_with(list(order = order, significant_only = TRUE), if (order == "table") two else turned)
  left <- marks_of()
  stopifnot(nrow(left) == 1L, left$x < 1.5, left$label == marked$label[marked$x < 1.5], endsWith(gsub("\n", " ", kept$plot$labels$caption), "Marked: the comparisons below p = 0.05."))
}
# Compared otherwise in Change…: of every place with every other, each p over
# the two places it is of, up to six; over every row, each p after its column's
# name. The line under the figure says which, and nothing of what isn't drawn.
values <- function(row, column) round(c(100, 104, 91) * c(0.4, 1, 1.1)[row] * c(1, 2.1, 0.7, 1.4)[column] * (1 + sin(1:3 * row + column) / 9), 1)
as_table <- function(rows, columns) {
  file <- sprintf("places-%d-%d.tsv", rows, columns)
  row <- function(r) paste(c(paste("Line", r), sapply(seq_len(columns), function(k) values(r, k))), collapse = "\t")
  writeLines(c(paste(c("", rep(LETTERS[seq_len(columns)], each = 3)), collapse = "\t"), paste(c("", rep(paste("Exp", 1:3), columns)), collapse = "\t"),
               vapply(seq_len(rows), row, "")), file)
  file
}
other <- function(inside, rows, columns, options = list(), ...) {
  r <- sandhill_compare$run(utils::modifyList(list(table = as_table(rows, columns), rows = as.list(paste("Line", seq_len(rows))), groups = as.list(LETTERS[seq_len(columns)]),
    row_name = "Cell line", column_name = "Drug", repeat_is = "experiment", inside = inside, compare = if (inside == "cells") "every pair" else "control", control = "A",
    compare_as = "differences", options = options, figure = list(format = "object")), list(...)))
  stopifnot(isTRUE(r$can_test))
  r$said <- gsub("\n", " ", kept$plot$labels$caption)
  r$over <- ggplot2::ggplot_build(kept$plot)$plot$scales$get_scales("fill")$labels
  r
}
ends_with <- function(r, words) if (!endsWith(r$said, words)) stop("not “", words, "”: ", r$said)
shown_p <- function(p, stars) vapply(p, if (stars) environment(sandhill_compare$draw)$stars else sandhill_compare$pword, "")
for (size in list(c(2L, 2L), c(2L, 3L), c(3L, 2L), c(2L, 4L), c(3L, 3L))) for (options in list(list(), list(marks = "stars", order = "mean_down"), list(significant_only = TRUE), list(marks = "none"))) {
  r <- other("cells", size[1L], size[2L], options)
  what <- paste(paste(size, collapse = " by "), paste(names(options), options, collapse = ", "))
  p <- marks_of()
  if (prod(size) > 6L || identical(options$marks, "none")) {
    if (!is.null(p)) stop("marked: ", what)
    ends_with(r, "Bar: its 95% interval.")
    next
  }
  ends_with(r, paste0(" p: every place with every other, Tukey's.", if (isTRUE(options$significant_only)) " Marked: the comparisons below p = 0.05."))
  geoms <- vapply(kept$plot$layers, function(l) class(l$geom)[1L], "")
  line <- ggplot2::layer_data(kept$plot, which(geoms == "GeomSegment")[1L])
  mean <- ggplot2::layer_data(kept$plot, which(geoms == "GeomErrorbar")[2L])
  at <- expand.grid(row = seq_len(size[1L]), column = seq_len(size[2L]))
  at$name <- paste0("Line ", at$row, " · ", LETTERS[at$column])
  at$x <- mapply(function(row, column) { i <- which.min(abs(mean$ymin - base::mean(values(row, column)))); (mean$xmin[i] + mean$xmax[i]) / 2 }, at$row, at$column)
  of <- vapply(c(line$x, line$xend), function(x) at$name[which.min(abs(at$x - x))], "")
  pairs <- function(a, b) paste(pmin(a, b), pmax(a, b))
  cmp <- r$comparisons
  if (isTRUE(options$significant_only)) cmp <- cmp[cmp$p_adjusted < 0.05, ]
  own <- match(pairs(of[seq_len(nrow(line))], of[-seq_len(nrow(line))]), pairs(cmp$group, cmp$against))
  if (nrow(p) != nrow(cmp) || !setequal(own, seq_len(nrow(cmp)))) stop("not each pair once: ", what)
  over <- match(paste(round((line$x + line$xend) / 2, 6), round(line$y, 6)), paste(round(p$x, 6), round(p$y, 6)))
  if (!identical(p$label[over], unname(shown_p(cmp$p_adjusted[own], identical(options$marks, "stars"))))) stop("another pair's p: ", what)
}
for (options in list(list(), list(marks = "stars", order = "mean_down"), list(marks = "none"), list(significant_only = TRUE), list(names = list(A = "Vehicle", B = "R1881")))) {
  r <- other("main", 3L, 3L, options)
  if (!is.null(marks_of())) stop("a bracket for what is over every row")
  names <- c(A = "A", B = "B", C = "C")
  names[names(options$names)] <- unlist(options$names)
  # Dunnett's p of a table of two is the t test's; of three, R's own answer here.
  p <- stats::setNames(r$comparisons$p_adjusted, r$comparisons$group)
  stopifnot(identical(names(p), c("B", "C")), (p < 0.05) == c(TRUE, FALSE))
  drawn <- if (identical(options$marks, "none")) character() else if (isTRUE(options$significant_only)) "B" else c("B", "C")
  plain <- names
  names[drawn] <- paste0(names[drawn], ", ", shown_p(p[drawn], identical(options$marks, "stars")))
  if (!identical(unname(r$over), unname(names[if (is.null(options$order)) 1:3 else c("B", "A", "C")]))) stop("the names: ", paste(r$over, collapse = " | "))
  ends_with(r, if (!length(drawn)) "Bar: its 95% interval." else
    paste0(" p: each drug with ", plain[["A"]], ", over every cell line.", if (isTRUE(options$significant_only)) " Marked: the comparisons below p = 0.05."))
}
long <- data.frame(value = unlist(lapply(1:2, function(k) lapply(1:3, function(r) values(r, k)))), row = factor(rep(rep(1:3, each = 3), 2)), drug = factor(rep(1:2, each = 9)), day = factor(rep(1:3, 6)))
stopifnot(identical(other("main", 3L, 2L)$over, c("A", paste0("B, ", sandhill_compare$pword(summary(stats::lm(value ~ day + row + drug, long))$coefficients["drug2", 4L])))))
# A script may ask for other pairs: no p goes without the one it is with.
r <- other("main", 2L, 3L, compare = "every pair")
p <- function(a, b) sandhill_compare$pword(r$comparisons$p_adjusted[r$comparisons$group == a & r$comparisons$against == b])
stopifnot(nrow(r$comparisons) == 3L, identical(r$over, c("A", paste0("B, ", p("B", "A"), " with A"), paste0("C, ", p("C", "A"), " with A, ", p("C", "B"), " with B"))))
ends_with(r, " p: each drug with the one named, over every cell line.")
r <- other("main", 2L, 3L, compare = "pairs", pairs = list(list("A", "C")))
stopifnot(identical(r$over, c("A", "B", paste0("C, ", p("C", "A")))))
ends_with(r, " p: each marked drug with A, over every cell line.")
"#;
    r_code(&rscript, dir.path(), &format!("{PARTED}{code}"));
}

/// RT-qPCR's and Western blot's Compare groups on the engine (Q1149): the
/// gate against main's qpcr.R (`tests/fixtures/qpcr-compare-gate.json`,
/// recorded from it with `SANDHILL_RECORD_GATE=1` before qpcr.R moved).
/// Every number the same, Dunnett's p within 0.001 and its interval within
/// 0.002 (Q1085).
#[test]
fn rtqpcr_and_blots_numbers_stay_within_the_gate() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::write(
        dir.path().join("quick.R"),
        sandhill_daemon::quick::run::SCRIPT,
    )
    .unwrap();
    let code = format!(
        "source('quick.R')\ngate_out <- 'new.json'\nsource('{gate}')\n",
        gate = root.join("tests/fixtures/qpcr-compare-gate.R").display()
    );
    r_code(&rscript, dir.path(), &code);
    let fixture = root.join("tests/fixtures/qpcr-compare-gate.json");
    if std::env::var_os("SANDHILL_RECORD_GATE").is_some() {
        std::fs::copy(dir.path().join("new.json"), &fixture).unwrap();
        return;
    }
    let new: Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("new.json")).unwrap()).unwrap();
    let old: Value = serde_json::from_str(&std::fs::read_to_string(&fixture).unwrap()).unwrap();
    for (case, rows) in old.as_object().unwrap() {
        let mine = new[case].as_array().unwrap();
        assert_eq!(
            rows.as_array().unwrap().len(),
            mine.len(),
            "{case}: {mine:?}"
        );
        for row in rows.as_array().unwrap() {
            let same = |r: &&Value| {
                ["target", "group", "reference", "test"]
                    .iter()
                    .all(|k| r[*k] == row[*k])
            };
            let got = mine
                .iter()
                .find(same)
                .unwrap_or_else(|| panic!("{case}: no {row} in {mine:?}"));
            let dunnett = row["test"].as_str().is_some_and(|t| t.contains("Dunnett"));
            for (field, tol) in [
                ("doublings", 1e-9),
                ("p", if dunnett { 1e-3 } else { 1e-9 }),
                ("p_adjusted", if dunnett { 3e-3 } else { 1e-9 }),
                ("doublings_low", if dunnett { 2e-3 } else { 1e-9 }),
                ("doublings_high", if dunnett { 2e-3 } else { 1e-9 }),
            ] {
                match (row[field].as_f64(), got[field].as_f64()) {
                    (Some(a), Some(b)) => assert!(
                        (a - b).abs() <= tol,
                        "{case} {row}: {field} {b} against {a}"
                    ),
                    (a, b) => assert_eq!(a.is_some(), b.is_some(), "{case} {row}: {field}"),
                }
            }
        }
    }
}
