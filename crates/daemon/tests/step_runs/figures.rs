//! The steps with tables, then figures (Juanjose, 2026-12-23,
//! `docs/design/done/guide-background-plan.md`, phase 4): the tables go into
//! their places at one moment and the figures drawn from them at another,
//! so that no figure is ever beside other tables than its own. Also new
//! cutoffs, and figures drawn again. The comparison and the drawing are
//! stand-ins of a few lines in the Guide's own code, so that they need no
//! packages; `app/tests/step_runs.rs` runs real ones through the window.

use std::collections::BTreeMap;
use std::path::Path;

use sandhill_daemon::quick::{folder, guided, step_result, step_undrawn};
use sandhill_proto::{
    Call, GuidedKind, GuidedStatus, GuidedStepId, QuickCutoffs, QuickRequest, StepRunHow,
    StepRunStart, StepRunWork, draws_figure,
};
use serde_json::{Value, json};

use super::tables::{
    Results, SAMPLES, Tables, ends_early, goes_on, groups, numbers, tables, tables_in_one,
    until_gone,
};
use super::{Rs, Window, how, signal, until};

const KIND: GuidedKind = GuidedKind::BulkAtacseq;
const COUNTS: &str = "LNCaP_regions";
const RESULTS: &str = "LNCaP_regions_R1881_vs_Vehicle";
const NORMALIZED: &str = "LNCaP_regions_normalized";
/// In the order that the daemon asks for them.
pub(super) const THEN: [&str; 3] = ["ma", "volcano", "results_heatmap"];

/// The comparison of two groups' means, and a plot that shows the numbers
/// and the settings that it was drawn with. Neither needs a package or
/// PubOmixR's style, so the daemon's look for the step's own packages, which
/// loads them all in every new R, is told that they are there.
pub(super) const STAND_IN: &str = r#"attach(list(requireNamespace = function(...) TRUE), name = "stand-in")
local({
  e <- environment(get("sandhill_quick", environment(.sandhill_quick)))
  e$plot_style_problem <- function() NULL
  real <- e$run
  e$run <- function(request, render) {
    s <- request$settings
    if (identical(request$action, "differential")) {
      counts <- get(request$table, envir = .GlobalEnv)
      logged <- log2(as.matrix(counts[, unlist(s$samples)]) + 1)
      up <- grepl("R1881", colnames(logged))
      change <- rowMeans(logged[, up]) - rowMeans(logged[, !up])
      keep <- function(name, tab, changed = NULL) {
        utils::write.csv(tab, file.path(s$directory, paste0(name, ".csv")), row.names = FALSE)
        list(table = e$describe_table(name, tab), gene = "gene", changed = changed)
      }
      dir.create(s$directory, showWarnings = FALSE, recursive = TRUE)
      results <- data.frame(gene = counts$gene, baseMean = rowMeans(logged),
                            log2FoldChange = change, pvalue = 2^-abs(change) / 10,
                            padj = 2^-abs(change))
      return(list(
        tables = I(list(keep(s$outputs[[1L]]$name, results, sum(abs(change) > s$cutoffs$lfc)),
                        keep(s$normalized, data.frame(gene = counts$gene, logged)))),
        facts = list(formula = "~ group", test = "no test", methods = "Made for a test.")))
    }
    if (identical(request$action, "plot")) {
      tab <- get(request$table, envir = .GlobalEnv)
      said <- paste(request$plot, s$cutoffs$padj, s$colours$higher, s$figure$title)
      render(tab, draw = function(tab) graphics::plot(tab$log2FoldChange, main = said))
      return(list(sentence = paste0("Drawn at ", s$cutoffs$padj, "."),
                  facts = list(up = sum(tab$log2FoldChange > s$cutoffs$lfc), down = 0L)))
    }
    real(request, render)
  }
})"#;

pub(super) fn requests() -> Vec<Value> {
    let file = format!("data/{COUNTS}.csv");
    vec![
        json!({"action": "load", "file": file, "name": COUNTS}),
        json!({"action": "differential", "table": COUNTS, "settings": {
            "method": "deseq2",
            "design": {"formula": "~ group", "factors": [
                {"name": "group", "levels": ["Vehicle", "R1881"], "assignments": groups()},
            ]},
            "gene": "gene", "samples": SAMPLES, "cutoffs": QuickCutoffs::default(),
            "outputs": [{
                "name": RESULTS,
                "comparison": {"higher": "R1881", "lower": "Vehicle"},
                "contrast": {
                    "kind": "levels", "factor": "group", "higher": "R1881", "lower": "Vehicle",
                },
            }],
            "normalized": NORMALIZED, "directory": "results",
        }}),
    ]
}

/// An analysis whose steps before this one have run.
pub(super) fn analysis(root: &Path) -> String {
    let project = guided::create_plan(KIND, &root.to_string_lossy(), "LNCaP").unwrap();
    std::fs::create_dir_all(project.join("data")).unwrap();
    std::fs::write(project.join(format!("data/{COUNTS}.csv")), numbers("peak")).unwrap();
    let mut analysis = guided::read(&project).unwrap();
    let before = |step: &&mut sandhill_proto::GuidedStep| step.id != GuidedStepId::Changed;
    for step in analysis.steps.iter_mut().take_while(before) {
        step.status = GuidedStatus::Done;
    }
    guided::save(&project, analysis).unwrap();
    project.to_string_lossy().into_owned()
}

/// Every file of the project's results, by its name there.
fn all_files(it: &Tables) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    for folder in ["results", "results/figures"] {
        let at = Path::new(&it.world.project).join(folder);
        for file in std::fs::read_dir(at).into_iter().flatten().flatten() {
            if file.file_type().unwrap().is_file() {
                let name = file.file_name().to_string_lossy().into_owned();
                files.insert(name, std::fs::read(file.path()).unwrap());
            }
        }
    }
    files
}

