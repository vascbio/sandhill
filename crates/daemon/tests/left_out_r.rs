//! What is left out is not in the numbers, in every kind of table that
//! Explore has: the requests that its pages send
//! (`tests/fixtures/left-out.json`, which the app's `measure/kept_tests.rs`
//! holds them to) run in a real R beside plain R on the values that are
//! left: how many, their means, and p. Skips with a message unless
//! `SANDHILL_TEST_RSCRIPT` names an isolated R with jsonlite, ggplot2 and
//! survival.

use std::path::Path;

use sandhill_daemon::quick::compare_script::compare_script;
use sandhill_proto::{CompareSpec, GroupTest, OneRowIs, QuickRequest};
use serde_json::Value;

use crate::common;
use crate::stats_phase5_r::{run_requests, script_tables};

fn asks(spec: &CompareSpec) -> QuickRequest {
    QuickRequest::CompareGroups {
        spec: Box::new(spec.clone()),
        live: false,
        record: false,
    }
}

/// `table` with what `spec` leaves out emptied: a cell, by its file's line
/// (from 1, after the names) and column (from 0), or a person's whole row.
fn without(table: &str, spec: &CompareSpec) -> String {
    let at = spec.left_out[0].at.as_ref().unwrap();
    let mut lines: Vec<Vec<&str>> = table.lines().map(|l| l.split('\t').collect()).collect();
    match spec.survival {
        Some(_) => lines[at.line].fill(""),
        None => lines[at.line][at.column] = "",
    }
    let lines: Vec<String> = lines.iter().map(|l| l.join("\t")).collect();
    lines.join("\n") + "\n"
}

/// Each expression's value in plain R.
pub fn plain_r(rscript: &Path, folder: &Path, asked: &[&str]) -> Vec<f64> {
    let mut script = String::from("out <- c(\n");
    script += &asked.join(",\n");
    script += ")\nwriteLines(sprintf(\"%.17g\", unname(out)), \"plain.txt\")\n";
    std::fs::write(folder.join("plain.R"), script).unwrap();
    let out = std::process::Command::new(rscript)
        .args(["--vanilla", "plain.R"])
        .current_dir(folder)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    std::fs::read_to_string(folder.join("plain.txt"))
        .unwrap()
        .lines()
        .map(|l| l.parse().unwrap())
        .collect()
}

