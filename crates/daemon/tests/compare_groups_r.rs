//! Compare Groups in real R (`docs/design/stats-graphs-plan.md`, phase 1;
//! `assets/quick/stats.R` run through the templates as Explore runs them):
//! the drawings' made-up PSA table on human cells, whose answers were
//! worked out for the drawings; an experiment that lacks a group (Q1102);
//! repeats of one sample; a cell that is not a number (Q1101); Friedman's
//! test followed by the rank sums (Q1103); the spread warning by the
//! groups' sizes (Q1086); and the script Sandhill writes, run outside
//! Sandhill with `stats.R` alone, giving the same comparisons.
//!
//! Needs an isolated test Rscript in `SANDHILL_TEST_RSCRIPT` with jsonlite
//! and ggplot2; skips with a message otherwise. The user's own R
//! libraries are never read.

use crate::common;

use std::path::Path;
use std::process::Command;

use sandhill_proto::{
    CompareAs, CompareFigure, CompareSpec, CompareWith, GroupFigureOptions, GroupResult, GroupTest,
    LeftOut, OneRowIs, QuickRequest,
};
use serde_json::Value;

const PSA: &str = "\tVehicle\tR1881\tR1881 + Enza
Exp 1\t5.2\t39.0\t12.4
Exp 2\t2.3\t17.8\t5.9
Exp 3\t3.3\t30.3\t9.0
Exp 4\t3.1\t22.9\t10.0
Exp 5\t4.4\t30.2\t10.1
";