fn drawn(files: &BTreeMap<String, Vec<u8>>) -> usize {
    files.keys().filter(|name| name.ends_with(".png")).count()
}

/// The project has all of `before`, all of `after`, or the tables of
/// `after` without a figure; and what its record says of them is so.
fn as_one(
    it: &Tables,
    before: &BTreeMap<String, Vec<u8>>,
    after: &BTreeMap<String, Vec<u8>>,
) -> &'static str {
    let now = all_files(it);
    let step = it.step();
    let plots = |r: &&QuickRequest| matches!(r, QuickRequest::Plot { .. });
    let asked = step.requests.iter().filter(plots).count();
    assert_eq!(asked, THEN.len(), "the record says what belongs to it");
    let tables = |files: &BTreeMap<String, Vec<u8>>| {
        let mut files = files.clone();
        files.retain(|name, _| !name.ends_with(".png"));
        files
    };
    if now == *before || now == *after {
        assert_eq!(step.figures.len(), THEN.len());
        if now == *before { "old" } else { "new" }
    } else {
        assert_eq!(now, tables(after), "tables without a figure");
        assert!(step.figures.is_empty());
        assert_eq!(step.status, GuidedStatus::OutOfDate);
        "tables"
    }
}

/// The step run to its end: its tables are in this window's R, as when a
/// project opens.
async fn runs(it: &Tables, window: &mut Window) {
    let run = it.run(window).await;
    let ended = loop {
        // The one before is told of again as the project opens.
        let ended = window.ended().await;
        if ended.id == run.id {
            break ended;
        }
    };
    assert_eq!(how(&ended), StepRunHow::Finished);
}

/// What the run leaves of the numbers there are now.
async fn new_files(it: &Tables, window: &mut Window) -> BTreeMap<String, Vec<u8>> {
    runs(it, window).await;
    all_files(it)
}

#[tokio::test]
async fn a_comparison_goes_on_at_every_request() {
    goes_on(KIND, Results::Inside, Rs::Each).await;
}

#[tokio::test]
async fn a_comparison_that_ends_early_says_so() {
    ends_early(KIND, Results::Inside, Rs::Each).await;
}

/// R killed right after each request saved what it made, and Stop as each
/// one runs: the old results stay until the new tables are there, and then
/// no figure is left of the old ones.
#[tokio::test]
async fn figures_are_never_beside_other_tables() {
    for it in tables_in_one(KIND).await {
        let mut window = it.window().await;
        it.undisturbed(&mut window).await;
        let names = it.names();
        let mut lines = 1;
        for (at, name) in names.iter().enumerate() {
            for killed in [true, false] {
                eprintln!("{name}, R killed: {killed}");
                let old = all_files(&it);
                it.other_numbers();
                let run = if killed {
                    it.put("dies", name);
                    it.run(&window).await
                } else {
                    let run = it.held(&window, name).await;
                    it.world.stop(&window.client, &run).await;
                    run
                };
                let ended = window.ended().await;
                assert_eq!(ended.id, run.id);
                let expected = if killed {
                    StepRunHow::KernelEnded
                } else {
                    StepRunHow::Stopped
                };
                assert_eq!(how(&ended), expected);
                it.remove(if killed { "dies" } else { "hold" });
                assert!(!it.leftover());
                lines += usize::from(!killed);
                assert_eq!(it.history(), (lines, !killed && lines > 1));
                let now = all_files(&it);
                if killed {
                    window = it.window().await;
                }
                let first = ended.first.is_some();
                // What a first part puts on the card is told with it.
                assert_eq!(first, at >= 2);
                let new = new_files(&it, &mut window).await;
                lines += 1;
                assert_eq!(it.history(), (lines, false));
                assert_eq!(drawn(&now), if first { 0 } else { THEN.len() });
                let tables = |files: &BTreeMap<String, Vec<u8>>| {
                    let tables = files.iter().filter(|(name, _)| !name.ends_with(".png"));
                    tables
                        .map(|(name, bytes)| (name.clone(), bytes.clone()))
                        .collect::<Vec<_>>()
                };
                assert_ne!(tables(&old), tables(&new));
                assert_eq!(tables(&now), tables(if first { &new } else { &old }));
            }
        }
    }
}

/// R lost between two requests was lost, and didn't fail at the figures
/// that were left: it takes a moment until that is known.
#[tokio::test]
async fn an_r_that_ends_between_two_requests_was_lost() {
    for it in tables(KIND).await {
        let mut window = it.window().await;
        it.undisturbed(&mut window).await;
        for after in ["0", "0.02", "0.04", "0.06", "0.1", "0.2"] {
            it.put("dies-soon", after);
            it.run(&window).await;
            let ended = window.ended().await;
            let error = ended.end.as_ref().and_then(|end| end.error.clone());
            assert_eq!(how(&ended), StepRunHow::KernelEnded, "{after}: {error:?}");
            assert!(!it.leftover());
            it.remove("dies-soon");
            window = it.window().await;
        }
        runs(&it, &mut window).await;
    }
}

