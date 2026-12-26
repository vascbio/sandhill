//! The steps of several requests that the daemon carries (Juanjose,
//! 2026-12-23, `docs/design/done/guide-background-plan.md`, phase 3): a Bulk
//! Guide's Quality check, and Compare groups in RT-qPCR and Western blot,
//! with the Guide's own R code on made-up human numbers. Each request can be
//! held, or fail, before that code: wherever the window or the daemon goes,
//! the project ends the same as with both there. The R kernels are shared
//! out: the Quality check runs in Ark and Compare groups in IRkernel, and
//! `figures.rs` has each rule about R's end in both.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use sandhill_daemon::quick::{folder, guided, step_result};
use sandhill_proto::client::ClientError;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStep, GuidedStepId,
    QuickRequest, StepRun, StepRunHow, StepRunStart, StepRunStarted, skips,
};
use serde_json::{Value, json};

use super::figures;
use super::{Rs, SOON, Window, World, common, how, one_r, signal, until};
use crate::guided::rscript;

pub(super) const SAMPLES: [&str; 6] = [
    "Vehicle_1",
    "Vehicle_2",
    "Vehicle_3",
    "R1881_1",
    "R1881_2",
    "R1881_3",
];

pub(super) struct Tables {
    /// Gone before the folder it is in.
    #[cfg(target_os = "macos")]
    disk: Option<Disk>,
    pub(super) world: World,
    pub(super) step: GuidedStepId,
    /// Each request, and what the held one is called by.
    requests: Vec<(String, QuickRequest)>,
    /// The figures that the daemon asks for once the tables are there.
    pub(super) then: &'static [&'static str],
}

/// Where the project has its results.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Results {
    Inside,
    /// The folder is a disk of its own.
    #[cfg(target_os = "macos")]
    Mounted,
    /// It is a link to a folder on another disk.
    #[cfg(target_os = "macos")]
    Linked,
    /// Only the figures' folder is.
    #[cfg(target_os = "macos")]
    Figures,
}

/// One for each R kernel.
pub(super) async fn tables(kind: GuidedKind) -> Vec<Tables> {
    tables_at(kind, Results::Inside, Rs::Each).await
}

/// One, or none without R.
pub(super) async fn tables_in_one(kind: GuidedKind) -> Vec<Tables> {
    tables_at(kind, Results::Inside, Rs::One).await
}

async fn r_kernels(kind: GuidedKind, rs: Rs) -> Vec<sandhill_proto::KernelspecInfo> {
    let mut kernels = common::list_kernels().await;
    if rs == Rs::One {
        one_r(&mut kernels, if kind.bench() { "IRkernel" } else { "Ark" });
    }
    kernels.retain(|k| k.language.eq_ignore_ascii_case("r"));
    // What the Guide's own R code draws these steps' figures with.
    let draws: &[&str] = match kind {
        GuidedKind::BulkRnaseq => &["ggplot2", "ggsci", "pheatmap"],
        kind if kind.bench() => &["ggplot2", "ggsci"],
        _ => &[],
    };
    if kernels.is_empty() {
        skips::test(skips::kernel("R"));
    } else if !draws.is_empty() && !common::r_has(&rscript(), draws) {
        kernels.clear();
    }
    kernels
}

// Only a Mac makes the small disks.
#[cfg_attr(not(target_os = "macos"), allow(unused_mut, unused_variables))]
async fn tables_at(kind: GuidedKind, results: Results, rs: Rs) -> Vec<Tables> {
    let mut all = Vec::new();
    for kernel in r_kernels(kind, rs).await {
        #[cfg(target_os = "macos")]
        let mut disk = None;
        let project = |root: &Path| {
            let project = analysis(root, kind);
            #[cfg(target_os = "macos")]
            if results != Results::Inside {
                disk = Some(moved(root, Path::new(&project), results));
            }
            project
        };
        let world = World::with(GuidedLanguage::R, &kernel.name, project).await;
        let mut it = Tables::new(world, kind);
        #[cfg(target_os = "macos")]
        {
            it.disk = disk;
        }
        all.push(it);
    }
    all
}

