//! Phase 5 of the statistics engine (`docs/design/stats-graphs-plan.md`):
//! the figure page, survival in matched pairs, and tables read another way
//! as groups, run in a real R.
//!
//! The known answers (`tests/fixtures/stats-phase4-answers.json`,
//! `freireich.stratified`) were written before the engine: Freireich's
//! trial in its 21 pairs, the log-rank test and Cox's and Mantel–Haenszel's
//! hazard ratios inside each pair, from R's survival. The page's check is
//! the plan's (section 9): four panels on a page 183 mm wide, saved as a
//! PDF, every word's size read back from the PDF: 7 pt, each letter 8 pt.
//! Skips with a message unless `SANDHILL_TEST_RSCRIPT` names an isolated R
//! with jsonlite, survival, ggplot2 and patchwork.

use crate::common;

use std::io::Read;
use std::path::Path;
use std::process::Command;

use sandhill_proto::{
    AsGroups, CompareAs, CompareFigure, CompareSpec, CompareWith, FigurePageSpec,
    GroupFigureOptions, GroupResult, OneRowIs, PageLetters, PagePanel, PageResult, QuickRequest,
};

#[track_caller]
fn rscript() -> Option<std::path::PathBuf> {
    common::test_rscript()
        .filter(|r| common::r_has(r, &["jsonlite", "ggplot2", "survival", "patchwork"]))
}

fn fixture() -> serde_json::Value {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/stats-phase4-answers.json");
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}

fn spec_for(table: &str, figure: &str) -> CompareSpec {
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
        xy: None,
        survival: None,
        counts: None,
        as_groups: None,
    }
}

/// Runs each request as the app sends it (resolved, through quick.R's
/// `sandhill_quick`) in `folder`; gives back each reply.
pub(crate) fn run_requests(
    rscript: &Path,
    folder: &Path,
    requests: &[QuickRequest],
) -> Vec<serde_json::Value> {
    std::fs::write(folder.join("quick.R"), sandhill_daemon::quick::run::SCRIPT).unwrap();
    let resolved: Vec<serde_json::Value> = requests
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
    serde_json::from_slice(&std::fs::read(folder.join("replies.json")).unwrap()).unwrap()
}

fn compare(rscript: &Path, folder: &Path, spec: &CompareSpec) -> GroupResult {
    let reply = run_requests(
        rscript,
        folder,
        &[QuickRequest::CompareGroups {
            spec: Box::new(spec.clone()),
            live: false,
            record: false,
        }],
    )
    .remove(0);
    serde_json::from_value(reply["facts"].clone()).unwrap_or_else(|e| panic!("{e}: {reply}"))
}

/// Runs `spec`'s script (Script and Methods…) in `folder` and gives back
/// `results/redrawn/<table>` for each of `tables`.
pub(crate) fn script_tables(
    rscript: &Path,
    folder: &Path,
    script: &str,
    stem: &str,
    tables: &[&str],
) -> Vec<String> {
    std::fs::create_dir_all(folder.join("scripts")).unwrap();
    std::fs::write(
        folder.join("scripts/sandhill-stats.R"),
        sandhill_daemon::quick::compare_script::STATS_R,
    )
    .unwrap();
    std::fs::write(folder.join(format!("scripts/{stem}.R")), script).unwrap();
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
    tables
        .iter()
        .map(|t| {
            std::fs::read_to_string(folder.join(format!("results/redrawn/{t}")))
                .unwrap_or_else(|e| panic!("{t}: {e}"))
        })
        .collect()
}

fn freireich_table(f: &serde_json::Value, with_pairs: bool) -> String {
    let mut text = String::from(if with_pairs {
        "Pair\tWeeks\tRelapsed\tTreatment\n"
    } else {
        "\tWeeks\tRelapsed\tTreatment\n"
    });
    for i in 0..f["time"].as_array().unwrap().len() {
        let first = if with_pairs {
            f["pair"][i].to_string()
        } else {
            format!("Patient {}", i + 1)
        };
        text.push_str(&format!(
            "{first}\t{}\t{}\t{}\n",
            f["time"][i],
            f["event"][i],
            f["group"][i].as_str().unwrap()
        ));
    }
    text
}