/// The daemon killed as it puts files into their places, one by one, at
/// both moments: the next start has all of a moment's, and goes on.
#[tokio::test]
async fn each_moments_files_are_put_in_place_as_one() {
    for mut it in tables_in_one(KIND).await {
        let mut window = it.window().await;
        it.undisturbed(&mut window).await;
        let runs = 2 + THEN.len();
        for at in 1..=runs {
            eprintln!("killed after {at} of its files");
            it.world.close(window).await;
            until_gone(&it).await;
            window = it.window().await;
            it.world.hold_in_place();
            let old = all_files(&it);
            it.other_numbers();
            it.run(&window).await;
            // New tables, or a figure where the tables took them away.
            let there = |it: &Tables| {
                let now = all_files(it);
                let table = |name: &str| now.get(name) != old.get(name);
                let tables = [RESULTS, NORMALIZED].map(|name| table(&format!("{name}.csv")));
                let tables = tables.into_iter().filter(|new| *new).count();
                let figures = now.iter().filter(|(name, bytes)| {
                    name.ends_with(".png") && old.get(*name) != Some(*bytes)
                });
                tables + figures.count()
            };
            let there = || there(&it) >= at;
            it.world.held_in_place("a file is there", there).await;
            it.world.kill().await;
            it.world.let_in_place();
            it.world.restart();
            assert_eq!(how(&it.world.opened_after().await), StepRunHow::Finished);
            assert!(!it.leftover());
            assert_eq!(it.history(), (2 * at, false));
            let now = all_files(&it);
            window = it.world.window().await;
            let new = new_files(&it, &mut window).await;
            assert_eq!(now, new);
            assert_eq!(as_one(&it, &old, &new), "new");
        }
    }
}

/// The window closed or the daemon killed between the tables and the
/// figures, or between two figures: at that moment the project has the new
/// tables and none of the figures.
#[tokio::test]
async fn between_tables_and_figures_the_project_is_whole() {
    for mut it in tables_in_one(KIND).await {
        let mut window = it.window().await;
        it.undisturbed(&mut window).await;
        for name in THEN {
            let old = all_files(&it);
            it.other_numbers();
            it.held(&window, name).await;
            it.world.kill().await;
            let between = all_files(&it);
            assert_eq!(drawn(&between), 0, "{name}");
            let step = it.step();
            assert_eq!(step.status, GuidedStatus::OutOfDate);
            assert!(step.figures.is_empty() && step.outputs.len() == 2);
            it.remove("hold");
            it.world.restart();
            let ended = it.world.opened_after().await;
            assert_eq!(how(&ended), StepRunHow::Finished);
            let after = all_files(&it);
            assert_eq!(as_one(&it, &old, &after), "new");
            for (file, bytes) in between {
                assert_eq!(after[&file], bytes);
            }
            window = it.world.window().await;
        }
    }
}

/// The step's figures as the record has them, changed by `change`.
fn figures(it: &Tables, change: impl Fn(&mut sandhill_proto::QuickSettings)) -> Vec<QuickRequest> {
    let mut requests = it.step().requests;
    requests.retain(|request| matches!(request, QuickRequest::Plot { .. }));
    for request in &mut requests {
        if let QuickRequest::Plot { settings, .. } = request {
            change(settings);
        }
    }
    requests
}

fn titled(it: &Tables, window: &Window, title: &str) -> StepRunStart {
    let requests = figures(it, |settings| {
        let mut figure = settings.figure.clone().unwrap_or_default();
        figure.title = Some(title.into());
        settings.figure = Some(figure);
    });
    StepRunStart {
        session: window.session.clone(),
        words: "Drawing the figures again…".into(),
        work: StepRunWork::Redraw {
            steps: vec![it.step; requests.len()],
        },
        requests,
        ..Default::default()
    }
}

/// The titles that the record has for the figures there are.
fn titles(it: &Tables) -> Vec<Option<String>> {
    let step = it.step();
    let shown = |request: &&QuickRequest| step.figures.iter().any(|f| draws_figure(request, f));
    let titles = step.requests.iter().filter(shown).map(|request| {
        let QuickRequest::Plot { settings, .. } = request else {
            panic!("a figure is drawn by a plot");
        };
        settings.figure.as_ref().and_then(|f| f.title.clone())
    });
    titles.collect()
}

/// Figures drawn again, and Stop, a lost R, an error, a closed window or a
/// killed daemon at the second: each figure changes with what the record
/// says of it, or not at all.
#[tokio::test]
async fn figures_drawn_again_change_one_by_one() {
    for mut it in tables_in_one(KIND).await {
        let mut window = it.window().await;
        it.undisturbed(&mut window).await;
        let left = |it: &Tables| (it.step().status, it.history(), it.step().last_run_ms);
        for (round, end) in ["stop", "dies", "fail", "close", "kill"].iter().enumerate() {
            eprintln!("{end}");
            let title = format!("Round {round}");
            let as_left = left(&it);
            let before = (all_files(&it), titles(&it));
            let start = titled(&it, &window, &title);
            it.put("hold", THEN[1]);
            let asked = it.world.asked();
            let begun = it.try_start(&window, start).await.unwrap().run.unwrap();
            until("the second", || it.world.asked() == asked + 2).await;
            let mut ended = match *end {
                "stop" => {
                    it.world.stop(&window.client, &begun).await;
                    Some(window.ended().await)
                }
                "dies" => {
                    signal("-KILL", it.world.pid().await);
                    Some(window.ended().await)
                }
                "fail" => {
                    it.put("fail", THEN[1]);
                    it.remove("hold");
                    Some(window.ended().await)
                }
                _ => None,
            };
            if ended.is_none() {
                assert_eq!(before.0, all_files(&it), "all at the end");
                if *end == "kill" {
                    it.world.kill().await;
                    it.remove("hold");
                    it.world.restart();
                } else {
                    it.world.close(window).await;
                    it.remove("hold");
                    until_gone(&it).await;
                }
                ended = Some(it.world.opened_after().await);
                window = if *end == "kill" {
                    it.world.window().await
                } else {
                    it.window().await
                };
            }
            let ended = ended.unwrap();
            let expected = match *end {
                "stop" => (StepRunHow::Stopped, vec![0]),
                "dies" => (StepRunHow::KernelEnded, vec![0]),
                "fail" => (StepRunHow::Failed, vec![0, 2]),
                _ => (StepRunHow::Finished, vec![0, 1, 2]),
            };
            assert_eq!(how(&ended), expected.0, "{ended:?}");
            for file in ["hold", "fail"] {
                let _ = std::fs::remove_file(it.world.path(file));
            }
            assert_eq!(ended.end.unwrap().figures.len(), expected.1.len());
            let now = (all_files(&it), titles(&it));
            for (i, was) in before.1.iter().enumerate() {
                let new = expected.1.contains(&i);
                assert_eq!(
                    now.1[i].as_ref(),
                    if new { Some(&title) } else { was.as_ref() }
                );
            }
            let changed = now
                .0
                .iter()
                .filter(|(file, bytes)| before.0[*file] != **bytes);
            assert_eq!(changed.count(), expected.1.len());
            assert_eq!(left(&it), as_left, "the step itself is as it was");
            assert!(!it.leftover());
            if *end == "dies" {
                window = it.window().await;
            }
            if ["dies", "close"].contains(end) {
                runs(&it, &mut window).await;
            }
        }
    }
}