/// Has the project's results, or their figures, on a small disk.
#[cfg(target_os = "macos")]
fn moved(root: &Path, project: &Path, results: Results) -> Disk {
    let mut at = project.join("results");
    if results == Results::Figures {
        at = at.join("figures");
    }
    std::fs::create_dir_all(&at).unwrap();
    let aside = root.join("aside");
    std::fs::rename(&at, &aside).unwrap();
    let (disk, there) = if results != Results::Linked {
        std::fs::create_dir(&at).unwrap();
        (Disk::at(root, at.clone()), at)
    } else {
        let disk = Disk::new(root);
        let there = disk.0.join("LNCaP");
        std::fs::create_dir(&there).unwrap();
        std::os::unix::fs::symlink(&there, &at).unwrap();
        (disk, there)
    };
    let copied = std::process::Command::new("/bin/cp")
        .arg("-R")
        .args([aside.join("."), there])
        .status();
    assert!(copied.unwrap().success());
    disk
}

pub(super) fn groups() -> Value {
    json!(SAMPLES.map(|sample| [sample, sample.split('_').next().unwrap()]))
}

fn requests(kind: GuidedKind) -> (GuidedStepId, Vec<Value>) {
    if kind == GuidedKind::BulkAtacseq {
        return (GuidedStepId::Changed, figures::requests());
    }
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

/// Made-up counts of 200 genes or regions.
pub(super) fn numbers(ids: &str) -> String {
    let mut table = format!("gene,{}\n", SAMPLES.join(","));
    for i in 0..200 {
        let row = [3, 5, 7, 11, 13, 17].map(|by| (10 + (by * i + i / by) % 97).to_string());
        table.push_str(&format!("{ids}{:011},{}\n", i + 1, row.join(",")));
    }
    table
}

/// An analysis whose steps before this one have run.
fn analysis(root: &Path, kind: GuidedKind) -> String {
    if kind == GuidedKind::BulkAtacseq {
        return figures::analysis(root);
    }
    let project = if kind == GuidedKind::BulkRnaseq {
        let counts = root.join("LNCaP_counts.csv");
        std::fs::write(&counts, numbers("ENSG")).unwrap();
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
pub(super) struct Left {
    pub(super) step: Value,
    pub(super) card: Value,
    pub(super) files: BTreeMap<String, Vec<u8>>,
}

/// A small disk of the test's own.
#[cfg(target_os = "macos")]
struct Disk(std::path::PathBuf);

#[cfg(target_os = "macos")]
impl Disk {
    fn new(root: &Path) -> Self {
        let disk = root.join("disk");
        std::fs::create_dir(&disk).unwrap();
        Self::at(root, disk)
    }

    /// One that is there in place of the folder `disk`, which it hides.
    fn at(root: &Path, disk: std::path::PathBuf) -> Self {
        let image = root.join("disk.dmg");
        let tool = |arguments: &[&str], at: &Path| {
            let ran = std::process::Command::new("/usr/bin/hdiutil")
                .args(arguments)
                .arg(at)
                .output()
                .unwrap();
            assert!(ran.status.success(), "{ran:?}");
        };
        let small = ["create", "-size", "60m", "-fs", "HFS+", "-volname", "small"];
        tool(&small, &image);
        let there = ["attach", "-nobrowse", "-mountpoint", disk.to_str().unwrap()];
        tool(&there, &image);
        Self(disk)
    }

    /// Fills it until only so many megabytes are free.
    fn fill(&self, leave: u64) {
        use std::io::Write;
        let free = || {
            let mut tool = std::process::Command::new("/bin/df");
            let ran = tool.arg("-m").arg(&self.0).output().unwrap();
            let said = String::from_utf8(ran.stdout).unwrap();
            let last = said.lines().last().unwrap();
            last.split_whitespace()
                .nth(3)
                .unwrap()
                .parse::<u64>()
                .unwrap()
        };
        let mut file = std::fs::File::create(self.0.join("full")).unwrap();
        for size in [1 << 20, 1 << 15, 1 << 10] {
            while leave == 0 || free() > leave {
                if file.write_all(&vec![7; size]).is_err() {
                    break;
                }
            }
            let _ = file.sync_all();
        }
    }

    fn empty(&self) {
        std::fs::remove_file(self.0.join("full")).unwrap();
    }
}

#[cfg(target_os = "macos")]
impl Drop for Disk {
    fn drop(&mut self) {
        let away = ["detach", "-force"];
        let mut tool = std::process::Command::new("/usr/bin/hdiutil");
        let _ = tool.args(away).arg(&self.0).output();
    }
}

impl Tables {
    pub(super) fn new(world: World, kind: GuidedKind) -> Self {
        let (step, requests) = requests(kind);
        let requests = requests.into_iter().map(|request| {
            let what = request["plot"].as_str().or(request["action"].as_str());
            let what = what.unwrap().to_string();
            (what, serde_json::from_value(request).unwrap())
        });
        Self {
            #[cfg(target_os = "macos")]
            disk: None,
            world,
            step,
            requests: requests.collect(),
            then: if kind == GuidedKind::BulkAtacseq {
                &figures::THEN
            } else {
                &[]
            },
        }
    }

    /// Everything that a run asks for, in order.
    pub(super) fn names(&self) -> Vec<String> {
        let first = self.requests.iter().map(|(name, _)| name.clone());
        first
            .chain(self.then.iter().map(|name| name.to_string()))
            .collect()
    }

    pub(super) fn plots(&self) -> Vec<String> {
        let first = self.requests.iter();
        let first = first.filter(|(_, request)| matches!(request, QuickRequest::Plot { .. }));
        let first = first.map(|(name, _)| name.clone());
        first
            .chain(self.then.iter().map(|name| name.to_string()))
            .collect()
    }

    pub(super) fn start(&self, window: &Window) -> StepRunStart {
        let card = folder::card(Path::new(&self.world.project)).unwrap();
        StepRunStart {
            session: window.session.clone(),
            step: Some(self.step),
            words: "Working…".into(),
            requests: self.requests.iter().map(|(_, r)| r.clone()).collect(),
            card: (!self.then.is_empty()).then(|| Box::new(card)),
            ..Default::default()
        }
    }

    /// The Guide's own code, which waits before the request that `hold`
    /// names, and stops with an error in the one that `fail` does.
    pub(super) async fn window(&self) -> Window {
        let quoted = |name: &str| json!(self.world.path(name)).to_string();
        let (calls, hold, fail) = (quoted("calls"), quoted("hold"), quoted("fail"));
        let (dies, soon) = (quoted("dies"), quoted("dies-soon"));
        let code = format!(
            r#"local({{
  e <- environment(get("sandhill_quick", environment(.sandhill_quick)))
  real <- e$run_request
  e$run_request <- function(request, ...) {{
    what <- if (is.null(request$plot)) request$action else request$plot
    cat(what, "\n", file = {calls}, append = TRUE)
    # Read once, there or not: the test deletes it at any moment.
    named <- function(file)
      what %in% tryCatch(suppressWarnings(readLines(file)), error = function(e) NULL)
    while (named({hold})) Sys.sleep(0.05)
    if (named({fail})) stop("no room for it today")
    made <- real(request, ...)
    if (named({dies})) tools::pskill(Sys.getpid(), 9L)
    # As it says that it is done, or some hundredths of a second later.
    if (file.exists({soon})) system(sprintf("(sleep %s; kill -9 %d) &",
                                            readLines({soon}), Sys.getpid()))
    made
  }}
}})"#
        );
        let code = if self.then.is_empty() {
            code
        } else {
            format!("{}\n{code}", figures::STAND_IN)
        };
        self.world
            .window_with(self.requests[0].1.clone(), &code)
            .await
    }

    /// The step's tables read into the window's R, as a project that opens
    /// has them read.
    pub(super) async fn reads_results(&self, window: &Window) {
        let outputs = self.step().outputs.into_iter();
        for file in outputs.filter(|file| file.ends_with(".csv")) {
            let name = Path::new(&file).file_stem().unwrap().to_string_lossy();
            let request = json!({"action": "load", "file": file, "name": name});
            let load = Call::QuickRun {
                session: window.session.clone(),
                project: self.world.project.clone(),
                request: serde_json::from_value(request).unwrap(),
                guided_step: None,
            };
            window.client.call::<Value>(load).await.unwrap();
            self.world.idle(window).await;
        }
    }

    pub(super) fn put(&self, name: &str, what: &str) {
        std::fs::write(self.world.path(name), format!("{what}\n")).unwrap();
    }

    pub(super) fn remove(&self, name: &str) {
        std::fs::remove_file(self.world.path(name)).unwrap();
    }

    pub(super) async fn try_run(&self, window: &Window) -> Result<StepRunStarted, ClientError> {
        self.try_start(window, self.start(window)).await
    }

    pub(super) async fn try_start(
        &self,
        window: &Window,
        start: StepRunStart,
    ) -> Result<StepRunStarted, ClientError> {
        let run = Box::new(start);
        let project = self.world.project.clone();
        let start = Call::StartStepRun { project, run };
        window.client.call(start).await
    }

    pub(super) async fn run(&self, window: &Window) -> StepRun {
        self.try_run(window).await.unwrap().run.unwrap()
    }

    /// The step begun, and held as `what` is asked.
    pub(super) async fn held(&self, window: &Window, what: &str) -> StepRun {
        self.put("hold", what);
        let before = self.world.asked();
        let run = self.run(window).await;
        let at = self.names().iter().position(|name| name == what);
        let asked = before + at.unwrap() + 1;
        until(what, || self.world.asked() == asked).await;
        run
    }

    pub(super) fn step(&self) -> GuidedStep {
        let analysis = guided::read(Path::new(&self.world.project)).unwrap();
        step_result::step(&analysis, self.step).unwrap().clone()
    }

    /// Every step after this one has run, the report too.
    fn later_ran(&self) {
        let project = Path::new(&self.world.project);
        let mut analysis = guided::read(project).unwrap();
        let of_it = |step: &GuidedStep| step.id == self.step;
        let at = analysis.steps.iter().position(of_it).unwrap();
        for step in &mut analysis.steps[at + 1..] {
            step.status = GuidedStatus::Done;
        }
        guided::save(project, analysis).unwrap();
    }

    /// Whether all of those stand, or none.
    fn later_stand(&self) -> bool {
        let analysis = guided::read(Path::new(&self.world.project)).unwrap();
        let steps = analysis.steps.iter();
        let mut later = steps.skip_while(|step| step.id != self.step).skip(1);
        let stand = later.next().unwrap().status == GuidedStatus::Done;
        assert!(later.all(|step| (step.status == GuidedStatus::Done) == stand));
        stand
    }

    /// How many runs History tells of, and whether the last was stopped.
    pub(super) fn history(&self) -> (usize, bool) {
        let history = self.step().history;
        let stopped = history.last().is_some_and(|line| line.stopped_ms.is_some());
        (history.len(), stopped)
    }

    pub(super) fn left(&self) -> Left {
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
        let mut card = serde_json::to_value(folder::card(project).unwrap()).unwrap();
        card.as_object_mut().unwrap().remove("written");
        Left { step, card, files }
    }

    /// Other numbers to read from now on, so that every file comes out new.
    pub(super) fn other_numbers(&self) {
        let QuickRequest::Load { file, .. } = &self.requests[0].1 else {
            panic!("the table is read first");
        };
        let at = Path::new(&self.world.project).join(file);
        let before = std::fs::read_to_string(&at).unwrap();
        let after = if self.step != GuidedStepId::CompareGroups {
            format!("{before}ENSG00000999999,900,20,4000,600,10,7000\n")
        } else {
            let (from, to) = [("KLK3", "TMPRSS2"), ("TMPRSS2", "KLK3")]
                .into_iter()
                .find(|(from, _)| before.contains(from))
                .unwrap();
            before.replace(from, to)
        };
        std::fs::write(at, after).unwrap();
    }

    /// The step's files as they are, or nothing for one that is gone.
    pub(super) fn files(&self, of: &Left) -> BTreeMap<String, Vec<u8>> {
        let project = Path::new(&self.world.project);
        let read = |file: &String| std::fs::read(project.join(file)).unwrap_or_default();
        let names = of.files.keys();
        names.map(|file| (file.clone(), read(file))).collect()
    }

    pub(super) fn record(&self) -> String {
        let at = Path::new(&self.world.project).join(sandhill_proto::GUIDED_RECORD);
        std::fs::read_to_string(at).unwrap()
    }

    /// Whether a run has left a folder of new files, also beside the results
    /// on another disk.
    pub(super) fn leftover(&self) -> bool {
        let project = Path::new(&self.world.project);
        let beside = ["results", "results/figures"];
        let mut beside = beside
            .map(|at| project.join(at).join(".sandhill-staged"))
            .into_iter();
        self.world.staged().exists() || beside.any(|at| at.exists())
    }

    pub(super) fn script(&self) -> String {
        std::fs::read_to_string(Path::new(&self.world.project).join("steps.R")).unwrap_or_default()
    }

    /// The first run, with the window and the daemon there: what every
    /// other has to leave as well.
    pub(super) async fn undisturbed(&self, window: &mut Window) -> (Left, String) {
        self.run(window).await;
        let ended = window.ended().await;
        assert_eq!(how(&ended), StepRunHow::Finished, "{ended:?}");
        assert_eq!(self.world.asked(), self.names().len());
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
pub(super) async fn goes_on(kind: GuidedKind, results: Results, rs: Rs) {
    for mut it in tables_at(kind, results, rs).await {
        let mut window = it.window().await;
        let (first, script) = it.undisturbed(&mut window).await;
        let names = it.names();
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
pub(super) async fn until_gone(it: &Tables) {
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
/// the step's files are as they were, and a run afterwards makes it whole
/// again. Stop leaves its state as well, and the later steps' (Juanjose,
/// 2026-12-23, Q1807), but a bench Guide's comparison is put away, and one
/// whose tables came into the project waits for its figures. A figure's
/// error leaves the others to be drawn and is told.
pub(super) async fn ends_early(kind: GuidedKind, results: Results, rs: Rs) {
    let compares = kind.bench();
    for it in tables_at(kind, results, rs).await {
        let mut window = it.window().await;
        let (first, _) = it.undisturbed(&mut window).await;
        let names = it.names();
        let mut lines = 1;
        for name in &names {
            let (asked, script) = (it.world.asked(), it.script());
            it.later_ran();
            let (before, had) = (it.step().status, it.left());
            let run = it.held(&window, name).await;
            it.world.stop(&window.client, &run).await;
            let ended = window.ended().await;
            assert_eq!(how(&ended), StepRunHow::Stopped);
            assert!(!ended.end.unwrap().straight, "nothing saved was changed");
            let stands = !compares && ended.first.is_none();
            it.remove("hold");
            lines += 1;
            assert_eq!(it.history(), (lines, true), "{name}");
            if stands {
                assert_eq!(it.step().status, before);
                assert_eq!(it.left(), had);
            } else {
                assert_eq!(it.step().status, GuidedStatus::OutOfDate);
            }
            assert_eq!(it.later_stand(), stands, "{name}");
            let at = names.iter().position(|n| n == name).unwrap();
            assert_eq!(it.world.asked(), asked + at + 1, "nothing after the Stop");
            let after = it.script();
            assert!(after.starts_with(&script));
            assert!(!after[script.len()..].contains("quality\""), "{after}");
        }

        // A figure that can't be drawn.
        let plots = it.plots();
        it.run(&window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        lines += 1;
        assert_eq!(it.left(), first);
        it.put("fail", &plots[0]);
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
        it.held(&window, &plots[0]).await;
        signal("-KILL", it.world.pid().await);
        assert_eq!(how(&window.ended().await), StepRunHow::KernelEnded);
        it.remove("hold");
        // Of a step in two parts, the tables are there without a figure.
        let status = it.step().status;
        let outdated = compares || it.step().figures.is_empty();
        assert_eq!(status == GuidedStatus::OutOfDate, outdated, "{status:?}");
        assert_eq!(it.history(), (lines, false));
        let mut window = it.window().await;
        it.run(&window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        assert_eq!(it.left(), first);
    }
}

/// R killed right after each request saved what it made: every file of the
/// run before is there as it was, and nothing of this one beside it.
async fn keeps_the_old(kind: GuidedKind, results: Results) {
    for it in tables_at(kind, results, Rs::One).await {
        let mut window = it.window().await;
        let (first, script) = it.undisturbed(&mut window).await;
        it.other_numbers();
        for (name, _) in &it.requests {
            eprintln!("{name}");
            it.put("dies", name);
            it.run(&window).await;
            assert_eq!(how(&window.ended().await), StepRunHow::KernelEnded);
            it.remove("dies");
            assert_eq!(it.files(&first), first.files, "{name}");
            assert_eq!(it.history(), (1, false));
            assert!(it.script().starts_with(&script));
            assert!(!it.leftover());
            window = it.window().await;
        }
        it.run(&window).await;
        assert_eq!(how(&window.ended().await), StepRunHow::Finished);
        for (file, bytes) in it.left().files {
            assert_ne!(Some(&bytes), first.files.get(&file), "{file} is new");
        }
        assert!(!it.script().contains("staged"));
        assert!(!it.record().contains("staged"));
    }
}

/// The same for a request that a window waits for: R killed as soon as it
/// saved, or an error, leaves the file before; the answer brings the new.
#[tokio::test]
async fn what_a_window_asks_for_keeps_the_old_file_until_the_end() {
    for it in tables_in_one(GuidedKind::Rtqpcr).await {
        let mut window = it.window().await;
        let (first, script) = it.undisturbed(&mut window).await;
        it.other_numbers();
        for fails in [Some("dies"), Some("fail"), None] {
            let said = {
                let mut last = Ok(Value::Null);
                for (name, request) in &it.requests[..2] {
                    if let Some(how) = fails.filter(|_| name == "qpcr_compare") {
                        it.put(how, name);
                    }
                    it.world.idle(&window).await;
                    let ask = Call::QuickRun {
                        session: window.session.clone(),
                        project: it.world.project.clone(),
                        request: request.clone(),
                        guided_step: Some(it.step),
                    };
                    last = window.client.call::<Value>(ask).await;
                }
                last
            };
            assert!(!it.leftover(), "{fails:?}");
            let same = it.files(&first) == first.files;
            let lines = it.script().matches("qpcr_compare").count();
            let before = script.matches("qpcr_compare").count();
            if let Some(how) = fails {
                it.remove(how);
                assert!(same, "{how}");
                let failed = said.is_err() || !said.as_ref().unwrap()["problem"].is_null();
                assert!(failed, "{said:?}");
                assert_eq!(lines, before);
            } else {
                assert!(!same && lines == before + 1, "{said:?}");
                assert!(!said.unwrap().to_string().contains("staged"));
            }
            if fails == Some("dies") {
                window = it.window().await;
            }
        }
    }
}

/// A full disk: a step that has no room beside its old results says so
/// before it begins, and one that finds it full says that. Every file of
/// the run before is there as it was.
#[cfg(target_os = "macos")]
async fn says_when_the_disk_is_full(kind: GuidedKind, results: Results) {
    let mut all = Vec::new();
    if results == Results::Inside {
        // The whole project is on it.
        for kernel in r_kernels(kind, Rs::One).await {
            let mut disk = None;
            let on_it = |root: &Path| {
                let small = disk.insert(Disk::new(root));
                analysis(&small.0, kind)
            };
            let world = World::with(GuidedLanguage::R, &kernel.name, on_it).await;
            let mut it = Tables::new(world, kind);
            it.disk = disk;
            all.push(it);
        }
    } else {
        all = tables_at(kind, results, Rs::One).await;
    }
    for it in all {
        let disk = it.disk.as_ref().unwrap();
        let mut window = it.window().await;
        let (mut first, _) = it.undisturbed(&mut window).await;
        it.other_numbers();

        // Figures alone are small enough to try.
        if kind != GuidedKind::BulkRnaseq {
            disk.fill(10);
            it.run(&window).await;
            let ended = window.ended().await;
            assert_eq!(how(&ended), StepRunHow::Failed);
            let why = ended.end.unwrap().error.unwrap();
            assert!(
                why.starts_with("There isn't enough room on the disk."),
                "{why}"
            );
            assert_eq!(it.files(&first), first.files);
            disk.empty();
        }

        let mut runs = 1;
        for (name, _) in &it.requests[1..] {
            eprintln!("{name}");
            let run = it.held(&window, name).await;
            disk.fill(0);
            it.remove("hold");
            // The run before is told of again once it is written.
            let end = loop {
                let ended = window.ended().await;
                if ended.id == run.id {
                    break ended.end.unwrap();
                }
            };
            // Small files may still fit, and their record not when it is on
            // the same disk.
            if end.how == StepRunHow::Finished {
                assert_eq!(
                    end.unwritten.is_some(),
                    results == Results::Inside,
                    "{end:?}"
                );
                runs += 1;
                it.other_numbers();
            } else {
                assert_eq!(it.files(&first), first.files, "{name}");
                assert_eq!(it.history(), (runs, false));
                let why = end.error.unwrap();
                assert!(why.contains("The disk is full"), "{why}");
            }
            disk.empty();
            // What couldn't be written into the record then is now.
            let run = it.world.current(&window.client).await;
            assert_eq!(run.and_then(|run| run.end?.unwritten), None);
            assert_eq!(it.history(), (runs, false));
            assert!(!it.leftover());
            first.files = it.files(&first);
        }
        let run = it.run(&window).await;
        while window.ended().await.id != run.id {}
        assert_eq!(it.history(), (runs + 1, false));
        for (file, bytes) in it.left().files {
            assert_ne!(Some(&bytes), first.files.get(&file), "{file} is new");
        }
    }
}

/// The daemon killed as it puts the files in their places, one by one: the
/// next start puts the rest there too, and the record with them.
async fn puts_all_in_place(kind: GuidedKind, results: Results) {
    for mut it in tables_at(kind, results, Rs::One).await {
        let mut window = it.window().await;
        let (first, _) = it.undisturbed(&mut window).await;
        it.other_numbers();
        for file in 1..=first.files.len() {
            it.world.close(window).await;
            until_gone(&it).await;
            window = it.window().await;
            it.world.hold_in_place();
            let (before, runs) = (it.files(&first), it.history().0);
            it.run(&window).await;
            let changed = |it: &Tables| {
                let now = it.files(&first);
                now.iter()
                    .filter(|(name, bytes)| before[*name] != **bytes)
                    .count()
            };
            let there = || changed(&it) >= file;
            it.world.held_in_place("a file is changed", there).await;
            it.world.kill().await;
            it.world.let_in_place();
            assert_eq!((changed(&it), it.history().0), (file, runs));
            it.world.restart();
            assert_eq!(how(&it.world.opened_after().await), StepRunHow::Finished);
            assert_eq!(changed(&it), first.files.len(), "all of the new ones");
            assert_eq!(it.history().0, runs + 1);
            assert!(!it.leftover());
            it.other_numbers();
            window = it.world.window().await;
        }
    }
}

#[tokio::test]
async fn a_bulk_quality_check_goes_on_at_every_request() {
    goes_on(GuidedKind::BulkRnaseq, Results::Inside, Rs::One).await;
}

#[tokio::test]
async fn a_pcr_comparison_goes_on_at_every_request() {
    goes_on(GuidedKind::Rtqpcr, Results::Inside, Rs::One).await;
}

/// The one of these with a blot's own files. What is left of a comparison
/// that ended early is in `a_run_leaves_one_outcome_once`.
#[tokio::test]
async fn a_blots_comparison_goes_on_at_every_request() {
    goes_on(GuidedKind::WesternBlot, Results::Inside, Rs::One).await;
}

#[tokio::test]
async fn a_bulk_quality_check_that_ends_early_says_so() {
    ends_early(GuidedKind::BulkRnaseq, Results::Inside, Rs::One).await;
}

#[tokio::test]
async fn a_pcr_comparison_that_ends_early_is_put_away() {
    ends_early(GuidedKind::Rtqpcr, Results::Inside, Rs::One).await;
}

#[tokio::test]
async fn a_bulk_quality_check_keeps_the_old_files_until_the_end() {
    keeps_the_old(GuidedKind::BulkRnaseq, Results::Inside).await;
}

#[tokio::test]
async fn a_bulk_quality_check_is_put_in_place_as_one() {
    puts_all_in_place(GuidedKind::BulkRnaseq, Results::Inside).await;
}

#[tokio::test]
async fn a_pcr_comparison_keeps_the_old_files_until_the_end() {
    keeps_the_old(GuidedKind::Rtqpcr, Results::Inside).await;
}

#[tokio::test]
async fn a_pcr_comparison_is_put_in_place_as_one() {
    puts_all_in_place(GuidedKind::Rtqpcr, Results::Inside).await;
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_bulk_quality_check_on_a_full_disk_says_so() {
    says_when_the_disk_is_full(GuidedKind::BulkRnaseq, Results::Inside).await;
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_pcr_comparison_on_a_full_disk_says_so() {
    says_when_the_disk_is_full(GuidedKind::Rtqpcr, Results::Inside).await;
}

/// The same where the results are on another disk than the analysis, as a
/// server's data disk that `results` leads to: the new files are kept there
/// until all of them are complete.
#[cfg(target_os = "macos")]
mod on_another_disk {
    use super::*;

    const KIND: GuidedKind = GuidedKind::Rtqpcr;

    #[tokio::test]
    async fn the_old_files_stay_until_the_end() {
        tokio::join!(
            keeps_the_old(KIND, Results::Mounted),
            keeps_the_old(KIND, Results::Linked),
            keeps_the_old(GuidedKind::BulkRnaseq, Results::Figures),
        );
    }

    #[tokio::test]
    async fn the_new_ones_are_put_in_place_as_one() {
        tokio::join!(
            puts_all_in_place(KIND, Results::Mounted),
            puts_all_in_place(KIND, Results::Linked),
            puts_all_in_place(GuidedKind::BulkRnaseq, Results::Figures),
        );
    }

    #[tokio::test]
    async fn a_step_that_ends_early_changes_nothing() {
        tokio::join!(
            ends_early(KIND, Results::Mounted, Rs::One),
            ends_early(GuidedKind::BulkRnaseq, Results::Linked, Rs::One),
        );
    }

    #[tokio::test]
    async fn a_step_goes_on_at_every_request() {
        goes_on(KIND, Results::Linked, Rs::One).await;
    }

    #[tokio::test]
    async fn a_full_one_is_said() {
        tokio::join!(
            says_when_the_disk_is_full(KIND, Results::Mounted),
            says_when_the_disk_is_full(KIND, Results::Linked),
        );
    }

    /// The link is still one afterwards; a folder that can't be written to,
    /// or a disk that is away, is said before R is asked for anything.
    #[tokio::test]
    async fn one_that_cant_take_them_is_said_first() {
        use std::os::unix::fs::PermissionsExt;
        for it in tables_at(KIND, Results::Linked, Rs::One).await {
            let mut window = it.window().await;
            let (first, script) = it.undisturbed(&mut window).await;
            it.other_numbers();
            let results = Path::new(&it.world.project).join("results");
            let there = std::fs::read_link(&results).expect("a link stays a link");
            let mode = |at: &Path, mode| {
                std::fs::set_permissions(at, std::fs::Permissions::from_mode(mode)).unwrap();
            };
            let asked = it.world.asked();
            // The table is still read, then nothing is worked out.
            let refused = async |window: &mut Window| {
                it.run(window).await;
                let ended = window.ended().await.end.unwrap();
                assert_eq!(ended.how, StepRunHow::Failed);
                ended.error.unwrap()
            };
            mode(&there, 0o555);
            let why = refused(&mut window).await;
            mode(&there, 0o755);
            let said = "Sandhill could not make a folder in results, which is on another disk:";
            assert!(why.starts_with(said), "{why}");
            assert!(why.contains("Nothing already saved was changed"), "{why}");
            assert_eq!(it.files(&first), first.files);
            let away = there.with_file_name("away");
            std::fs::rename(&there, &away).unwrap();
            let why = refused(&mut window).await;
            std::fs::rename(&away, &there).unwrap();
            assert!(why.starts_with("results leads to "), "{why}");
            assert!(why.contains("Connect the disk"), "{why}");
            assert_eq!(it.files(&first), first.files);
            assert!(it.world.asked() <= asked + 2, "nothing was worked out");
            let now = it.script();
            let added = now.strip_prefix(&script).unwrap();
            assert!(!added.contains("qpcr_compare"), "only reading: {added}");
            assert!(!it.leftover());
            it.run(&window).await;
            assert_eq!(how(&window.ended().await), StepRunHow::Finished);
            assert_ne!(it.files(&first), first.files);
            assert_eq!(std::fs::read_link(&results).unwrap(), there);
            assert!(!it.leftover());
        }
    }
}
