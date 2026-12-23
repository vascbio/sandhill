//! The steps of several requests that the daemon carries (Juanjose,
//! 2026-12-23, `docs/design/guide-background-plan.md`, phase 3): a Bulk
//! Guide's Quality check, and Compare groups in RT-qPCR and Western blot,
//! with the Guide's own R code on made-up human numbers. Each request can be
//! held, or fail, before that code: wherever the window or the daemon goes,
//! the project ends the same as with both there.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use sandhill_daemon::quick::{folder, guided, step_result};
use sandhill_proto::client::ClientError;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep, GuidedStepId,
    QuickRequest, StepRun, StepRunHow, StepRunStart, StepRunStarted,
};
use serde_json::{Value, json};

use super::{SOON, Window, World, common, how, signal, until};

const SAMPLES: [&str; 6] = [
    "Vehicle_1",
    "Vehicle_2",
    "Vehicle_3",
    "R1881_1",
    "R1881_2",
    "R1881_3",
];

struct Tables {
    world: World,
    step: GuidedStepId,
    /// Each request, and what the held one is called by.
    requests: Vec<(String, QuickRequest)>,
}

/// One for each R kernel.
async fn tables(kind: GuidedKind) -> Vec<Tables> {
    let kernels = common::list_kernels().await;
    let speaks_r = |k: &&sandhill_proto::KernelspecInfo| k.language.eq_ignore_ascii_case("r");
    let mut all = Vec::new();
    for kernel in kernels.iter().filter(speaks_r) {
        let r = GuidedLanguage::R;
        let world = World::with(r, &kernel.name, |root| analysis(root, kind)).await;
        let (step, requests) = requests(kind);
        let requests = requests.into_iter().map(|request| {
            let what = request["plot"].as_str().or(request["action"].as_str());
            let what = what.unwrap().to_string();
            (what, serde_json::from_value(request).unwrap())
        });
        all.push(Tables {
            world,
            step,
            requests: requests.collect(),
        });
    }
    if all.is_empty() {
        eprintln!("skipping: no Jupyter kernel for R");
    }
    all
}

fn groups() -> Value {
    json!(SAMPLES.map(|sample| [sample, sample.split('_').next().unwrap()]))
}

fn requests(kind: GuidedKind) -> (GuidedStepId, Vec<Value>) {
    let settings = |more: Value| {
        let mut all = json!({
            "samples": [], "groups": groups(), "group_levels": ["Vehicle", "R1881"],
            "group_name": "group",
        });
        let into = all.as_object_mut().unwrap();
        into.extend(more.as_object().unwrap().clone());
        all
    };
    let plot = |plot: &str, table: &str, settings: &Value| json!({"action": "plot", "plot": plot, "table": table, "settings": settings});
    if kind == GuidedKind::BulkRnaseq {
        let table = "LNCaP_counts";
        let settings = settings(json!({"gene": "gene", "samples": SAMPLES, "values": "counts"}));
        let asked = vec![
            json!({"action": "load", "file": "data/LNCaP_counts.csv", "name": table}),
            plot("library_sizes", table, &settings),
            plot("correlation", table, &settings),
            json!({"action": "quality", "table": table, "settings": settings}),
        ];
        return (GuidedStepId::Quality, asked);
    }
    let blots = kind == GuidedKind::WesternBlot;
    let (file, table, output, made) = if blots {
        (
            BLOT_SAMPLES,
            "blot_samples",
            "blot_compare",
            sandhill_proto::BLOTS_COMPARE,
        )
    } else {
        (
            QPCR_SAMPLES,
            "qpcr_samples",
            "qpcr_fold_changes",
            sandhill_proto::QPCR_FOLD_CHANGES,
        )
    };
    let mut compare = json!({
        "output": output, "file": made, "group_levels": ["Vehicle", "R1881"],
        "comparison": sandhill_proto::ImageComparison {
            reference: Some("Vehicle".into()),
            ..Default::default()
        },
    });
    let mut by_group = json!({"reference": "Vehicle", "tests": output});
    if blots {
        compare["blots"] = json!(true);
        by_group["measure"] = json!("Band ÷ total protein");
    }
    let mut asked = vec![
        json!({"action": "load", "file": file, "name": table}),
        json!({"action": "qpcr_compare", "table": table, "settings": compare}),
        plot("qpcr_by_group", table, &settings(json!({"qpcr": by_group}))),
    ];
    if !blots {
        let changes = settings(json!({"qpcr": {"reference": "Vehicle"}}));
        asked.push(plot("qpcr_fold_changes", output, &changes));
    }
    (GuidedStepId::CompareGroups, asked)
}