/// New cutoffs, and Stop, a lost R, an error, or a daemon killed as it puts
/// the figures into their places: cutoffs, counts and figures change
/// together or not at all, and the comparison isn't run again.
#[tokio::test]
async fn new_cutoffs_change_with_their_figures() {
    for mut it in tables_in_one(KIND).await {
        let mut window = it.window().await;
        it.undisturbed(&mut window).await;
        let ran = (it.step().last_run_ms, it.history());
        let ends = ["stop", "dies", "fail", "1", "2", "3", "none"];
        for (round, end) in ends.iter().enumerate() {
            eprintln!("{end}");
            let cutoffs = QuickCutoffs {
                padj: (round + 1) as f64 / 100.0,
                lfc: 0.25,
            };
            let files = end.parse::<usize>().ok();
            if files.is_some() {
                it.world.close(window).await;
                until_gone(&it).await;
                window = it.window().await;
                runs(&it, &mut window).await;
                it.world.hold_in_place();
            }
            let state = |it: &Tables| {
                let card = folder::card(Path::new(&it.world.project)).unwrap();
                let step = it.step();
                (step.requests, step.sentence, step.facts, card.cutoffs)
            };
            let before = (all_files(&it), state(&it));
            let lines = it.history();
            let start = StepRunStart {
                session: window.session.clone(),
                step: Some(it.step),
                words: "Updating changed genes and figures…".into(),
                work: StepRunWork::Cutoffs {
                    cutoffs,
                    colours: None,
                    then: Vec::new(),
                },
                requests: figures(&it, |settings| settings.cutoffs = cutoffs),
                ..Default::default()
            };
            if ["stop", "dies"].contains(end) {
                it.put("hold", THEN[1]);
            } else if *end == "fail" {
                it.put("fail", THEN[1]);
            }
            let asked = it.world.asked();
            let begun = it.try_start(&window, start).await.unwrap().run.unwrap();
            let changed = |it: &Tables| {
                let now = all_files(it);
                let new = now
                    .iter()
                    .filter(|(file, bytes)| before.0[*file] != **bytes);
                new.count()
            };
            let ended = if let Some(files) = files {
                let there = || changed(&it) >= files;
                it.world.held_in_place("a figure is there", there).await;
                it.world.kill().await;
                it.world.let_in_place();
                it.world.restart();
                let ended = it.world.opened_after().await;
                window = it.world.window().await;
                ended
            } else {
                if ["stop", "dies"].contains(end) {
                    until("the second", || it.world.asked() == asked + 2).await;
                }
                match *end {
                    "stop" => it.world.stop(&window.client, &begun).await,
                    "dies" => signal("-KILL", it.world.pid().await),
                    _ => {}
                }
                window.ended().await
            };
            for file in ["hold", "fail"] {
                let _ = std::fs::remove_file(it.world.path(file));
            }
            let expected = match *end {
                "stop" => StepRunHow::Stopped,
                "dies" => StepRunHow::KernelEnded,
                "fail" => StepRunHow::Failed,
                _ => StepRunHow::Finished,
            };
            assert_eq!(how(&ended), expected, "{ended:?}");
            assert_eq!(
                it.world.asked(),
                asked
                    + if expected == StepRunHow::Finished || *end == "fail" {
                        3
                    } else {
                        2
                    }
            );
            let now = state(&it);
            if expected == StepRunHow::Finished {
                assert_eq!(changed(&it), THEN.len());
                assert_eq!(now.3, cutoffs);
                assert_eq!(
                    now.1.unwrap(),
                    format!("R1881 vs Vehicle: Drawn at {}.", cutoffs.padj)
                );
                let all_at = figures(&it, |settings| settings.cutoffs = cutoffs);
                assert_eq!(all_at, figures(&it, |_| ()));
            } else {
                assert_eq!((all_files(&it), now), before);
            }
            assert_eq!(it.step().status, GuidedStatus::Done);
            assert_eq!(it.history(), lines);
            assert!(!it.leftover());
            if *end == "dies" {
                window = it.window().await;
                runs(&it, &mut window).await;
            }
        }
        assert!(ran.0.is_some() && ran.1 == (1, false));
    }
}

