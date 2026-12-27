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
/// experiment's culture inside its experiment.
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

/// The drawing's two things varied through the request the app sends:
/// the interplay, Dunnett's inside each cell line, Holm's across them, a
/// figure, and the script outside Sandhill writing the same comparisons.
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
    let spec = two_way_spec("tables/viable-cells.tsv");
    std::fs::write(folder.join("quick.R"), sandhill_daemon::quick::run::SCRIPT).unwrap();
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
# The highest p stands whole under the axis's top, with small and large words.
for (size in c(6, 13, 20)) {
  r <- requests[[2L]]
  r$spec$options$text_size <- size
  sandhill_quick(r)
  grDevices::pdf(NULL, r$spec$figure$width, r$spec$figure$height)
  built <- ggplot2::ggplot_build(sandhill_compare$kept$plot)
  heights <- ggplot2::ggplot_gtable(built)$heights
  axis <- r$spec$figure$height - sum(grid::convertHeight(heights[grid::unitType(heights) != "null"], "inches", TRUE))
  words <- Filter(function(layer) "label" %in% names(layer), built$data)[[1L]]
  tall <- grid::convertHeight(grid::grobHeight(grid::textGrob("p = 0.01", gp = grid::gpar(fontsize = words$size[1L] * ggplot2::.pt))), "inches", TRUE)
  range <- built$layout$panel_params[[1L]]$y.range
  top <- (max(words$y) - range[1L]) / diff(range) * axis + 1.4 * tall
  grDevices::dev.off()
  if (top > axis) stop(sprintf("with words of %g points the highest p is cut off: %.2f of %.2f inches", size, top, axis))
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