const QPCR_SAMPLES: &str = "results/qpcr/samples.tsv";
const BLOT_SAMPLES: &str = "results/blots/samples.tsv";

/// An analysis whose steps before this one have run.
fn analysis(root: &Path, kind: GuidedKind) -> String {
    let project = if kind == GuidedKind::BulkRnaseq {
        let mut table = format!("gene,{}\n", SAMPLES.join(","));
        for i in 0..200 {
            let row = [3, 5, 7, 11, 13, 17].map(|by| (10 + (by * i + i / by) % 97).to_string());
            table.push_str(&format!("ENSG{:011},{}\n", i + 1, row.join(",")));
        }
        let counts = root.join("LNCaP_counts.csv");
        std::fs::write(&counts, table).unwrap();
        let inputs = [counts.to_string_lossy().into_owned()];
        let root = root.to_string_lossy();
        guided::create(kind, GuidedLanguage::R, &root, "LNCaP", &inputs, None).unwrap()
    } else {
        // PSA goes up with R1881, VCL stays.
        let (file, columns) = if kind == GuidedKind::Rtqpcr {
            (
                QPCR_SAMPLES,
                "wells_with_cq\twells\tmean_cq\tefficiency\trelative_log2\treference_genes",
            )
        } else {
            (BLOT_SAMPLES, "blot\trelative_log2\tlanes\tdivided_by")
        };
        let mut table = if kind == GuidedKind::Rtqpcr {
            format!("sample\tgroup\tblock\ttarget\t{columns}\n")
        } else {
            "sample\tgroup\tblock\tblot\ttarget\trelative_log2\tlanes\tdivided_by\n".to_string()
        };
        let wobble = [0.0, 0.31, -0.22, 0.12, -0.27, 0.35];
        for (i, sample) in SAMPLES.iter().enumerate() {
            let (group, block) = sample.split_once('_').unwrap();
            for (gene, up) in [("KLK3", 3.0), ("VCL", 0.1)] {
                let value = wobble[i] + if group == "R1881" { up } else { 0.0 };
                let row = if kind == GuidedKind::Rtqpcr {
                    let cq = 25.0 - value;
                    format!("{sample}\t{group}\t\t{gene}\t3\t3\t{cq}\t100\t{value}\tGAPDH\n")
                } else {
                    format!(
                        "{sample}\t{group}\t{block}\tblot 1\t{gene}\t{value}\t1\ttotal protein\n"
                    )
                };
                table.push_str(&row);
            }
        }
        let project = root.join("LNCaP");
        std::fs::create_dir_all(project.join(".sandhill")).unwrap();
        std::fs::create_dir_all(project.join(file).parent().unwrap()).unwrap();
        std::fs::write(project.join(file), table).unwrap();
        let mut record = json!({"version": 1, "kind": kind, "language": "r", "name": "LNCaP",
                                "inputs": [], "steps": []});
        let empty: GuidedAnalysis = serde_json::from_value(record.clone()).unwrap();
        record["steps"] = empty
            .step_order()
            .iter()
            .map(|id| json!({"id": id}))
            .collect();
        std::fs::write(
            project.join(sandhill_proto::GUIDED_RECORD),
            record.to_string(),
        )
        .unwrap();
        project
    };
    let mut analysis = guided::read(&project).unwrap();
    let (at, _) = requests(kind);
    for step in analysis.steps.iter_mut().take_while(|step| step.id != at) {
        step.status = GuidedStatus::Done;
    }
    guided::save(&project, analysis).unwrap();
    project.to_string_lossy().into_owned()
}

/// What a run left, times and runs aside.
#[derive(Debug, PartialEq)]
struct Left {
    step: Value,
    card: Value,
    files: BTreeMap<String, Vec<u8>>,
}