fn survival_spec(table: &str, figure: &str, pairs: bool) -> CompareSpec {
    use sandhill_proto::{HazardMethod, SurvivalSpec, SurvivalTest};
    let mut spec = spec_for(table, figure);
    spec.row_names = !pairs;
    spec.survival = Some(SurvivalSpec {
        time_column: 1,
        event_column: 2,
        event_value: "1".into(),
        group_column: Some(3),
        names_column: if pairs { None } else { Some(0) },
        groups: vec!["6-MP".into(), "Placebo".into()],
        test: if pairs {
            SurvivalTest::Stratified
        } else {
            SurvivalTest::Logrank
        },
        hazard: HazardMethod::Cox,
        strata_column: pairs.then_some(0),
        strata_name: pairs.then(|| "Pair".into()),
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
    spec
}

/// Freireich's trial as it was run, in 21 pairs (Q1213): the log-rank test
/// and Cox's model inside each pair meet the known answers, the sentence
/// says the pairs, and the script gives the same comparison.
#[test]
fn survival_in_pairs_meets_the_known_answers_as_a_request_and_as_its_script() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    let k = fixture();
    let f = &k["freireich"];
    let st = &f["stratified"];
    std::fs::create_dir_all(folder.join("tables")).unwrap();
    std::fs::write(
        folder.join("tables/remission.tsv"),
        freireich_table(f, true),
    )
    .unwrap();
    let spec = survival_spec(
        "tables/remission.tsv",
        "results/figures/remission-survival.png",
        true,
    );
    let r = compare(&rscript, folder, &spec);
    let sv = r.survival.expect("a survival result");
    assert_eq!(r.test, "Log-rank, stratified");
    let p = &sv.pairs[0];
    assert_eq!((p.group.as_str(), p.against.as_str()), ("Placebo", "6-MP"));
    let rel = |a: f64, b: &serde_json::Value| {
        (a - b.as_f64().unwrap()).abs() <= 1e-6 * b.as_f64().unwrap().abs()
    };
    let hr = &st["hazard_ratio"];
    assert!(
        rel(p.hazard_ratio.unwrap(), &hr["estimate"])
            && rel(p.low.unwrap(), &hr["low"])
            && rel(p.high.unwrap(), &hr["high"]),
        "{p:?}"
    );
    assert!(
        (p.statistic.unwrap() - st["chisq"].as_f64().unwrap()).abs() < 0.05,
        "{p:?}"
    );
    assert!(
        (p.p.unwrap() - st["p"].as_f64().unwrap()).abs() < 0.0005,
        "{p:?}"
    );
    let sentence = r
        .comparisons
        .first()
        .map(|c| c.sentence.clone())
        .unwrap_or_default();
    let said = format!("{} {}", sentence, r.methods);
    assert!(
        r.why.is_empty() && said.contains("stratified by pair"),
        "{said}"
    );
    let checks: Vec<&str> = r.checks.iter().map(|c| c.text.as_str()).collect();
    assert!(
        checks
            .iter()
            .any(|c| c
                .starts_with("21 pairs, each with one person on 6-MP and one on placebo (Pair)"))
            && checks
                .iter()
                .any(|c| c.contains("Not counting the pairs, the log-rank test gives 16.8"))
            && checks
                .iter()
                .any(|c| c.contains("Every pair says which relapsed first")
                    && c.contains("18 on placebo, 3 on 6-MP")),
        "{checks:?}"
    );
    assert!(r.checks.iter().all(|c| c.level == "ok"), "{:?}", r.checks);

    // Mantel–Haenszel's, inside each pair too.
    let mut mh = spec.clone();
    mh.survival.as_mut().unwrap().hazard = sandhill_proto::HazardMethod::MantelHaenszel;
    let r = compare(&rscript, folder, &mh);
    let p = &r.survival.unwrap().pairs[0];
    let m = &st["mantel_haenszel"];
    assert!(
        rel(p.hazard_ratio.unwrap(), &m["estimate"]) && rel(p.low.unwrap(), &m["low"]),
        "{p:?}"
    );
    assert!(
        rel(p.cox.unwrap(), &hr["estimate"]),
        "Cox's beside it: {p:?}"
    );

    // The script gives the same comparison.
    let saved =
        std::fs::read_to_string(folder.join("results/stats/remission/comparisons.tsv")).unwrap();
    let _ = compare(&rscript, folder, &spec);
    let saved_cox =
        std::fs::read_to_string(folder.join("results/stats/remission/comparisons.tsv")).unwrap();
    assert_ne!(saved, saved_cox, "Mantel–Haenszel's and Cox's differ");
    let script =
        sandhill_daemon::quick::compare_script::compare_script(&spec, "remission", "2026-12-10");
    let again = script_tables(&rscript, folder, &script, "remission", &["comparisons.tsv"]);
    assert_eq!(
        again[0], saved_cox,
        "the script's comparison differs from Sandhill's"
    );
}

/// The sentence of a paired survival result, for the app's page.
#[test]
fn survival_in_pairs_is_said_inside_each_pair() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    let k = fixture();
    std::fs::create_dir_all(folder.join("tables")).unwrap();
    std::fs::write(
        folder.join("tables/remission.tsv"),
        freireich_table(&k["freireich"], true),
    )
    .unwrap();
    let spec = survival_spec(
        "tables/remission.tsv",
        "results/figures/remission-survival.png",
        true,
    );
    let reply = run_requests(
        &rscript,
        folder,
        &[QuickRequest::CompareGroups {
            spec: Box::new(spec),
            live: false,
            record: false,
        }],
    )
    .remove(0);
    let sentence = reply["sentence"].as_str().unwrap_or_default();
    assert!(
        sentence.starts_with(
            "Inside each pair, the person on placebo relapsed 6.0 times as fast as the one on 6-MP"
        ) && sentence.contains("log-rank stratified by pair, p = 0.001")
            && sentence.ends_with(
                "in 18 of the 21 pairs the person on placebo relapsed first, in 3 the one on 6-MP."
            ),
        "{sentence}"
    );
}