#[test]
fn what_is_left_out_is_not_in_the_numbers_of_any_kind_of_table() {
    let Some(rscript) =
        common::test_rscript().filter(|r| common::r_has(r, &["jsonlite", "ggplot2", "survival"]))
    else {
        return;
    };
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/left-out.json");
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let dir = common::tempdir().unwrap();
    let folder = dir.path();
    std::fs::create_dir_all(folder.join("tables")).unwrap();

    // Each kind three times: as its page asks; its value taken out of the
    // table instead; and asked for a value that is not at that place any
    // more.
    let mut requests = Vec::new();
    let mut asked = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let table = case["table"].as_str().unwrap();
        let mut spec: CompareSpec = serde_json::from_value(case["spec"].clone()).unwrap();
        spec.figure = None;
        spec.table = format!("tables/{i}.tsv");
        spec.output = Some(format!("results/stats/{i}"));
        std::fs::write(folder.join(&spec.table), table).unwrap();
        let mut moved = spec.clone();
        moved.left_out[0].at.as_mut().unwrap().line += 1;
        let mut bare = spec.clone();
        bare.left_out.clear();
        bare.output = None;
        moved.output = None;
        bare.table = format!("tables/{i}-without.tsv");
        std::fs::write(folder.join(&bare.table), without(table, &spec)).unwrap();
        requests.extend([asks(&spec), asks(&bare), asks(&moved)]);
        asked.push(spec);
    }
    // An experiment that lacks the value left out, in a test of pairs.
    for i in ["groups side by side", "several measures"] {
        let mut spec = asked[cases.iter().position(|c| c["name"] == i).unwrap()].clone();
        spec.one_row_is = OneRowIs::Experiment;
        spec.test = Some(GroupTest::Wilcoxon);
        spec.output = Some("results/stats/pairs".into());
        requests.push(asks(&spec));
    }
    let replies = run_requests(&rscript, folder, &requests);
    let expected: Vec<(usize, &str, &str)> = cases
        .iter()
        .enumerate()
        .flat_map(|(i, case)| {
            let expect = case["expect"].as_object().unwrap();
            assert!(!expect.is_empty(), "{}", case["name"]);
            expect
                .iter()
                .map(move |(at, r)| (i, at.as_str(), r.as_str().unwrap()))
        })
        .collect();
    let plain: Vec<&str> = expected.iter().map(|(_, _, r)| *r).collect();
    let plain = plain_r(&rscript, folder, &plain);
    let mut wrong = Vec::new();
    for ((i, at, r), plain) in expected.iter().zip(plain) {
        let said = replies[3 * i]["facts"].pointer(at).and_then(Value::as_f64);
        if !said.is_some_and(|s| (s - plain).abs() <= 1e-6 * plain.abs().max(1e-3)) {
            let name = &cases[*i]["name"];
            wrong.push(format!("{name}, {at}: {said:?}, and R's {r} is {plain}"));
        }
    }
    for (case, replies) in cases.iter().zip(replies.chunks(3)) {
        let name = &case["name"];
        if !replies[0]["facts"].is_object() {
            wrong.push(format!("{name}: {}", replies[0]));
        }
        // The words say what was left out; every number is the same.
        for part in ["groups", "comparisons", "anova", "xy", "survival"] {
            if replies[0]["facts"][part] != replies[1]["facts"][part] {
                wrong.push(format!(
                    "{name}: {part} differ from the table without the value"
                ));
            }
        }
        // The methods say it, and count what is left.
        let methods = |n: usize| replies[n]["facts"]["methods"].as_str().unwrap_or_default();
        let (said, bare) = (methods(0), methods(1));
        let sentence = said.split(". ").find(|s| s.contains(" left out: "));
        if !sentence.is_some_and(|s| s.starts_with("1 ") && s.ends_with("(a spill)")) {
            wrong.push(format!(
                "{name}: its methods don't say what is left out: {said}"
            ));
        }
        let rest = |s: &str| {
            let left_out = |s: &&str| !s.ends_with("was left out") && !s.contains(" left out: ");
            s.split(". ")
                .filter(left_out)
                .collect::<Vec<_>>()
                .join(". ")
        };
        if rest(said) != rest(bare) {
            wrong.push(format!("{name}: its methods count otherwise: {said}"));
        }
        let error = replies[2]["error"].as_str().unwrap_or_default();
        if !error.contains("was left out, and the table has changed since") {
            wrong.push(format!("{name}: counts a value that isn't where it was"));
        }
    }
    let methods = |n: usize| replies[n]["facts"]["methods"].as_str().unwrap_or_default();
    let places = methods(
        3 * cases
            .iter()
            .position(|c| c["name"] == "two things varied")
            .unwrap(),
    );
    assert!(
        places.contains(", 2 to 3 separate samples in each place."),
        "{places}"
    );
    let pairs = replies.len() - 2;
    for (n, lacks) in [(pairs, "Exp 2"), (pairs + 1, "Exp 2 (IL-6)")] {
        let said = methods(n);
        let gap = format!("{lacks} was left out of the test because it lacks Vehicle");
        assert!(said.contains(&gap), "{said}");
        // Of two measures, the other one's experiments have every group.
        let whole = said.replace(
            "; TNF was measured in 4 independent experiments, each with every group.",
            "",
        );
        assert_eq!(whole != said, n == pairs + 1, "{said}");
        assert!(!whole.contains("each with every group"), "{said}");
    }
    // Script and Methods…: the saved script leaves out the same value, in
    // each of the script's forms.
    let forms = [
        "wells that share a name",
        "two things varied",
        "a curve, X in the first column",
        "several measures",
        "time to an event",
    ];
    for (i, (case, spec)) in cases.iter().zip(&asked).enumerate() {
        if !forms.contains(&case["name"].as_str().unwrap()) {
            continue;
        }
        let stem = i.to_string();
        let script = compare_script(spec, &stem, "2026-12-26");
        // X and Y keep the values, each with whether it was used.
        let kept = if spec.xy.is_some() {
            "values.tsv"
        } else {
            "comparisons.tsv"
        };
        let saved = folder.join(format!("results/stats/{i}/{kept}"));
        let saved = std::fs::read_to_string(saved).unwrap();
        let again = script_tables(&rscript, folder, &script, &stem, &[kept]);
        if again[0] != saved {
            wrong.push(format!("{}: its script gives other numbers", case["name"]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