impl Tables {
    /// The Guide's own code, which waits before the request that `hold`
    /// names, and stops with an error in the one that `fail` does.
    async fn window(&self) -> Window {
        let quoted = |name: &str| json!(self.world.path(name)).to_string();
        let (calls, hold, fail) = (quoted("calls"), quoted("hold"), quoted("fail"));
        let code = format!(
            r#"local({{
  e <- environment(get("sandhill_quick", environment(.sandhill_quick)))
  real <- e$run_request
  e$run_request <- function(request, ...) {{
    what <- if (is.null(request$plot)) request$action else request$plot
    cat(what, "\n", file = {calls}, append = TRUE)
    named <- function(file) file.exists(file) && what %in% suppressWarnings(readLines(file))
    while (named({hold})) Sys.sleep(0.05)
    if (named({fail})) stop("no room for it today")
    real(request, ...)
  }}
}})"#
        );
        self.world
            .window_with(self.requests[0].1.clone(), &code)
            .await
    }

    fn put(&self, name: &str, what: &str) {
        std::fs::write(self.world.path(name), format!("{what}\n")).unwrap();
    }

    fn remove(&self, name: &str) {
        std::fs::remove_file(self.world.path(name)).unwrap();
    }

    async fn try_run(&self, window: &Window) -> Result<StepRunStarted, ClientError> {
        let run = Box::new(StepRunStart {
            session: window.session.clone(),
            step: Some(self.step),
            words: "Working…".into(),
            requests: self.requests.iter().map(|(_, r)| r.clone()).collect(),
            author: None,
            changes: Vec::new(),
        });
        let project = self.world.project.clone();
        let start = Call::StartStepRun { project, run };
        window.client.call(start).await
    }

    async fn run(&self, window: &Window) -> StepRun {
        self.try_run(window).await.unwrap().run.unwrap()
    }

    /// The step begun, and held as `what` is asked.
    async fn held(&self, window: &Window, what: &str) -> StepRun {
        self.put("hold", what);
        let before = self.world.asked();
        let run = self.run(window).await;
        let at = self.requests.iter().position(|(name, _)| name == what);
        let asked = before + at.unwrap() + 1;
        until(what, || self.world.asked() == asked).await;
        run
    }

    fn step(&self) -> GuidedStep {
        let analysis = guided::read(Path::new(&self.world.project)).unwrap();
        step_result::step(&analysis, self.step).unwrap().clone()
    }

    /// How many runs History tells of, and whether the last was stopped.
    fn history(&self) -> (usize, bool) {
        let history = self.step().history;
        let stopped = history.last().is_some_and(|line| line.stopped_ms.is_some());
        (history.len(), stopped)
    }

    fn left(&self) -> Left {
        let project = Path::new(&self.world.project);
        let step = self.step();
        let files = step.outputs.iter().map(|file| {
            let bytes = std::fs::read(project.join(file)).unwrap_or_default();
            assert!(!bytes.is_empty(), "{file} is not there");
            (file.clone(), bytes)
        });
        let files = files.collect();
        let mut step = serde_json::to_value(step).unwrap();
        for times in ["history", "last_run_ms", "written"] {
            step.as_object_mut().unwrap().remove(times);
        }
        let card = serde_json::to_value(folder::card(project).unwrap()).unwrap();
        Left { step, card, files }
    }

    fn script(&self) -> String {
        std::fs::read_to_string(Path::new(&self.world.project).join("steps.R")).unwrap_or_default()
    }

    /// The first run, with the window and the daemon there: what every
    /// other has to leave as well.
    async fn undisturbed(&self, window: &mut Window) -> (Left, String) {
        self.run(window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        assert_eq!(self.world.asked(), self.requests.len());
        let left = self.left();
        let status = left.step["status"].as_str().unwrap();
        assert!(["done", "warning"].contains(&status), "{status}");
        assert!(!left.step["figures"].as_array().unwrap().is_empty());
        assert_eq!(self.history(), (1, false));
        (left, self.script())
    }
}

/// The window closed or the daemon killed as each request runs: the same
/// record, files and steps.R, each request asked once, and one line in
/// History. Meanwhile a second run is refused.
async fn goes_on(kind: GuidedKind) {
    for mut it in tables(kind).await {
        let mut window = it.window().await;
        let (first, script) = it.undisturbed(&mut window).await;
        let names: Vec<String> = it.requests.iter().map(|(name, _)| name.clone()).collect();
        let last = names.len() - 1;
        let mut ran = 1;
        let mut ends = Vec::new();
        for (i, name) in names.iter().enumerate() {
            ends.push((name, true));
            if i == 0 || i == last {
                ends.push((name, false));
            }
        }
        for (name, killed) in ends {
            eprintln!("{name}, the daemon killed: {killed}");
            let (asked, before) = (it.world.asked(), it.script());
            it.held(&window, name).await;
            let refused = it.try_run(&window).await.unwrap_err().to_string();
            assert!(refused.contains("A step is running"), "{refused}");
            if killed {
                it.world.kill().await;
                it.remove("hold");
                tokio::time::sleep(Duration::from_millis(300)).await;
                it.world.restart();
            } else {
                assert!(it.world.close(window).await.is_empty(), "nothing ends yet");
                it.remove("hold");
                until_gone(&it).await;
            }
            assert_eq!(how(&it.world.opened_after().await), StepRunHow::Finished);
            ran += 1;
            assert_eq!(it.left(), first, "{name}");
            assert_eq!(it.history(), (ran, false));
            assert_eq!(it.world.asked(), asked + names.len(), "each is asked once");
            let after = it.script();
            let added = after.strip_prefix(&before).expect("steps.R only grows");
            assert!(script.ends_with(added) && !added.is_empty(), "{added}");
            window = if killed {
                it.world.window().await
            } else {
                it.window().await
            };
        }
    }
}