/// X and Y picked as groups (Q1212): the table turned, each dose a group,
/// gives what the same numbers typed as groups side by side give; its
/// script carries the turn.
#[test]
fn a_dose_table_turned_gives_what_the_same_numbers_typed_as_groups_give() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    std::fs::create_dir_all(folder.join("tables")).unwrap();
    std::fs::write(
        folder.join("tables/viability-4.tsv"),
        "Cetuximab (µg/mL)\tExp 1\tExp 2\tExp 3\n0\t98.4\t102.1\t99.5\n0.1\t91.2\t95.4\t88.7\n1\t62.5\t70.1\t58.9\n10\t31.8\t40.2\t35.5\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("tables/typed.tsv"),
        "\t0\t0.1\t1\t10\nExp 1\t98.4\t91.2\t62.5\t31.8\nExp 2\t102.1\t95.4\t70.1\t40.2\nExp 3\t99.5\t88.7\t58.9\t35.5\n",
    )
    .unwrap();
    let mut turned = spec_for(
        "tables/viability-4.tsv",
        "results/figures/viability-4-by-group.png",
    );
    turned.as_groups = Some(AsGroups::Rows);
    turned.one_row_is = OneRowIs::Experiment;
    turned.control = Some("0".into());
    turned.values_name = Some("Viability".into());
    let mut typed = turned.clone();
    typed.table = "tables/typed.tsv".into();
    typed.as_groups = None;
    typed.figure.as_mut().unwrap().file = "results/figures/typed-by-group.png".into();
    let a = compare(&rscript, folder, &turned);
    let b = compare(&rscript, folder, &typed);
    assert!(a.why.is_empty() && !a.comparisons.is_empty(), "{a:?}");
    assert_eq!(a.comparisons, b.comparisons);
    assert_eq!(a.test, b.test);
    let groups: Vec<&str> = a.comparisons.iter().map(|c| c.group.as_str()).collect();
    assert_eq!(groups, ["0.1", "1", "10"]);
    let saved =
        std::fs::read_to_string(folder.join("results/stats/viability-4/comparisons.tsv")).unwrap();
    let script = sandhill_daemon::quick::compare_script::compare_script(
        &turned,
        "viability-4",
        "2026-12-10",
    );
    assert!(script.contains("as_groups = \"rows\""), "{script}");
    let again = script_tables(
        &rscript,
        folder,
        &script,
        "viability-4",
        &["comparisons.tsv"],
    );
    assert_eq!(again[0], saved);

    // As the app writes a table typed with X in a column of its own: the
    // rows' numbers first, then X, then the repeats (`Grid::tsv`).
    std::fs::write(
        folder.join("tables/viability-typed.tsv"),
        "\tCetuximab (µg/mL)\tExp 1\tExp 2\tExp 3\n1\t0\t98.4\t102.1\t99.5\n2\t0.1\t91.2\t95.4\t88.7\n3\t1\t62.5\t70.1\t58.9\n4\t10\t31.8\t40.2\t35.5\n",
    )
    .unwrap();
    let mut app = turned.clone();
    app.table = "tables/viability-typed.tsv".into();
    app.groups = vec!["0".into(), "0.1".into(), "1".into(), "10".into()];
    app.figure.as_mut().unwrap().file = "results/figures/viability-typed-by-group.png".into();
    let c = compare(&rscript, folder, &app);
    assert!(c.why.is_empty(), "{c:?}");
    assert_eq!(c.comparisons, b.comparisons);
}

/// Time to an event picked as groups (Q1212): the weeks compared by
/// treatment, with a warning first that the 12 people still followed are
/// miscounted.
#[test]
fn times_compared_as_groups_warn_that_the_people_still_followed_are_miscounted() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    let k = fixture();
    std::fs::create_dir_all(folder.join("tables")).unwrap();
    std::fs::write(
        folder.join("tables/remission.tsv"),
        freireich_table(&k["freireich"], false),
    )
    .unwrap();
    let mut spec = spec_for(
        "tables/remission.tsv",
        "results/figures/remission-by-group.png",
    );
    spec.as_groups = Some(AsGroups::Times {
        value: "Weeks".into(),
        group: "Treatment".into(),
        event: "Relapsed".into(),
        event_value: "1".into(),
    });
    spec.groups = vec!["6-MP".into(), "Placebo".into()];
    spec.values_name = Some("Weeks".into());
    let r = compare(&rscript, folder, &spec);
    assert!(r.why.is_empty() && r.comparisons.len() == 1, "{r:?}");
    let first = &r.checks[0];
    assert_eq!(first.level, "warn");
    assert!(
        first
            .text
            .starts_with("12 of the 42 were still followed when last seen (Relapsed not 1)"),
        "{first:?}"
    );
    let script =
        sandhill_daemon::quick::compare_script::compare_script(&spec, "remission", "2026-12-10");
    let saved =
        std::fs::read_to_string(folder.join("results/stats/remission/comparisons.tsv")).unwrap();
    let again = script_tables(&rscript, folder, &script, "remission", &["comparisons.tsv"]);
    assert_eq!(again[0], saved);
}