/// Whether `at` can be changed: locked as in Finder, or read-only.
fn shut(at: &Path, how: &str, on: bool) {
    use std::os::unix::fs::PermissionsExt;
    if how == "locked" {
        let flag = if on { "uchg" } else { "nouchg" };
        let mut tool = std::process::Command::new("/usr/bin/chflags");
        assert!(tool.arg(flag).arg(at).status().unwrap().success());
    } else {
        let mode = match (on, at.is_dir()) {
            (true, true) => 0o555,
            (true, false) => 0o444,
            (false, true) => 0o755,
            (false, false) => 0o644,
        };
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(mode)).unwrap();
    }
}

/// An older figure that can't be taken away, or its folder: the new tables
/// wait, every file and the record stay as they were, and it says which
/// one it is. Once that is free, the project opened again has all of the
/// new ones.
#[tokio::test]
async fn a_figure_that_cant_go_keeps_the_new_tables_waiting() {
    for it in tables_in_one(KIND).await {
        let mut window = it.window().await;
        it.undisturbed(&mut window).await;
        let figure = it.step().figures[1].file.clone();
        let project = Path::new(&it.world.project).to_owned();
        let ways = [
            ("read-only", project.join(&figure)),
            ("read-only", project.join("results/figures")),
            #[cfg(target_os = "macos")]
            ("locked", project.join(&figure)),
            #[cfg(target_os = "macos")]
            ("locked", project.join("results/figures")),
        ];
        for (how, at) in ways {
            eprintln!("{how}: {}", at.display());
            let (old, record) = (all_files(&it), it.record());
            it.other_numbers();
            shut(&at, how, true);
            let run = it.run(&window).await;
            let ended = window.ended().await;
            let (now, said) = (all_files(&it), it.record());
            shut(&at, how, false);
            assert_eq!(ended.id, run.id);
            assert!(ended.first.is_none(), "nothing is there yet");
            let why = ended.end.unwrap().unwritten.expect("it waits");
            assert!(why.contains("results/figures/"), "{why}");
            assert!(at.is_dir() || why.starts_with(&figure), "{why}");
            assert!(
                why.ends_with(" is locked, or not yours to change."),
                "{why}"
            );
            assert_eq!(now, old);
            assert_eq!(said, record);

            // Its figures are drawn once the tables are there.
            it.world.current(&window.client).await;
            let ended = loop {
                let ended = window.ended().await;
                if ended.end.as_ref().unwrap().unwritten.is_none() {
                    break ended;
                }
            };
            assert_eq!(how_ended(&ended, &run.id), StepRunHow::Finished);
            let new = all_files(&it);
            assert_eq!(as_one(&it, &old, &new), "new");
            for (file, bytes) in &old {
                assert_ne!(new.get(file), Some(bytes), "{file} is new");
            }
            assert!(!it.leftover());
        }
    }
}

fn how_ended(run: &sandhill_proto::StepRun, id: &str) -> StepRunHow {
    assert_eq!(run.id, id);
    how(run)
}

/// A report written while figures are drawn, as from another Mac, shows the
/// ones before: it is out of date once the new ones are there.
#[tokio::test]
async fn a_report_written_before_the_figures_is_out_of_date() {
    for it in tables_in_one(KIND).await {
        let mut window = it.window().await;
        it.undisturbed(&mut window).await;
        let project = Path::new(&it.world.project);
        let report = || {
            let analysis = guided::read(project).unwrap();
            let step = step_result::step(&analysis, GuidedStepId::Report);
            step.unwrap().status
        };
        for own in [true, false] {
            if own {
                it.other_numbers();
                it.held(&window, THEN[1]).await;
            } else {
                it.put("hold", THEN[1]);
                let asked = it.world.asked();
                let start = titled(&it, &window, "Again");
                it.try_start(&window, start).await.unwrap().run.unwrap();
                until("the second", || it.world.asked() == asked + 2).await;
            }
            let mut analysis = guided::read(project).unwrap();
            let step = step_result::step_mut(&mut analysis, GuidedStepId::Report);
            step.unwrap().status = GuidedStatus::Done;
            guided::save(project, analysis).unwrap();
            it.remove("hold");
            assert_eq!(how(&window.ended().await), StepRunHow::Finished);
            assert_eq!(report(), GuidedStatus::OutOfDate, "a step's own: {own}");
        }
    }
}

/// The steps whose missing figures the daemon offers to draw.
async fn offered(it: &Tables, window: &Window) -> Vec<GuidedStepId> {
    let project = it.world.project.clone();
    let call = Call::DrawableFigures { project };
    window.client.call(call).await.unwrap()
}

fn draws_missing(it: &Tables, window: &Window) -> StepRunStart {
    let lacks = step_undrawn::missing(&it.step())
        .into_iter()
        .cloned()
        .collect();
    StepRunStart {
        session: window.session.clone(),
        step: Some(it.step),
        words: "Drawing the missing figures…".into(),
        work: StepRunWork::Missing,
        requests: lacks,
        ..Default::default()
    }
}