/// The closed project's R has ended.
async fn until_gone(it: &Tables) {
    let client = it.world.client().await;
    let gone = async {
        loop {
            let all: Vec<sandhill_proto::SessionInfo> =
                client.call(Call::ListSessions).await.unwrap();
            let running = sandhill_proto::SessionStatus::Running;
            if all.iter().all(|session| session.status != running) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(SOON, gone).await.expect("R ends");
}

/// Stop as each request runs, a figure that can't be drawn, and R killed:
/// what the step had is out of date, as its files may be new, and a run
/// afterwards makes it whole again. A figure's error leaves the others to
/// be drawn and is told.
async fn ends_early(kind: GuidedKind) {
    let compares = kind != GuidedKind::BulkRnaseq;
    for it in tables(kind).await {
        let mut window = it.window().await;
        let (first, _) = it.undisturbed(&mut window).await;
        let names: Vec<String> = it.requests.iter().map(|(name, _)| name.clone()).collect();
        let mut lines = 1;
        for name in &names {
            let (asked, script) = (it.world.asked(), it.script());
            let run = it.held(&window, name).await;
            it.world.stop(&window.client, &run).await;
            assert_eq!(how(&window.ended().await), StepRunHow::Stopped);
            it.remove("hold");
            lines += 1;
            assert_eq!(it.history(), (lines, true), "{name}");
            assert_eq!(it.step().status, GuidedStatus::OutOfDate);
            let at = names.iter().position(|n| n == name).unwrap();
            assert_eq!(it.world.asked(), asked + at + 1, "nothing after the Stop");
            let after = it.script();
            assert!(after.starts_with(&script));
            assert!(!after[script.len()..].contains("quality\""), "{after}");
        }

        // Two figures' errors, or the one figure's that a blot has.
        let plots = names.iter().zip(&it.requests);
        let plots: Vec<&str> = plots
            .filter(|(_, (_, request))| matches!(request, QuickRequest::Plot { .. }))
            .map(|(name, _)| name.as_str())
            .collect();
        it.run(&window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        lines += 1;
        assert_eq!(it.left(), first);
        it.put("fail", plots[0]);
        let asked = it.world.asked();
        it.run(&window).await;
        let ended = window.ended().await;
        it.remove("fail");
        assert_eq!(how(&ended), StepRunHow::Failed);
        let why = ended.end.unwrap().error.unwrap();
        assert!(why.contains("no room for it today"), "{why}");
        assert_eq!(
            it.world.asked(),
            asked + names.len(),
            "the others are drawn"
        );
        assert_eq!(it.step().status, GuidedStatus::OutOfDate);
        assert_eq!(it.history(), (lines, false), "a failed run is not one");

        // R gone: Compare groups may have written its table already.
        it.run(&window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        lines += 1;
        it.held(&window, plots[0]).await;
        signal("-KILL", it.world.pid().await);
        assert_eq!(how(&window.ended().await), StepRunHow::KernelEnded);
        it.remove("hold");
        let status = it.step().status;
        assert_eq!(status == GuidedStatus::OutOfDate, compares, "{status:?}");
        assert_eq!(it.history(), (lines, false));
        let mut window = it.window().await;
        it.run(&window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        assert_eq!(it.left(), first);
    }
}

#[tokio::test]
async fn a_bulk_quality_check_goes_on_at_every_request() {
    goes_on(GuidedKind::BulkRnaseq).await;
}

#[tokio::test]
async fn a_pcr_comparison_goes_on_at_every_request() {
    goes_on(GuidedKind::Rtqpcr).await;
}

#[tokio::test]
async fn a_blots_comparison_goes_on_at_every_request() {
    goes_on(GuidedKind::WesternBlot).await;
}

#[tokio::test]
async fn a_bulk_quality_check_that_ends_early_says_so() {
    ends_early(GuidedKind::BulkRnaseq).await;
}

#[tokio::test]
async fn a_pcr_comparison_that_ends_early_is_put_away() {
    ends_early(GuidedKind::Rtqpcr).await;
}

#[tokio::test]
async fn a_blots_comparison_that_ends_early_is_put_away() {
    ends_early(GuidedKind::WesternBlot).await;
}