// ---------------------------------------------------------------- the figure page

/// Every word drawn in a PDF with its size in points, read from the page's
/// content streams: the text matrix's scale times the font's size, times
/// the page's own scale. Cairo writes each word as `a b c d e f Tm`, `/f 1
/// Tf`, `(…) Tj`.
/// Each word's size in points and its text, and the page's width and
/// height in points.
type Words = (Vec<(f64, String)>, Option<(f64, f64)>);

fn pdf_words(pdf: &[u8]) -> Words {
    let mut streams = Vec::new();
    let mut at = 0;
    while let Some(i) = find(&pdf[at..], b"stream") {
        let start = at + i + 6;
        let start = start + if pdf.get(start) == Some(&b'\r') { 2 } else { 1 };
        let Some(len) = find(&pdf[start..], b"endstream") else {
            break;
        };
        let head_from = pdf[..at + i].len().saturating_sub(400);
        let head = &pdf[head_from..at + i];
        let raw = &pdf[start..start + len];
        let mut body = raw.to_vec();
        if find(head, b"FlateDecode").is_some() {
            let mut out = Vec::new();
            if flate2::read::ZlibDecoder::new(raw)
                .read_to_end(&mut out)
                .is_ok()
            {
                body = out;
            }
        }
        streams.push(body);
        at = start + len + 9;
    }
    let mut media = None;
    let mut words = Vec::new();
    for body in std::iter::once(pdf.to_vec()).chain(streams.iter().cloned()) {
        let text = String::from_utf8_lossy(&body).into_owned();
        if let (None, Some(i)) = (media, text.find("/MediaBox")) {
            let nums: Vec<f64> = text[i + 9..]
                .trim_start_matches([' ', '['])
                .split(']')
                .next()
                .unwrap_or("")
                .split_whitespace()
                .filter_map(|n| n.parse().ok())
                .collect();
            if nums.len() == 4 {
                media = Some((nums[2] - nums[0], nums[3] - nums[1]));
            }
        }
        if !text.contains("BT") {
            continue;
        }
        let mut stack: Vec<f64> = Vec::new();
        let (mut tf, mut tm, mut ctm) = (1.0f64, 1.0f64, 1.0f64);
        let mut saved = Vec::new();
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        let mut string = String::new();
        while i < chars.len() {
            let c = chars[i];
            if c == '(' {
                let mut depth = 1;
                let mut s = String::new();
                i += 1;
                while i < chars.len() && depth > 0 {
                    match chars[i] {
                        '\\' => {
                            i += 1;
                            if i < chars.len() {
                                s.push(chars[i]);
                            }
                        }
                        '(' => {
                            depth += 1;
                            s.push('(');
                        }
                        ')' => {
                            depth -= 1;
                            if depth > 0 {
                                s.push(')');
                            }
                        }
                        ch => s.push(ch),
                    }
                    i += 1;
                }
                string.push_str(&s);
                continue;
            }
            // (A `)` alone: packed bytes, read as if they were text.)
            if c.is_whitespace() || "[])".contains(c) {
                i += 1;
                continue;
            }
            let from = i;
            while i < chars.len() && !chars[i].is_whitespace() && !"[]()".contains(chars[i]) {
                i += 1;
            }
            let token: String = chars[from..i].iter().collect();
            if let Ok(n) = token.parse::<f64>() {
                stack.push(n);
                continue;
            }
            match token.as_str() {
                "q" => saved.push(ctm),
                "Q" => ctm = saved.pop().unwrap_or(1.0),
                "cm" if stack.len() >= 6 => {
                    let n = stack.len();
                    let (a, b, c, d) = (stack[n - 6], stack[n - 5], stack[n - 4], stack[n - 3]);
                    ctm *= (a * d - b * c).abs().sqrt();
                }
                "Tf" if !stack.is_empty() => tf = *stack.last().unwrap(),
                "Tm" if stack.len() >= 6 => {
                    let n = stack.len();
                    tm = (stack[n - 6].powi(2) + stack[n - 5].powi(2)).sqrt();
                }
                "Tj" | "TJ" | "'" | "\"" => {
                    words.push((
                        (tf * tm * ctm * 100.0).round() / 100.0,
                        std::mem::take(&mut string),
                    ));
                }
                _ => {}
            }
            stack.clear();
        }
    }
    (words, media)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn page_tables(folder: &Path, k: &serde_json::Value) {
    std::fs::create_dir_all(folder.join("tables")).unwrap();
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
    std::fs::write(
        folder.join("tables/cetuximab.tsv"),
        "\tResponded\tDid not respond\nKRAS wild-type\t11\t5\nKRAS mutant\t2\t12\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("tables/ki67.tsv"),
        "\tUntreated\tCetuximab\nLine 1\t24.0\t8.0\nLine 2\t18.0\t11.0\nLine 3\t21.0\t9.6\nLine 4\t27.5\t12.5\nLine 5\t19.5\t7.0\nLine 6\t23.0\t10.5\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("tables/remission.tsv"),
        freireich_table(&k["freireich"], false),
    )
    .unwrap();
}

fn page_panels() -> Vec<PagePanel> {
    use sandhill_proto::{CountIs, CountsSpec, CurveModel, XyKind, XyRepeat, XySeries, XySpec};
    let reps = || vec!["Exp 1".to_string(), "Exp 2".into(), "Exp 3".into()];
    let mut curve = spec_for("tables/docetaxel.tsv", "results/figures/docetaxel-fit.png");
    curve.row_names = false;
    curve.values_name = Some("Viability".into());
    curve.unit = Some("% of untreated".into());
    curve.figure.as_mut().unwrap().width = 6.0;
    curve.figure.as_mut().unwrap().height = 4.5;
    curve.xy = Some(XySpec {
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
    });
    let mut counts = spec_for(
        "tables/cetuximab.tsv",
        "results/figures/cetuximab-shares.png",
    );
    counts.counts = Some(CountsSpec {
        each_is: Some(CountIs::Person),
        control: Some("KRAS wild-type".into()),
        rows_name: Some("KRAS".into()),
        columns_name: Some("Cetuximab".into()),
        count_word: Some("organoid lines".into()),
        count_word_one: Some("organoid line".into()),
        outcome: Some("responded to cetuximab".into()),
        ..Default::default()
    });
    let mut ki67 = spec_for("tables/ki67.tsv", "results/figures/ki67-by-group.png");
    ki67.one_row_is = OneRowIs::Experiment;
    ki67.values_name = Some("Ki67-positive cells".into());
    ki67.unit = Some("%".into());
    let survival = survival_spec(
        "tables/remission.tsv",
        "results/figures/remission-survival.png",
        false,
    );
    [curve, counts, ki67, survival]
        .into_iter()
        .map(|spec| PagePanel { spec, wide: false })
        .collect()
}

fn page_spec(file: &str, format: &str) -> FigurePageSpec {
    FigurePageSpec {
        panels: page_panels(),
        width_mm: 183.0,
        columns: 2,
        text_pt: 7.0,
        letters: PageLetters::Lower,
        figure: Some(CompareFigure {
            file: file.into(),
            format: format.into(),
            width: 0.0,
            height: 0.0,
            grows: false,
            dpi: 150,
            label: "Figure 2".into(),
            relative: String::new(),
        }),
        sandhill: Some("0.1.0".into()),
    }
}

/// The plan's check for phase 5 (section 9): a page of four panels at
/// 183 mm, put together by patchwork and saved as a PDF, whose every word
/// read back from the PDF is 7 pt, each of the four letters 8 pt and plain;
/// the legend gathers the lines under the figures, and the page's script
/// draws the same page.
#[test]
fn a_page_of_four_panels_at_183_mm_has_every_word_at_one_size() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    let k = fixture();
    page_tables(folder, &k);
    let spec = page_spec("results/figures/figure-2.png", "png");
    let reply = run_requests(
        &rscript,
        folder,
        &[QuickRequest::FigurePage {
            spec: Box::new(spec.clone()),
        }],
    )
    .remove(0);
    let page: PageResult =
        serde_json::from_value(reply["facts"].clone()).unwrap_or_else(|e| panic!("{e}: {reply}"));
    assert!(page.can_draw, "{}", page.why);
    assert_eq!(page.panels.len(), 4);
    assert!(
        page.legend.starts_with("a, Viability by docetaxel. "),
        "{}",
        page.legend
    );
    assert!(
        page.legend.contains("; b, ") && page.legend.contains("; d, "),
        "{}",
        page.legend
    );
    assert!(
        (page.width_mm - 183.0).abs() < 1e-9 && page.height_mm < 247.0,
        "{page:?}"
    );
    assert!(
        page.checks.iter().all(|c| c.level == "ok"),
        "{:?}",
        page.checks
    );

    let check = |file: &Path| {
        let (words, media) = pdf_words(&std::fs::read(file).unwrap());
        let (w, h) = media.expect("the PDF's page size");
        // Cairo writes the page's size in whole points.
        assert!(
            (w - 183.0 / 25.4 * 72.0).abs() < 1.0,
            "the page is {w} pt wide"
        );
        assert!(
            (h - page.height_mm / 25.4 * 72.0).abs() < 1.0,
            "the page is {h} pt tall"
        );
        assert!(words.len() > 40, "{words:?}");
        let letters: Vec<&str> = words
            .iter()
            .filter(|(size, _)| (size - 8.0).abs() < 0.01)
            .map(|(_, text)| text.as_str())
            .collect();
        assert_eq!(
            letters,
            ["a", "b", "c", "d"],
            "the letters at 8 pt: {words:?}"
        );
        let other: Vec<&(f64, String)> = words
            .iter()
            .filter(|(size, text)| (size - 7.0).abs() >= 0.01 && !letters.contains(&text.as_str()))
            .collect();
        assert!(other.is_empty(), "words not at 7 pt: {other:?}");
    };
    assert!(folder.join("results/figures/figure-2.png").is_file());
    // To look at the page: SANDHILL_TEST_KEEP_PAGE names a folder it is
    // copied to.
    if let Some(keep) = std::env::var_os("SANDHILL_TEST_KEEP_PAGE") {
        std::fs::copy(
            folder.join("results/figures/figure-2.png"),
            Path::new(&keep).join("figure-2.png"),
        )
        .unwrap();
    }

    // Save… draws the same request again as a PDF (the plot window's
    // export, `quick_figure_export`).
    std::fs::write(
        folder.join("export.R"),
        r#"source("quick.R")
r <- jsonlite::fromJSON("requests.json", simplifyVector = FALSE)[[1]]
r$spec$figure <- list(file = file.path(getwd(), "export", "figure-2.pdf"), format = "pdf", dpi = 300)
invisible(sandhill_quick(r))
# In three columns the survival curves are narrow and their words keep the
# page's size: the page is taller for them, and each number at risk whole.
# Alone on a page of three columns they have the whole width, so each group's
# numbers stand on one line. Nothing is over the panels' letters.
source("words_in.R")
curves <- r$spec$panels[[4]]
r$spec$figure$format <- "object"
for (case in list(list(mm = 183, columns = 3, panels = 3), list(mm = 89, columns = 3, panels = 1))) {
  r$spec$width_mm <- case$mm
  r$spec$columns <- case$columns
  r$spec$panels <- rep(list(curves), case$panels)
  page <- sandhill_page$run(r$spec)
  drawn <- patchwork::patchworkGrob(get("plot", envir = sandhill_compare$kept))
  w <- words_in(drawn, function() grDevices::pdf(NULL, width = page$width_mm / 25.4, height = page$height_mm / 25.4))
  said <- not_whole(w, page$width_mm / 25.4, page$height_mm / 25.4)
  numbers <- w[w$kind == "number" & grepl("^[0-9]+$", w$word), ]
  if (nrow(numbers) < 10 * case$panels) said <- c(said, "numbers at risk are missing")
  lines <- 1 + sum(diff(sort((numbers$low + numbers$high) / 2)) > 2)
  if (case$panels == 1 && lines != length(curves$spec$survival$groups))
    said <- c(said, "a group's numbers are on more than one line")
  if (length(said)) stop(paste(c(sprintf("survival on a page of %d mm:", case$mm), said), collapse = "\n"))
}
# A page has no Options…: its notes say what a panel's typed ends cut off. The
# others say in theirs that their text is smaller than asked.
cut <- r$spec$panels[[1]]
cut$spec <- utils::modifyList(jsonlite::fromJSON("requests.json", simplifyVector = FALSE)[[1]]$spec$panels[[3]]$spec, list(options = list(axis_to = 20)))
r$spec$panels <- list(curves, cut)
typed <- sandhill_page$run(r$spec)
said <- typed$checks$text[typed$checks$level == "warn"]
if (!identical(said, "Panel b: 1 p-value, 4 dots and the end of 1 bar are above 20: the figure cuts them off.")) stop("cut off on a page: ", paste(said, collapse = " | "))
if (!grepl(" 1 p-value, 4 dots and the end of 1 bar lie above 20, where the axis ends.", typed$legend, fixed = TRUE)) stop("and not in its legend: ", typed$legend)
for (spec in lapply(jsonlite::fromJSON("requests.json", simplifyVector = FALSE)[[1]]$spec$panels[c(2, 4)], `[[`, "spec")) for (size in c(13, 40)) {
  spec$options$text_size <- size
  spec$figure$format <- "object"
  said <- sandhill_compare$run(spec)$drawn$size
  if (!identical(!is.null(said), size == 40) || !(is.null(said) || startsWith(said, "40 points would leave the figure too little room: its words are drawn at "))) stop(size, " points: ", said)
}
"#,
    )
    .unwrap();
    std::fs::write(
        folder.join("words_in.R"),
        include_str!("fixtures/words_in.R"),
    )
    .unwrap();
    let out = Command::new(&rscript)
        .args(["--vanilla", "export.R"])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    check(&folder.join("export/figure-2.pdf"));

    // The page's script (Script and Methods…) draws the same page.
    let script =
        sandhill_daemon::quick::compare_script::page_script(&spec, "figure-2", "2026-12-10");
    let _ = script_tables(&rscript, folder, &script, "figure-2", &[]);
    check(&folder.join("results/redrawn/figure-2.pdf"));

    // Three columns with the survival curves across the page, capitals.
    let mut wide = page_spec("results/figures/figure-3.png", "png");
    wide.columns = 3;
    wide.letters = PageLetters::Upper;
    wide.panels[3].wide = true;
    let reply = run_requests(
        &rscript,
        folder,
        &[QuickRequest::FigurePage {
            spec: Box::new(wide),
        }],
    )
    .remove(0);
    let page: PageResult = serde_json::from_value(reply["facts"].clone()).unwrap();
    assert!(page.can_draw && page.legend.starts_with("A, "), "{page:?}");
    assert!(folder.join("results/figures/figure-3.png").is_file());
}