/// The step cut off between its tables and its second figure by Stop, a
/// lost R or an error, and its missing figures drawn from the tables that
/// are there: the record, steps.R and every file are as one run would have
/// left them. On the way, Stop, a lost R, a closed window or a killed
/// daemon keep what was drawn by then.
#[tokio::test]
async fn missing_figures_are_drawn_from_the_tables() {
    for mut it in tables(KIND).await {
        let mut window = it.window().await;
        it.undisturbed(&mut window).await;
        let mut lines = 1;
        for (cut, then) in [
            ("stop", "stop"),
            ("dies", "dies"),
            ("fail", "close"),
            ("stop", "kill"),
        ] {
            eprintln!("{cut}, then {then}");
            assert!(offered(&it, &window).await.is_empty());
            it.other_numbers();
            let before = it.script();
            if cut == "fail" {
                it.put("fail", THEN[1]);
                it.run(&window).await;
            } else {
                let run = it.held(&window, THEN[1]).await;
                assert!(
                    offered(&it, &window).await == [it.step],
                    "the tables are there"
                );
                let why = it.try_start(&window, draws_missing(&it, &window)).await;
                let why = why.unwrap_err().to_string();
                assert!(why.contains("A step is running"), "{why}");
                if cut == "stop" {
                    it.world.stop(&window.client, &run).await;
                } else {
                    signal("-KILL", it.world.pid().await);
                }
            }
            let ended = window.ended().await;
            assert!(ended.first.is_some() && how(&ended) != StepRunHow::Finished);
            for file in ["hold", "fail"] {
                let _ = std::fs::remove_file(it.world.path(file));
            }
            lines += usize::from(cut == "stop");
            assert_eq!(it.history(), (lines, cut == "stop"));
            assert_eq!(drawn(&all_files(&it)), 0);
            if cut == "dies" {
                // Another R, with the project's tables read into it.
                window = it.window().await;
                it.reads_results(&window).await;
            }

            // The second of them waits, and the first is there afterwards.
            assert_eq!(offered(&it, &window).await, [it.step]);
            let asked = it.world.asked();
            it.put("hold", THEN[1]);
            let start = draws_missing(&it, &window);
            let run = it.try_start(&window, start).await.unwrap().run.unwrap();
            until("the second", || it.world.asked() == asked + 2).await;
            assert_eq!(drawn(&all_files(&it)), 0, "all at the end");
            match then {
                "stop" => it.world.stop(&window.client, &run).await,
                "dies" => signal("-KILL", it.world.pid().await),
                "kill" => {
                    it.world.kill().await;
                    it.remove("hold");
                    it.world.restart();
                }
                _ => {
                    it.world.close(window).await;
                    it.remove("hold");
                    until_gone(&it).await;
                    window = it.window().await;
                }
            }
            let ended = match then {
                "stop" | "dies" => window.ended().await,
                _ => it.world.opened_after().await,
            };
            assert_eq!((&*ended.id, ended.step), (&*run.id, Some(it.step)));
            if ["stop", "dies"].contains(&then) {
                it.remove("hold");
                assert_ne!(how(&ended), StepRunHow::Finished);
                assert_eq!(drawn(&all_files(&it)), 1, "the first stays");
                assert_eq!(ended.end.unwrap().figures.len(), 1);
                let step = it.step();
                assert_eq!(step.status, GuidedStatus::OutOfDate);
                assert_eq!(it.history(), (lines, cut == "stop"), "no run of the step");
                if then == "dies" {
                    window = it.window().await;
                    it.reads_results(&window).await;
                }
                assert_eq!(offered(&it, &window).await, [it.step]);
                let asked = it.world.asked();
                let start = draws_missing(&it, &window);
                it.try_start(&window, start).await.unwrap().run.unwrap();
                assert_eq!(how(&window.ended().await), StepRunHow::Finished);
                assert_eq!(it.world.asked(), asked + 2, "only those that are missing");
            } else {
                assert_eq!(how(&ended), StepRunHow::Finished);
                if then == "kill" {
                    window = it.world.window().await;
                }
            }
            lines += 1;
            assert_eq!(it.history(), (lines, false));
            let step = it.step();
            let line = step.history.last().unwrap();
            assert_eq!(step.last_run_ms, line.elapsed_ms);
            assert!(step.last_run_ms.is_some() && !it.leftover());
            assert!(offered(&it, &window).await.is_empty());

            // Now all of it in one run.
            let (left, files, script) = (it.left(), all_files(&it), it.script());
            runs(&it, &mut window).await;
            lines += 1;
            assert_eq!(it.left(), left);
            assert_eq!(all_files(&it), files);
            let added = |from: &str, to: &str| {
                let added = to.strip_prefix(from).expect("steps.R only grows");
                let loads = |line: &&str| !line.contains(r#""action":"load""#);
                let lines = added.lines().filter(loads).map(str::to_owned);
                let mut lines: Vec<String> = lines.collect();
                if cut == "fail" {
                    // The figure that failed comes after the others.
                    lines.sort();
                }
                lines
            };
            let whole = it.script();
            assert_eq!(added(&before, &script), added(&script, &whole));
        }
    }
}

/// Once a table, a step before, the groups or the cutoffs are others than
/// the tables were made with, their figures aren't offered, nor drawn when
/// they are asked for all the same; also when that happens as they are
/// drawn.
#[tokio::test]
async fn missing_figures_need_tables_in_date() {
    for it in tables(KIND).await {
        let mut window = it.window().await;
        it.undisturbed(&mut window).await;
        let run = it.held(&window, THEN[1]).await;
        it.world.stop(&window.client, &run).await;
        window.ended().await;
        it.remove("hold");
        let project = Path::new(&it.world.project).to_owned();
        let table = project.join(&it.step().outputs[0]);
        let (was, card) = (
            std::fs::read(&table).unwrap(),
            folder::card(&project).unwrap(),
        );
        let record = guided::read(&project).unwrap();
        let start = draws_missing(&it, &window);
        let save = |change: &dyn Fn(&mut sandhill_proto::GuidedAnalysis)| {
            let mut analysis = record.clone();
            change(&mut analysis);
            guided::save(&project, analysis).unwrap();
        };
        for what in [
            "table",
            "gone",
            "groups",
            "cutoffs",
            "step before",
            "choice",
        ] {
            eprintln!("{what}");
            match what {
                "table" => {
                    std::fs::write(&table, [&was, &b"mine\n"[..]].concat()).unwrap();
                }
                "gone" => std::fs::remove_file(&table).unwrap(),
                "groups" => folder::change_card(&project, |mut card| {
                    let other = sandhill_proto::QuickFactor::from_pairs(
                        "group".into(),
                        SAMPLES.map(|s| (s.into(), "one".into())).to_vec(),
                    );
                    card.factors = Some(sandhill_proto::Known::found(vec![other]));
                    card
                })
                .unwrap(),
                "cutoffs" => folder::change_card(&project, |mut card| {
                    card.cutoffs = NEW;
                    card
                })
                .unwrap(),
                "step before" => {
                    save(&|a| step_result::outdate_after(a, GuidedStepId::Samples));
                }
                _ => save(&|a| step_result::outdate_choices(a, GuidedStepId::Quality)),
            }
            assert!(offered(&it, &window).await.is_empty(), "{what}");
            let refused = it.try_start(&window, start.clone()).await;
            let why = refused.unwrap_err().to_string();
            assert!(why.contains("Run the step again."), "{why}");
            std::fs::write(&table, &was).unwrap();
            folder::change_card(&project, |_| card.clone()).unwrap();
            save(&|_| ());
            assert_eq!(offered(&it, &window).await, [it.step], "{what}, back again");
        }

        // Changed as the last of them is drawn.
        it.put("hold", THEN[2]);
        let asked = it.world.asked();
        it.try_start(&window, start).await.unwrap().run.unwrap();
        until("the last", || it.world.asked() == asked + THEN.len()).await;
        std::fs::write(&table, [&was, &b"mine\n"[..]].concat()).unwrap();
        it.remove("hold");
        let ended = window.ended().await;
        assert_eq!(how(&ended), StepRunHow::Failed);
        let why = ended.end.unwrap().error.unwrap();
        assert!(why.contains("was not saved: the tables"), "{why}");
        assert_eq!(drawn(&all_files(&it)), 0);
        assert!(it.step().figures.is_empty() && !it.leftover());
        // The step's own run makes it whole.
        runs(&it, &mut window).await;
        assert_eq!(it.step().status, GuidedStatus::Done);
    }
}

fn recut(it: &Tables, window: &Window, cutoffs: QuickCutoffs) -> StepRunStart {
    StepRunStart {
        session: window.session.clone(),
        step: Some(it.step),
        words: "Updating changed genes and figures…".into(),
        work: StepRunWork::Cutoffs {
            cutoffs,
            colours: None,
            then: Vec::new(),
        },
        requests: figures(it, |settings| settings.cutoffs = cutoffs),
        ..Default::default()
    }
}

/// The cutoffs on the card, and those that each figure's request has.
fn cutoffs_of(it: &Tables) -> (QuickCutoffs, Vec<QuickCutoffs>) {
    let card = folder::card(Path::new(&it.world.project)).unwrap();
    let requests = it.step().requests;
    let drawn = requests.iter().filter_map(|request| match request {
        QuickRequest::Plot { settings, .. } => Some(settings.cutoffs),
        _ => None,
    });
    (card.cutoffs, drawn.collect())
}

/// The one before is told of again whenever saving it is tried.
async fn ended_of(window: &mut Window, id: &str) -> sandhill_proto::StepRun {
    loop {
        let ended = window.ended().await;
        if ended.id == id {
            return ended;
        }
    }
}

const NEW: QuickCutoffs = QuickCutoffs {
    padj: 0.01,
    lfc: 2.0,
};

/// New cutoffs wait for a figure that is locked: nothing else begins in
/// their place, also not in the moment that they are saved, as it was asked
/// for with the cutoffs before. The same goes for figures drawn again.
#[tokio::test]
async fn what_waits_to_be_saved_isnt_thrown_away() {
    for it in tables_in_one(KIND).await {
        let mut window = it.window().await;
        it.undisturbed(&mut window).await;
        let figure = Path::new(&it.world.project).join(&it.step().figures[1].file);
        let old = cutoffs_of(&it);
        assert_ne!(old.0, NEW);
        let refused = async |window: &Window, start| {
            let refused = it.try_start(window, start).await;
            refused.unwrap_err().to_string()
        };

        shut(&figure, "read-only", true);
        // Chosen twice: the later choice takes the place of the first.
        for cutoffs in [
            QuickCutoffs {
                padj: 0.02,
                lfc: 2.,
            },
            NEW,
        ] {
            let start = recut(&it, &window, cutoffs);
            let run = it.try_start(&window, start).await.unwrap().run.unwrap();
            let ended = ended_of(&mut window, &run.id).await;
            assert!(ended.first.is_none() && ended.end.unwrap().unwritten.is_some());
        }
        for start in [titled(&it, &window, "Again"), it.start(&window)] {
            let why = refused(&window, start).await;
            let said = "The new cutoffs and their figures aren't saved yet: ";
            assert!(why.contains(said) && why.contains("locked"), "{why}");
        }
        assert_eq!(cutoffs_of(&it), old);
        shut(&figure, "read-only", false);
        let why = refused(&window, titled(&it, &window, "Again")).await;
        assert!(why.contains("have only just been saved"), "{why}");
        let new = (NEW, vec![NEW; THEN.len()]);
        assert_eq!(cutoffs_of(&it), new);
        // The window hears of it, and asks with what is there now.
        while window.ended().await.end.unwrap().unwritten.is_some() {}
        shut(&figure, "read-only", true);
        let start = titled(&it, &window, "Again");
        let run = it.try_start(&window, start).await.unwrap().run.unwrap();
        let ended = ended_of(&mut window, &run.id).await;
        assert!(ended.end.unwrap().unwritten.is_some());
        let why = refused(&window, recut(&it, &window, QuickCutoffs::default())).await;
        let said = "The figures drawn again aren't saved yet: ";
        assert!(why.contains(said), "{why}");
        shut(&figure, "read-only", false);
        it.world.current(&window.client).await;
        assert_eq!(titles(&it), vec![Some("Again".to_owned()); THEN.len()]);
        assert_eq!(cutoffs_of(&it), new);
        assert!(!it.leftover());
    }
}

/// The folder is moved while new cutoffs, or new tables, wait to be saved:
/// they are lost, and nobody is told that they are there. The same choice
/// works at the new place.
#[tokio::test]
async fn what_was_lost_isnt_told_as_saved() {
    for mut it in tables_in_one(KIND).await {
        let mut window = it.window().await;
        it.undisturbed(&mut window).await;
        for own in [false, true] {
            let old = (all_files(&it), cutoffs_of(&it));
            let step = it.step();
            let file = if own {
                &step.outputs[0]
            } else {
                &step.figures[1].file
            };
            shut(&Path::new(&it.world.project).join(file), "read-only", true);
            let start = if own {
                it.other_numbers();
                it.start(&window)
            } else {
                recut(&it, &window, NEW)
            };
            it.try_start(&window, start).await.unwrap().run.unwrap();
            assert!(window.ended().await.end.unwrap().unwritten.is_some());
            shut(&Path::new(&it.world.project).join(file), "read-only", false);
            it.world.close(window).await;
            it.world
                .becomes(if own { "Elsewhere" } else { "Another disk" });
            it.world.trusts().await;
            let client = it.world.client().await;
            let run = it.world.current(&client).await.expect("it is told");
            let end = run.end.unwrap();
            assert_eq!(end.how, StepRunHow::Failed);
            assert!(end.error.unwrap().contains("renamed or moved"));
            assert!(run.first.is_none(), "nothing of it is there");
            assert_eq!((all_files(&it), cutoffs_of(&it)), old);
            assert!(!it.leftover());

            window = it.window().await;
            runs(&it, &mut window).await;
            let start = recut(&it, &window, NEW);
            let run = it.try_start(&window, start).await.unwrap().run.unwrap();
            let ended = window.ended().await;
            assert_eq!(
                (ended.id == run.id, how(&ended)),
                (true, StepRunHow::Finished)
            );
            assert_eq!(cutoffs_of(&it), (NEW, vec![NEW; THEN.len()]));
        }
    }
}

/// A run that a newer Sandhill began, and an older one put back in its
/// place: it leaves the run's file, its folder and its R alone, starts
/// nothing over them and says which Sandhill it takes. Back with the newer
/// one, the run goes on to its end.
#[tokio::test]
async fn a_newer_sandhills_run_is_left_alone() {
    for mut it in tables_in_one(KIND).await {
        let mut window = it.window().await;
        it.undisturbed(&mut window).await;
        for (round, name) in ["differential", THEN[1]].into_iter().enumerate() {
            eprintln!("{name}");
            let old = all_files(&it);
            it.other_numbers();
            let run = it.held(&window, name).await;
            let r = it.world.pid().await;
            it.world.kill().await;
            // Nothing but these few names is sure to be in it.
            let file = it
                .world
                .path("state/step-runs")
                .join(&run.id)
                .join("run.json");
            let ours = std::fs::read(&file).unwrap();
            let run: Value = serde_json::from_slice(&ours).unwrap();
            let mut newer = json!({"start": "said in another way"});
            for name in ["project", "number"] {
                newer[name] = run[name].clone();
            }
            newer["version"] = json!(run["version"].as_i64().unwrap() + 1);
            let newer = newer.to_string();
            std::fs::write(&file, &newer).unwrap();
            let between = (all_files(&it), it.record());
            let staged = it.world.staged();
            let folders = || {
                let all = std::fs::read_dir(&staged).into_iter().flatten();
                all.flatten().map(|dir| dir.file_name()).collect::<Vec<_>>()
            };
            let folder = folders();
            assert_eq!(folder.len(), 1);

            it.world.restart();
            let older = it.world.window().await;
            let project = it.world.project.clone();
            let says = |said: Result<Value, sandhill_proto::client::ClientError>| {
                let said = said.unwrap_err().to_string();
                assert!(said.contains("A newer Sandhill began a step"), "{said}");
            };
            let open = Call::OpenProject {
                path: project.clone(),
            };
            older.client.call::<Value>(open).await.unwrap();
            let current = Call::CurrentStepRun {
                project: project.clone(),
            };
            says(older.client.call(current).await);
            for start in [it.start(&older), recut(&it, &older, NEW)] {
                let run = Box::new(start);
                let project = project.clone();
                says(older.client.call(Call::StartStepRun { project, run }).await);
            }
            it.remove("hold");
            until("R is through", || {
                let run = std::fs::read_dir(file.parent().unwrap()).unwrap().flatten();
                let names = run.map(|file| file.file_name().to_string_lossy().into_owned());
                names
                    .filter(|name| name.starts_with("answer-") && name.ends_with(".json"))
                    .count()
                    > 0
            })
            .await;
            it.world.idle(&older).await;
            assert!(it.world.close(older).await.is_empty(), "R stays");
            // SAFETY: signal 0 only asks whether the process is there.
            assert_eq!(unsafe { libc::kill(r as i32, 0) }, 0, "R stays");
            assert_eq!((all_files(&it), it.record()), between);
            assert_eq!(folders(), folder);
            assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);

            it.world.kill().await;
            std::fs::write(&file, ours).unwrap();
            it.world.restart();
            assert_eq!(how(&it.world.opened_after().await), StepRunHow::Finished);
            assert_eq!(as_one(&it, &old, &all_files(&it)), "new");
            assert_eq!(it.history(), (2 + round, false));
            assert!(!it.leftover());
            window = it.world.window().await;
        }
    }
}