fn spec(table: &str) -> CompareSpec {
    CompareSpec {
        table: table.into(),
        groups: vec!["Vehicle".into(), "R1881".into(), "R1881 + Enza".into()],
        row_names: true,
        one_row_is: OneRowIs::Experiment,
        compare: CompareWith::Control,
        control: Some("Vehicle".into()),
        pairs: Vec::new(),
        correction: None,
        compare_as: CompareAs::Differences,
        test: None,
        left_out: Vec::new(),
        values_name: Some("PSA in the medium".into()),
        unit: Some("ng/mL".into()),
        options: GroupFigureOptions::default(),
        output: None,
        figure: Some(CompareFigure {
            file: "results/figures/psa-by-group.png".into(),
            format: "png".into(),
            width: 5.0,
            height: 4.0,
            grows: false,
            dpi: 100,
            label: "PSA by group".into(),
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

/// Runs each request through the templates in `folder`, as Explore does
/// once it has resolved the paths; the replies (or the error) in order.
fn run(rscript: &Path, folder: &Path, requests: &[QuickRequest]) -> Vec<Value> {
    std::fs::write(folder.join("quick.R"), sandhill_daemon::quick::run::SCRIPT).unwrap();
    let resolved: Vec<Value> = requests
        .iter()
        .map(|r| {
            serde_json::to_value(sandhill_daemon::quick::run::resolve(folder, r).unwrap()).unwrap()
        })
        .collect();
    std::fs::write(
        folder.join("requests.json"),
        serde_json::to_string(&resolved).unwrap(),
    )
    .unwrap();
    std::fs::write(
        folder.join("test.R"),
        r#"source("quick.R")
options(warnPartialMatchDollar = TRUE)
requests <- jsonlite::fromJSON("requests.json", simplifyVector = FALSE)
out <- lapply(requests, function(r) withCallingHandlers(tryCatch({
  result <- sandhill_quick(r)
  if (identical(r$spec$figure$format, "object") && inherits(sandhill_compare$kept$plot, "ggplot")) {
    built <- ggplot2::ggplot_build(sandhill_compare$kept$plot)
    axis <- built$layout$panel_params[[1L]]$y
    # ggplot2 before 3.5.0 keeps it as `trans`.
    transform <- if (is.null(axis$scale$get_transformation)) axis$scale$trans else axis$scale$get_transformation()
    breaks <- axis$get_breaks()
    result$axis <- list(transform = transform$name, ticks = I(transform$inverse(breaks[is.finite(breaks)])))
  }
  if (identical(r$spec$figure$format, "object")) {
    p <- sandhill_compare$kept$plot
    of <- function(g) c(g$gp$col, g$gp$fill, unlist(lapply(c(g$grobs, g$children), of)))
    colours <- of(if (inherits(p, "gtable")) p else ggplot2::ggplotGrob(p))
    fills <- if (inherits(p, "ggplot")) p$scales$get_scales("fill")
    result$drawn <- list(colours = I(unique(toupper(colours))), legend = I(as.character(fills$labels)))
  }
  result
}, error = function(e) list(error = conditionMessage(e))), warning = function(w) {
  if (startsWith(conditionMessage(w), "partial match of ")) stop(w)
}))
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
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&std::fs::read(folder.join("replies.json")).unwrap()).unwrap()
}

fn near(got: f64, want: f64, tolerance: f64) -> bool {
    (got - want).abs() <= tolerance
}

#[test]
fn bars_draw_the_selected_scale_even_with_an_axis_name() {
    let Some(rscript) = common::test_rscript() else {
        return;
    };
    if !common::r_has(&rscript, &["jsonlite", "ggplot2"]) {
        return;
    }
    let rscript = rscript.as_path();
    // GSE52778 airway, FKBP5 raw counts per million, rounded to 3 decimals.
    let dir = common::tempdir().unwrap();
    std::fs::write(
        dir.path().join("fkbp5.tsv"),
        "\tN052611\tN061011\tN080611\tN61311\ntrt\t255.549\t194.574\t178.239\t247.322\nuntrt\t15.030\t8.052\t24.582\t12.598\n",
    )
    .unwrap();
    let mut bars = spec("fkbp5.tsv");
    bars.groups = ["N052611", "N061011", "N080611", "N61311"]
        .map(String::from)
        .to_vec();
    bars.control = Some(bars.groups[0].clone());
    bars.one_row_is = OneRowIs::Sample;
    bars.options.kind = "bars".into();
    bars.options.marks = "none".into();
    bars.options.bar = "sd".into();
    bars.options.axis_name = Some("FKBP5 (CPM)".into());
    bars.figure.as_mut().unwrap().format = "object".into();
    let cases = [
        (None, CompareAs::Differences, "identity"),
        (Some("even"), CompareAs::Differences, "identity"),
        (Some("doubling"), CompareAs::Differences, "log-2"),
        (Some("tenfold"), CompareAs::Differences, "log-10"),
        (None, CompareAs::Ratios, "log-2"),
        (Some("even"), CompareAs::Ratios, "identity"),
    ];
    let requests = cases.map(|(axis, compare_as, _)| {
        let mut spec = bars.clone();
        spec.options.axis = axis.map(String::from);
        spec.compare_as = compare_as;
        QuickRequest::CompareGroups {
            spec: Box::new(spec),
            live: true,
            record: false,
        }
    });
    let replies = run(rscript, dir.path(), &requests);
    assert_eq!(replies.len(), cases.len());
    for ((choice, comparison, expected), reply) in cases.into_iter().zip(replies) {
        let axis = &reply["axis"];
        assert_eq!(
            axis["transform"], expected,
            "{choice:?}, {comparison:?}: {reply}"
        );
        let ticks = axis["ticks"].as_array().unwrap();
        assert!(ticks.len() >= 3, "{axis}");
        let positions: Vec<_> = ticks
            .iter()
            .map(|tick| {
                let value = tick.as_f64().unwrap();
                match expected {
                    "log-2" => value.log2(),
                    "log-10" => value.log10(),
                    _ => value,
                }
            })
            .collect();
        let step = positions[1] - positions[0];
        assert!(
            step > 0.0 && positions.windows(2).all(|v| near(v[1] - v[0], step, 1e-9)),
            "{axis}"
        );
    }
}

#[test]
fn compare_groups_runs_the_drawings_table_and_its_cases() {
    let Some(rscript) = common::test_rscript() else {
        return;
    };
    if !common::r_has(&rscript, &["jsonlite", "ggplot2"]) {
        return;
    }
    let rscript = rscript.as_path();
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    std::fs::create_dir_all(folder.join("tables")).unwrap();
    std::fs::write(folder.join("tables/psa.tsv"), PSA).unwrap();
    // Exp 4 lacks R1881 + Enza.
    std::fs::write(
        folder.join("tables/gap.tsv"),
        PSA.replace("Exp 4\t3.1\t22.9\t10.0", "Exp 4\t3.1\t22.9\t"),
    )
    .unwrap();
    std::fs::write(
        folder.join("tables/nd.tsv"),
        PSA.replace("Exp 3\t3.3\t30.3\t9.0", "Exp 3\t3.3\t30.3\tn.d."),
    )
    .unwrap();
    let request = |spec: CompareSpec| QuickRequest::CompareGroups {
        spec: Box::new(spec),
        live: false,
        record: false,
    };
    let mut gap = spec("tables/gap.tsv");
    gap.figure = None;
    let mut repeats = spec("tables/psa.tsv");
    repeats.one_row_is = OneRowIs::Repeat;
    repeats.figure = None;
    repeats.output = Some("results/stats/psa-repeats".into());
    let mut friedman = spec("tables/psa.tsv");
    friedman.test = Some(GroupTest::Friedman);
    friedman.figure = None;
    friedman.output = Some("results/stats/psa-friedman".into());
    // The "n.d." left out with a reason (Q1101): the test runs without it.
    let mut left_out = spec("tables/nd.tsv");
    left_out.figure = None;
    left_out.output = Some("results/stats/nd-left-out".into());
    left_out.left_out = vec![sandhill_proto::LeftOut {
        row: "Exp 3".into(),
        group: "R1881 + Enza".into(),
        reason: "below what the kit measures".into(),
        measure: None,
        ..Default::default()
    }];
    let replies = run(
        rscript,
        folder,
        &[
            request(spec("tables/psa.tsv")),
            request(gap),
            request(repeats),
            request(spec("tables/nd.tsv")),
            request(friedman),
            request(left_out),
        ],
    );

    // The drawings' result (worked out for docs/design/ui/stats-graphs):
    // ANOVA with the experiment as a block, then Dunnett's.
    let psa = &replies[0];
    let sentence = psa["sentence"].as_str().unwrap();
    assert!(
        sentence.starts_with(
            "R1881 is 24.4 ng/mL above Vehicle (95% interval 17.9 to 30.9, p < 0.0001)."
        ),
        "{sentence}"
    );
    assert!(
        sentence.contains("by this test it cannot be told from Vehicle"),
        "{sentence}"
    );
    let facts: GroupResult = serde_json::from_value(psa["facts"].clone()).unwrap();
    assert!(facts.can_test);
    assert_eq!(
        facts.overall,
        "Among the 3 groups: F(2, 8) = 54.6, p < 0.0001."
    );
    let p: Vec<f64> = facts
        .comparisons
        .iter()
        .map(|c| c.p_adjusted.unwrap())
        .collect();
    assert!(
        near(p[0], 1.585e-5, 0.002e-5) && near(p[1], 0.07699, 0.0001),
        "{p:?}"
    );
    let spread = facts.spread.clone().unwrap();
    assert_eq!(
        (
            spread.largest.as_str(),
            spread.smallest.as_str(),
            spread.alike
        ),
        ("R1881", "Vehicle", false)
    );
    assert!(
        near(spread.sd_ratio, 7.08, 0.01) && near(spread.sd_limit, 3.93, 0.01),
        "{spread:?}"
    );
    assert!(facts.checks.iter().any(|c| c.kind == "spread"
        && c.text.contains(
            "3 groups of 5 that truly vary alike spread more than 3.9 times apart only 1 time in 20"
        )));
    assert!(
        facts.methods.contains("followed by Dunnett") || facts.methods.contains("then Dunnett"),
        "{}",
        facts.methods
    );
    assert!(
        facts.methods.contains("worked out exactly"),
        "{}",
        facts.methods
    );
    assert_eq!(
        psa["figures"][0]["file"],
        "results/figures/psa-by-group.png"
    );
    assert!(folder.join("results/figures/psa-by-group.png").is_file());
    let comparisons =
        std::fs::read_to_string(folder.join("results/stats/psa/comparisons.tsv")).unwrap();
    assert!(comparisons.lines().count() == 3, "{comparisons}");
    assert!(folder.join("results/stats/psa/values.tsv").is_file());

    // Q1152: with nlme in R (the Statistics kit; R's own here) the mixed
    // model keeps Exp 4's other values. Q1102's way, without it, is in
    // stats_phase2_r.rs.
    let gap = &replies[1];
    let gap_facts: GroupResult = serde_json::from_value(gap["facts"].clone()).unwrap();
    assert!(
        gap_facts.checks.iter().any(|c| c.kind == "gap_mixed"
            && c.text.starts_with(
                "Exp 4 has no value for R1881 + Enza. The mixed model uses every value there is"
            )),
        "{:?}",
        gap_facts.checks
    );
    assert!(
        gap["facts"]["left_out_blocks"]
            .as_array()
            .is_none_or(|a| a.is_empty())
    );
    assert!(
        gap_facts.test.starts_with("a mixed model"),
        "{}",
        gap_facts.test
    );
    assert!(
        gap_facts.methods.contains(
            "Exp 4 has no value for R1881 + Enza; the mixed model used every other value"
        ),
        "{}",
        gap_facts.methods
    );

    // Repeats of one sample, with nothing naming the samples: no test.
    let repeats: GroupResult = serde_json::from_value(replies[2]["facts"].clone()).unwrap();
    assert!(!repeats.can_test);
    assert!(
        repeats.why.starts_with("Each group is one sample"),
        "{}",
        repeats.why
    );

    // Q1101: a cell that is not a number is never read as one.
    let nd = replies[3]["error"].as_str().unwrap();
    assert!(
        nd.contains("Exp 3, R1881 + Enza: “n.d.” is not a number"),
        "{nd}"
    );
    // Left out with a reason, it is kept in values.tsv, unused, and named
    // in the methods; Exp 3 then lacks a group, and with nlme in R the
    // mixed model keeps its other values (Q1152).
    let kept: GroupResult = serde_json::from_value(replies[5]["facts"].clone()).unwrap();
    assert!(kept.can_test, "{:?}", replies[5]);
    assert!(
        kept.methods
            .contains("Exp 3, R1881 + Enza (below what the kit measures)"),
        "{}",
        kept.methods
    );
    assert!(
        kept.checks
            .iter()
            .any(|c| c.kind == "gap_mixed"
                && c.text.starts_with("Exp 3 has no value for R1881 + Enza")),
        "{:?}",
        kept.checks
    );
    let values =
        std::fs::read_to_string(folder.join("results/stats/nd-left-out/values.tsv")).unwrap();
    assert!(
        values.contains("Exp 3\tR1881 + Enza\tNA\tFALSE\tbelow what the kit measures"),
        "{values}"
    );

    // Q1103: Friedman's, then the rank sums within each experiment with
    // Holm's: R1881 ranks above Vehicle in all five, R1881 + Enza in the
    // middle; z = 2 / sqrt(3 * 4 / (6 * 5)) and 1 / that.
    let friedman: GroupResult = serde_json::from_value(replies[4]["facts"].clone()).unwrap();
    let p: Vec<f64> = friedman
        .comparisons
        .iter()
        .map(|c| c.p_adjusted.unwrap())
        .collect();
    assert!(
        near(p[0], 0.0031308, 1e-6) && near(p[1], 0.1138463, 1e-6),
        "{p:?}"
    );

    // The script outside Sandhill: stats.R alone, named arguments, the
    // same comparisons.
    std::fs::create_dir_all(folder.join("scripts")).unwrap();
    std::fs::write(
        folder.join("scripts/sandhill-stats.R"),
        sandhill_daemon::quick::compare_script::STATS_R,
    )
    .unwrap();
    std::fs::write(
        folder.join("scripts/psa-compare.R"),
        sandhill_daemon::quick::compare_script::compare_script(
            &spec("tables/psa.tsv"),
            "psa",
            "2026-12-09",
        ),
    )
    .unwrap();
    let out = Command::new(rscript)
        .args(["--vanilla", "scripts/psa-compare.R"])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let again = std::fs::read_to_string(folder.join("results/redrawn/comparisons.tsv")).unwrap();
    assert_eq!(
        again, comparisons,
        "the script's comparisons differ from Sandhill's"
    );
    assert!(folder.join("results/redrawn/psa-by-group.pdf").is_file());

    // Options… that change the figure only (its order, names, ends, the
    // median and the marks below 0.05) leave the test and the words as
    // they were, in Sandhill and in the script.
    let mut figure_only = spec("tables/psa.tsv");
    figure_only.output = Some("results/stats/options".into());
    let o = &mut figure_only.options;
    o.order = "mean_down".into();
    o.names.insert("R1881".into(), "Androgen".into());
    o.axis_from = Some(0.0);
    o.axis_to = Some(60.0);
    o.line_at = Some("median".into());
    o.significant_only = true;
    o.dot_size = "large".into();
    let replies = run(
        rscript,
        folder,
        &[QuickRequest::CompareGroups {
            spec: Box::new(figure_only.clone()),
            live: false,
            record: false,
        }],
    );
    let r: GroupResult = serde_json::from_value(replies[0]["facts"].clone()).unwrap();
    assert!(r.can_test, "{:?}", replies[0]);
    assert_eq!(
        std::fs::read_to_string(folder.join("results/stats/options/comparisons.tsv")).unwrap(),
        comparisons,
        "a figure's options changed the comparisons"
    );
    assert!(
        r.methods.contains("the median and the quartiles"),
        "{}",
        r.methods
    );
    std::fs::write(
        folder.join("scripts/psa-options.R"),
        sandhill_daemon::quick::compare_script::compare_script(
            &figure_only,
            "psa-options",
            "2026-12-09",
        ),
    )
    .unwrap();
    let out = Command::new(rscript)
        .args(["--vanilla", "scripts/psa-options.R"])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        folder
            .join("results/redrawn/psa-options-by-group.pdf")
            .is_file()
    );

    // A table read from its file (a CSV beside the session's own, as Add
    // Table… links one): the same comparisons as the typed table's.
    std::fs::write(folder.join("psa-read.csv"), PSA.replace('\t', ",")).unwrap();
    let mut read_in = spec("psa-read.csv");
    read_in.output = Some("results/stats/read".into());
    read_in.figure = None;
    let replies = run(
        rscript,
        folder,
        &[QuickRequest::CompareGroups {
            spec: Box::new(read_in),
            live: false,
            record: false,
        }],
    );
    let r: GroupResult = serde_json::from_value(replies[0]["facts"].clone()).unwrap();
    assert!(r.can_test, "{:?}", replies[0]);
    assert_eq!(
        std::fs::read_to_string(folder.join("results/stats/read/comparisons.tsv")).unwrap(),
        comparisons,
        "the CSV's comparisons differ from the typed table's"
    );

    // Chosen pairs with Bonferroni's, in Sandhill and in the script.
    let mut chosen = spec("tables/psa.tsv");
    chosen.compare = CompareWith::Pairs;
    chosen.control = None;
    chosen.pairs = vec![
        ["Vehicle".into(), "R1881".into()],
        ["R1881".into(), "R1881 + Enza".into()],
    ];
    chosen.correction = Some("bonferroni".into());
    chosen.output = Some("results/stats/chosen".into());
    let replies = run(
        rscript,
        folder,
        &[QuickRequest::CompareGroups {
            spec: Box::new(chosen.clone()),
            live: false,
            record: false,
        }],
    );
    let r: GroupResult = serde_json::from_value(replies[0]["facts"].clone()).unwrap();
    assert!(r.can_test, "{:?}", replies[0]);
    let names: Vec<&str> = r
        .comparisons
        .iter()
        .map(|c| c.comparison.as_str())
        .collect();
    assert_eq!(names, ["R1881 - Vehicle", "R1881 + Enza - R1881"]);
    for c in &r.comparisons {
        assert_eq!(c.correction, "bonferroni");
        let (p, adjusted) = (c.p.unwrap(), c.p_adjusted.unwrap());
        assert!(near(adjusted, (2.0 * p).min(1.0), 1e-12), "{c:?}");
    }
    assert!(
        r.test
            .ends_with("the chosen pairs with Bonferroni's adjustment"),
        "{}",
        r.test
    );
    let chosen_tsv =
        std::fs::read_to_string(folder.join("results/stats/chosen/comparisons.tsv")).unwrap();
    std::fs::write(
        folder.join("scripts/psa-chosen.R"),
        sandhill_daemon::quick::compare_script::compare_script(&chosen, "psa-chosen", "2026-12-09"),
    )
    .unwrap();
    let out = Command::new(rscript)
        .args(["--vanilla", "scripts/psa-chosen.R"])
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
        chosen_tsv,
        "the script's chosen pairs differ from Sandhill's"
    );
}

/// The colours picked in Options… go by the groups' names, in every kind of
/// figure: one picked is that group's; a group added since, which has none,
/// takes Sandhill's for its place, and one that is gone takes no part. A
/// table of counts colours its outcomes. The names typed there are the
/// legend's too.
#[test]
fn a_figures_colours_and_names_are_its_groups_own() {
    let Some(rscript) = common::test_rscript() else {
        return;
    };
    if !common::r_has(&rscript, &["jsonlite", "ggplot2", "patchwork", "survival"]) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    std::fs::create_dir_all(folder.join("tables")).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/left-out.json");
    let cases: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(fixture).unwrap()).unwrap();
    let mut asked: Vec<(String, CompareSpec, &str)> = [
        ("groups side by side", "#4DBBD5"),
        ("two things varied", "#4DBBD5"),
        ("several measures", "#4DBBD5"),
        ("times read as groups", "#4DBBD5"),
        ("time to an event", "#4DBBD5"),
        ("a curve, X in the first column", ""),
        ("two measures, a line", ""),
    ]
    .into_iter()
    .map(|(name, second)| {
        let case = cases.iter().find(|c| c["name"] == name).expect(name);
        let mut spec: CompareSpec = serde_json::from_value(case["spec"].clone()).unwrap();
        spec.table = format!(
            "tables/{}.tsv",
            name.replace(|c: char| !c.is_alphabetic(), "-")
        );
        std::fs::write(folder.join(&spec.table), case["table"].as_str().unwrap()).unwrap();
        (name.to_string(), spec, second)
    })
    .collect();
    let mut counts = spec("tables/kras.tsv");
    let table = "\tResponded\tDid not respond\nwild-type\t11\t5\nmutant\t2\t12\n";
    std::fs::write(folder.join(&counts.table), table).unwrap();
    counts.groups = vec!["Responded".into(), "Did not respond".into()];
    counts.control = None;
    counts.counts = Some(sandhill_proto::CountsSpec {
        each_is: Some(sandhill_proto::CountIs::Person),
        control: Some("wild-type".into()),
        ..Default::default()
    });
    asked.push(("counts".into(), counts, "#D9D9D9"));
    let (scripts, stem) = (folder.join("scripts"), |i: usize| format!("figure-{i}"));
    std::fs::create_dir_all(&scripts).unwrap();
    let stats = sandhill_daemon::quick::compare_script::STATS_R;
    std::fs::write(scripts.join("sandhill-stats.R"), stats).unwrap();
    let requests: Vec<QuickRequest> = asked
        .iter()
        .enumerate()
        .map(|(i, (_, spec, _))| {
            let mut spec = spec.clone();
            let mut colours = [(spec.groups[0].clone(), "#123456".to_string())].to_vec();
            colours.push(("Gone".into(), "#654321".into()));
            spec.options.colours = colours.into_iter().collect();
            spec.options.names = [(spec.groups[0].clone(), "The first".to_string())].into();
            let mut figure = self::spec("").figure.unwrap();
            figure.file = format!("results/figures/{}.png", stem(i));
            spec.figure = Some(figure);
            // The script that Sandhill writes draws the same.
            let script = sandhill_daemon::quick::compare_script::compare_script(
                &spec,
                &stem(i),
                "2026-12-26",
            );
            assert!(script.contains("\"#123456\""), "{script}");
            std::fs::write(scripts.join(format!("{}.R", stem(i))), script).unwrap();
            spec.figure.as_mut().unwrap().format = "object".into();
            QuickRequest::CompareGroups {
                spec: Box::new(spec),
                live: false,
                record: false,
            }
        })
        .collect();
    let replies = run(&rscript, folder, &requests);
    for ((name, _, second), reply) in asked.iter().zip(&replies) {
        let drawn: Vec<&str> = reply["drawn"]["colours"]
            .as_array()
            .unwrap_or_else(|| panic!("{name}: {reply}"))
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(drawn.contains(&"#123456"), "{name}: {drawn:?}");
        assert!(
            second.is_empty() || drawn.contains(second),
            "{name}: {drawn:?}"
        );
        assert!(!drawn.contains(&"#654321"), "{name}: {drawn:?}");
        assert!(!drawn.contains(&"#7F7F7F"), "{name}: {drawn:?}");
        if name == "two things varied" {
            let legend = serde_json::json!(["The first", "R1881"]);
            assert_eq!(reply["drawn"]["legend"], legend, "{name}");
        }
    }
    let all = r#"for (f in Sys.glob("scripts/figure-*.R")) tryCatch(source(f, local = new.env()),
  error = function(e) stop(f, ": ", conditionMessage(e)))"#;
    let out = Command::new(&rscript)
        .args(["--vanilla", "-e", all])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Several measures in one table (Q1129, Q1130), read from a CSV as Add
/// Table… links one: the known answers written before the engine
/// (`tests/fixtures/stats-several-measures.json`, from the approved
/// drawing's own Python), the adjustment across the measures as R's own
/// `p.adjust` gives it, each measure the same as the table of that
/// measure alone, a cell left out by its line and measure, and the script
/// outside Sandhill giving the same comparisons.
#[test]
fn several_measures_meet_the_known_answers() {
    let Some(rscript) = common::test_rscript() else {
        return;
    };
    if !common::r_has(&rscript, &["jsonlite", "ggplot2"]) {
        return;
    }
    let rscript = rscript.as_path();
    let fixture: Value = serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/stats-several-measures.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| match x {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .collect()
    };
    for case in fixture["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        let columns = strings(&case["columns"]);
        let mut csv = columns.join(",") + "\n";
        for row in case["rows"].as_array().unwrap() {
            csv += &(strings(row).join(",") + "\n");
        }
        let file = format!("{id}.csv");
        std::fs::write(folder.join(&file), &csv).unwrap();
        let design = &case["design"];
        let measures = strings(&design["measures"]);
        let mut several = spec(&file);
        several.groups = strings(&design["groups"]);
        several.control = Some(design["control"].as_str().unwrap().into());
        several.row_names = false;
        several.compare_as = CompareAs::Ratios;
        several.measures = measures.clone();
        several.group_column = Some("Group".into());
        several.block_column = Some("Experiment".into());
        several.output = Some(format!("results/stats/{id}"));
        several.figure.as_mut().unwrap().file = format!("results/figures/{id}-by-group.png");
        let replies = run(
            rscript,
            folder,
            &[QuickRequest::CompareGroups {
                spec: Box::new(several.clone()),
                live: false,
                record: false,
            }],
        );
        let r: GroupResult = serde_json::from_value(replies[0]["facts"].clone()).unwrap();
        assert!(r.can_test, "{id}: {:?}", replies[0]);
        assert_eq!(
            r.comparisons.len(),
            case["answers"].as_array().unwrap().len(),
            "{id}"
        );
        for a in case["answers"].as_array().unwrap() {
            let (m, name) = (
                a["measure"].as_str().unwrap(),
                a["comparison"].as_str().unwrap(),
            );
            let c = r
                .comparisons
                .iter()
                .find(|c| c.measure.as_deref() == Some(m) && c.comparison == name)
                .unwrap_or_else(|| panic!("{id}: no {m} {name}"));
            let rel = |got: f64, want: &Value| {
                let want = want.as_f64().unwrap();
                (got - want).abs() / want.abs().max(1e-300)
            };
            // build.py's Simpson's rule: the intervals to about 1e-3, the
            // p to about 1e-4 (relative below that).
            assert!(
                rel(c.estimate.unwrap(), &a["ratio"]) < 1e-6,
                "{id} {m} {name} ratio"
            );
            assert!(
                rel(c.ci_low.unwrap(), &a["ci_low"]) < 1e-3,
                "{id} {m} {name} low"
            );
            assert!(
                rel(c.ci_high.unwrap(), &a["ci_high"]) < 1e-3,
                "{id} {m} {name} high"
            );
            for (got, want) in [
                (c.p_adjusted, &a["p_adjusted"]),
                (c.p_across, &a["p_across"]),
            ] {
                let (got, want) = (got.unwrap(), want.as_f64().unwrap());
                assert!(
                    (got - want).abs() <= 1e-4 * want.max(1e-3),
                    "{id} {m} {name}: {got} against {want}"
                );
            }
        }
        // The adjustment across the measures as R's own p.adjust gives it,
        // from the p each comparison has inside its measure (Q1132's check).
        let method = if measures.len() >= 10 { "BH" } else { "holm" };
        let inside: Vec<String> = r
            .comparisons
            .iter()
            .map(|c| format!("{:.17e}", c.p_adjusted.unwrap()))
            .collect();
        let out = Command::new(rscript)
            .args([
                "--vanilla",
                "-e",
                &format!(
                    "cat(sprintf('%.17e', p.adjust(c({}), '{method}')), sep = '\\n')",
                    inside.join(",")
                ),
            ])
            .output()
            .unwrap();
        let by_r: Vec<f64> = String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(|l| l.trim().parse().unwrap())
            .collect();
        assert_eq!(by_r.len(), r.comparisons.len(), "{id}");
        for (c, want) in r.comparisons.iter().zip(by_r) {
            assert!(
                near(c.p_across.unwrap(), want, 1e-12 * want.max(1e-300)),
                "{id} {:?} {}: {:?} against R's p.adjust {want}",
                c.measure,
                c.comparison,
                c.p_across
            );
        }
        let tsv =
            std::fs::read_to_string(folder.join(format!("results/stats/{id}/comparisons.tsv")))
                .unwrap();
        let head = tsv.lines().next().unwrap();
        assert!(
            head.starts_with("measure\t") && head.contains("p_across"),
            "{head}"
        );
        assert!(
            folder
                .join(format!("results/figures/{id}-by-group.png"))
                .is_file()
        );
        if id != "cytokines-holm" {
            assert!(
                r.test
                    .ends_with("Benjamini and Hochberg's across the measures"),
                "{}",
                r.test
            );
            continue;
        }
        assert!(r.test.ends_with("Holm's across the measures"), "{}", r.test);
        assert!(
            r.methods
                .contains("adjusted across the measures with Holm's method"),
            "{}",
            r.methods
        );

        // Each measure as the table of that measure alone would give it.
        for m in &measures {
            let at = columns.iter().position(|c| c == m).unwrap();
            let rows = case["rows"].as_array().unwrap();
            let groups = strings(&design["groups"]);
            let mut wide = format!("\t{}\n", groups.join("\t"));
            for e in rows.chunks(groups.len()) {
                let cells: Vec<String> = e.iter().map(|r| strings(r)[at].clone()).collect();
                wide += &format!("{}\t{}\n", strings(&e[0])[0], cells.join("\t"));
            }
            let stem = format!("one-{}", m.replace('β', "b"));
            std::fs::create_dir_all(folder.join("tables")).unwrap();
            std::fs::write(folder.join(format!("tables/{stem}.tsv")), wide).unwrap();
            let mut one = spec(&format!("tables/{stem}.tsv"));
            one.groups = groups.clone();
            one.control = several.control.clone();
            one.compare_as = CompareAs::Ratios;
            one.figure = None;
            let replies = run(
                rscript,
                folder,
                &[QuickRequest::CompareGroups {
                    spec: Box::new(one),
                    live: false,
                    record: false,
                }],
            );
            let alone: GroupResult = serde_json::from_value(replies[0]["facts"].clone()).unwrap();
            for c in r
                .comparisons
                .iter()
                .filter(|c| c.measure.as_deref() == Some(m))
            {
                let a = alone
                    .comparisons
                    .iter()
                    .find(|a| a.comparison == c.comparison)
                    .unwrap();
                assert!(
                    near(c.p_adjusted.unwrap(), a.p_adjusted.unwrap(), 1e-12),
                    "{m}"
                );
                assert!(near(c.estimate.unwrap(), a.estimate.unwrap(), 1e-12), "{m}");
            }
        }

        // A cell that isn't a number stops the test; left out by its line
        // and measure, the test runs without it and says so.
        let nd = csv.replacen(",25.2,", ",n.d.,", 1);
        std::fs::write(folder.join("nd.csv"), &nd).unwrap();
        let mut with_nd = several.clone();
        with_nd.table = "nd.csv".into();
        with_nd.output = Some("results/stats/nd".into());
        with_nd.figure = None;
        let replies = run(
            rscript,
            folder,
            &[QuickRequest::CompareGroups {
                spec: Box::new(with_nd.clone()),
                live: false,
                record: false,
            }],
        );
        let error = replies[0]["error"].as_str().unwrap_or_default();
        assert!(
            error.contains("IL-6") && error.contains("n.d."),
            "{:?}",
            replies[0]
        );
        with_nd.left_out = vec![LeftOut {
            row: "3".into(),
            group: "LPS + Dex".into(),
            reason: "below the kit's range".into(),
            measure: Some("IL-6".into()),
            ..Default::default()
        }];
        let replies = run(
            rscript,
            folder,
            &[QuickRequest::CompareGroups {
                spec: Box::new(with_nd.clone()),
                live: false,
                record: false,
            }],
        );
        let r_nd: GroupResult = serde_json::from_value(replies[0]["facts"].clone()).unwrap();
        assert!(r_nd.can_test, "{:?}", replies[0]);
        assert!(
            r_nd.methods
                .contains("Exp 1, LPS + Dex, IL-6 (below the kit's range)"),
            "{}",
            r_nd.methods
        );

        // The script outside Sandhill: the same comparisons.
        std::fs::create_dir_all(folder.join("scripts")).unwrap();
        std::fs::write(
            folder.join("scripts/sandhill-stats.R"),
            sandhill_daemon::quick::compare_script::STATS_R,
        )
        .unwrap();
        std::fs::write(
            folder.join("scripts/several.R"),
            sandhill_daemon::quick::compare_script::compare_script(
                &several,
                "several",
                "2026-12-09",
            ),
        )
        .unwrap();
        let out = Command::new(rscript)
            .args(["--vanilla", "scripts/several.R"])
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
        // Its PDF draws every letter of the measures' names (IL-1β).
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!stderr.contains("conversion failure"), "{stderr}");
        assert!(
            folder
                .join("results/redrawn/several-by-group.pdf")
                .is_file()
        );

        // The same table pasted into New Table…: the app writes it as
        // tables/<name>.tsv, tab-separated, the experiment's column first
        // (its name over the grid's first column), and reads it with
        // row_names false; the comparisons are the file's.
        std::fs::create_dir_all(folder.join("tables")).unwrap();
        std::fs::write(folder.join("tables/pasted.tsv"), csv.replace(',', "\t")).unwrap();
        let mut pasted = several.clone();
        pasted.table = "tables/pasted.tsv".into();
        pasted.output = Some("results/stats/pasted".into());
        pasted.figure.as_mut().unwrap().file = "results/figures/pasted-by-group.png".into();
        let replies = run(
            rscript,
            folder,
            &[QuickRequest::CompareGroups {
                spec: Box::new(pasted),
                live: false,
                record: false,
            }],
        );
        let r: GroupResult = serde_json::from_value(replies[0]["facts"].clone()).unwrap();
        assert!(r.can_test, "pasted: {:?}", replies[0]);
        assert_eq!(
            std::fs::read_to_string(folder.join("results/stats/pasted/comparisons.tsv")).unwrap(),
            tsv,
            "a pasted table's comparisons differ from its file's"
        );
    }
}