/// A figure page writes every word at one size, and its panels' axes stand in
/// line, so how much room a panel has shows only on the whole page. There, over
/// each kind of figure that has brackets, no p-value lies over another, a line
/// or a panel's edge, and the names of groups and measures are whole and clear
/// of one another; where a panel is narrower than that, the page says which
/// words it is too narrow for. Slow, as R puts together seven whole pages and measures them; a longer
/// run: `SANDHILL_FIGURES` pages, `SANDHILL_SEED`.
#[test]
fn a_figure_pages_p_values_are_clear_of_one_another() {
    let Some(rscript) = rscript() else { return };
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    std::fs::write(folder.join("quick.R"), sandhill_daemon::quick::run::SCRIPT).unwrap();
    std::fs::write(
        folder.join("words_in.R"),
        include_str!("fixtures/words_in.R"),
    )
    .unwrap();
    std::fs::write(folder.join("pages.R"), PAGES).unwrap();
    let out = Command::new(&rscript)
        .args(["--vanilla", "pages.R"])
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

const PAGES: &str = r#"source("quick.R")
source("words_in.R")
short <- c("Vehicle", "R1881", "Enza", "Abi", "DHT", "Apa")
long <- c("Vehicle", "R1881 1 nM", "R1881 + Enzalutamide", "Enzalutamide 10 µM", "Abiraterone", "Apalutamide")
lines_of <- c("LNCaP", "PC-3", "VCaP", "22Rv1")
genes <- c("PSA", "KLK2", "TMPRSS2", "FKBP5")
assays <- c("PSA in the medium (ng/ml)", "Relative luciferase activity", "FKBP5 mRNA (fold)", "TMPRSS2")
value <- function(group, repeat_, times = 1) signif(times * c(100, 182, 131, 88, 160, 118, 97, 60)[(group - 1) %% 8 + 1] * (0.9 + 0.09 * sin(7.1 * group + 2.3 * repeat_) + 0.05 * repeat_), 3)
tabbed <- function(...) paste(c(...), collapse = "\t")
write <- function(file, ...) { writeLines(c(...), file); file }
experiments <- paste("Exp", 1:4)
one <- function(names, each) list(row_names = TRUE, groups = as.list(names), one_row_is = each, figure = list(width = 5, height = 4),
  table = write(sprintf("one-%d-%s-%s.tsv", length(names), each, nchar(names[2L])), tabbed("", names),
    unlist(lapply(if (each == "well") c(0.97, 1.03) else 1, function(well) vapply(1:4, function(r) tabbed(experiments[r], well * value(seq_along(names), r)), "")))))
two <- function(rows, groups, inside = "rows") list(row_names = TRUE, rows = as.list(lines_of[1:rows]), groups = as.list(short[1:groups]), row_name = "Cell line",
  column_name = "Treatment", repeat_is = "experiment", inside = inside, figure = list(width = 6.4, height = 3.6),
  table = write(sprintf("two-%d-%d.tsv", rows, groups), tabbed("Treatment", rep(short[1:groups], each = 3)), tabbed("Cell line", rep(experiments[1:3], groups)),
    vapply(1:rows, function(r) tabbed(lines_of[r], sapply(1:groups, function(g) value(g + r - 1, 1:3, 1 + 0.3 * r))), "")))
# (The first measure's numbers are short: they leave the names under it less room at the page's edge.)
several <- function(measures, groups, names = genes, under = short) list(measures = as.list(names[1:measures]), groups = as.list(under[1:groups]), one_row_is = "experiment", block_column = "Experiment",
  group_column = "Group", figure = list(width = max(5, 2.6 * measures + 0.6), height = 4),
  table = write(sprintf("several-%s-%s.tsv", nchar(names[1L]), nchar(under[1L])), tabbed("Experiment", "Group", names), unlist(lapply(1:4, function(r) vapply(1:5, function(g) tabbed(experiments[r], under[g], value(g + 0:3, r, c(0.02, 400, 3, 4))), "")))))
counts <- function(rows) list(figure = list(width = 4, height = 3.8), table = write(sprintf("counts-%d.tsv", rows), tabbed("Line", "Responded", "Not"),
    sprintf("%s\t%d\t%d", short[1:rows], c(5, 22, 34, 41, 12, 30)[1:rows], 48 - c(5, 22, 34, 41, 12, 30)[1:rows])),
  counts = list(layout = "counts", rows = as.list(short[1:rows]), columns = list("Responded", "Not"), rows_name = "Line"))
kinds <- list(function() one(short[1:sample(3:6, 1L)], sample(c("experiment", "well"), 1L)), function() one(long[1:sample(3:5, 1L)], "sample"),
  function() two(sample(2:4, 1L), sample(2:4, 1L)), function() two(2, 3, "cells"), function() several(sample(2:4, 1L), sample(2:5, 1L), if (runif(1L) < 0.5) genes else assays), function() counts(sample(3:6, 1L)))
panel <- function(spec, options = list(), wide = FALSE) list(spec = c(spec, list(compare = "every pair", compare_as = "ratios", options = options)), wide = wide)
wrong <- character()
look <- function(what, width, columns, points, panels, narrow = NULL) {
  page <- suppressWarnings(sandhill_page$run(list(width_mm = width, columns = columns, text_pt = points, panels = panels, figure = list(format = "object"))))
  if (!isTRUE(page$can_draw)) stop(what, ": ", page$why)
  size <- c(page$width_mm, page$height_mm) / 25.4
  drawn <- patchwork::patchworkGrob(get("plot", envir = sandhill_compare$kept))
  device <- function() grDevices::pdf(NULL, width = size[1L], height = size[2L])
  words <- suppressWarnings(words_in(drawn, device))
  w <- words[grepl("^(p [=<] [0-9.]+|[*]+|ns)$", words$word), ]
  lines <- suppressWarnings(brackets_in(drawn, device))
  marked <- !all(vapply(panels, function(p) identical(p$spec$options$marks, "none"), NA))
  # A box's whiskers are such lines too.
  if (marked != (nrow(w) > 0L) || nrow(w) * 3L > NROW(lines)) stop(what, ": ", nrow(w), " p-values and ", nrow(lines), " lines")
  told <- page$checks$text[page$checks$kind == "narrow"]
  if (length(told) && !all(grepl("^Panel . is too narrow for its (p-values|measures' names|p-values and measures' names)?(, which are cut)?(, and its )?(groups' names, which lie over one another)?: ", told))) stop(what, ": ", told)
  # The names of groups and measures, level, upright or at an angle.
  n <- words[words$word %in% c(short, long, lines_of, genes, assays), ]
  named <- if (sum(!n$slant) > 1L) not_whole(n[!n$slant, ], size[1L], size[2L])
  if (any(grepl("measures' names", told))) named <- grep(" is cut$| is out of the figure$", named, value = TRUE, invert = TRUE)
  for (row in split(n[n$slant, ], round(n$at_low[n$slant], 1))) {
    row <- row[order(row$at), ]
    close <- which(diff(row$at) * sqrt(0.5) < row$tall[-1L] - 0.3)
    named <- c(named, sprintf("“%s” lies over “%s”", row$word[close + 1L], row$word[close]))
  }
  if (any(grepl("groups' names", told))) named <- grep(" lies over ", named, value = TRUE, invert = TRUE)
  named <- c(named, sprintf("“%s” is out of the page", n$word[n$slant & n$at - (n$right - n$left) * sqrt(0.5) < -0.3]))
  if (!nrow(w)) {
    if (length(named)) wrong <<- c(wrong, paste0(what, ": ", paste(unique(named), collapse = "; ")))
    return(invisible())
  }
  said <- not_whole(w, size[1L], size[2L])
  through <- vapply(seq_len(nrow(w)), function(i) any(lines$left < w$right[i] & lines$right > w$left[i] & lines$low < w$high[i] - 0.1 & lines$high > w$low[i] + 0.1), NA)
  if (any(through)) said <- c(said, sprintf("a line through “%s”", w$word[through]))
  # A panel narrower than its p-values cuts them, and the page says which.
  if (any(grepl("p-values", told))) said <- grep(" is cut$| lies over | is out of the figure$", said, value = TRUE, invert = TRUE)
  if (!is.null(narrow) && !identical(sub("^Panel (.) is too narrow .*$", "\\1", told), narrow))
    said <- c(said, paste0("too narrow are “", paste(told, collapse = "; "), "”"))
  said <- c(said, named)
  if (length(said)) wrong <<- c(wrong, paste0(what, ", a page of ", width, " mm in ", columns, " columns at ", points, " points: ", paste(unique(said), collapse = "; ")))
}
# Beside a figure with long names, whose axis takes the row's height.
look("every pair", 120, 3, 7, list(panel(one(short[1:5], "experiment")), panel(one(long[1:4], "sample")), panel(one(short, "well"))), character())
look("every place", 89, 2, 7, list(panel(two(2, 3, "cells")), panel(counts(6))), character())
look("three measures", 89, 2, 7, list(panel(two(2, 2)), panel(several(3, 3)), panel(several(3, 3), wide = TRUE)), "b")
# Several measures in a narrow column: their names on lines of their own, those
# of the groups upright, with p-values and without, in rows tall enough.
for (marks in c("stars", "none")) look(paste("three measures, long names,", marks), 183, 3, 6, rep(list(panel(several(3, 3, assays), list(marks = marks))), 3), character())
look("a long name at the page's edge", 89, 1, 7, list(panel(several(2, 5, under = long[c(3L, 2L, 4:6)]), list(marks = "stars"))), character())
for (i in seq_len(as.integer(Sys.getenv("SANDHILL_FIGURES", "3")))) {
  set.seed(1000 * as.integer(Sys.getenv("SANDHILL_SEED", "1")) + i)
  width <- sample(c(89, 120, 183), 1L)
  look(paste("page", i), width, sample(if (width == 89) 1:2 else 1:3, 1L), sample(5:7, 1L), lapply(kinds[sample(6L, sample(2:5, 1L), TRUE)], function(kind)
    panel(kind(), list(marks = sample(c("p", "stars"), 1L), kind = sample(c("dots", "bars", "box", "violin"), 1L), axis = sample(c("even", "doubling"), 1L)), runif(1L) < 0.1)))
}
if (length(wrong)) stop(paste(wrong, collapse = "\n"))
"#;
