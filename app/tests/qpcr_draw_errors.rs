//! RT-qPCR says what went wrong when R can't draw a step's figures, in the
//! footer as Western blot does, and never leaves an older figure on the page
//! as if it were the new one (Juanjose, 2026-12-22). On nsh's headless
//! driver with real R: the figures' folder can't be written to, R is killed
//! or stopped while it draws, and there is no R.
//!
//! Needs what `qpcr_figures.rs` needs, and skips with a message as it does.

#![cfg(target_os = "macos")]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use nsh_testing::Headless;
use sandhill_proto::{GuidedStatus, GuidedStepId, QuickRequest};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::{alone, qpcr_world};
use support::guide_peaks::{open_step, step, texts, wait_for, wait_record};
use support::guide_world::{World, record};
use support::recovery;

const WELLS: GuidedStepId = GuidedStepId::WellChecks;
const REFERENCES: GuidedStepId = GuidedStepId::ReferenceGenes;
const COMPARE: GuidedStepId = GuidedStepId::CompareGroups;
const SAID: &str = "text:/ was not drawn. /";
const DRAW: &str = "id:qpcr-draw-references";

fn open(w: &World) -> Headless {
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    app
}

/// The project's figures folder, which R can't write to while `shut`.
fn figures(w: &World, shut: bool) -> PathBuf {
    let folder = Path::new(&w.project).join("results/figures");
    let mode = if shut { 0o555 } else { 0o755 };
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    folder
}

/// The step's figures as the page shows them, by their files.
fn shown(w: &World, id: GuidedStepId) -> Vec<String> {
    step(&record(&w.project), id)
        .figures
        .iter()
        .map(|figure| format!("id:guide-figure-{}", figure.file))
        .collect()
}

fn on_page(app: &Headless, selectors: &[String]) -> bool {
    selectors
        .iter()
        .any(|figure| app.screen().matches(figure).unwrap())
}

fn drawn(app: &mut Headless, w: &World, id: GuidedStepId) -> Vec<String> {
    wait_record(app, w, "the figures drawn", |analysis| {
        !step(analysis, id).figures.is_empty()
    });
    let figures = shown(w, id);
    for figure in &figures {
        wait_for(app, figure);
    }
    figures
}

/// Sends the test's own R `signal`.
fn signal_r(w: &World, signal: &str) {
    let root = w.dir.path().canonicalize().unwrap();
    let root = root.to_string_lossy();
    let listed = Command::new("/bin/ps")
        .args(["-ww", "-axo", "pid=,command="])
        .output()
        .unwrap();
    let found: Vec<String> = String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter(|line| line.contains(&*root) && line.contains("IRkernel::main()"))
        .filter_map(|line| line.split_whitespace().next().map(str::to_string))
        .collect();
    assert!(!found.is_empty(), "the test's R is not running");
    let sent = Command::new("/bin/kill")
        .arg(signal)
        .args(&found)
        .status()
        .unwrap();
    assert!(sent.success());
}

/// Stop in the footer, with R held still until it is asked.
fn stop(app: &mut Headless, w: &World) {
    app.press("id:guided-stop").unwrap();
    wait_for(app, "id:guided-stop-confirm");
    app.press("id:guided-stop-confirm").unwrap();
    wait_for(app, "text:Stopping…");
    signal_r(w, "-CONT");
}

fn close(app: Headless, mut w: World) {
    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// Reference genes draws again after Replicates and blanks: the figure of
/// the wells as they were goes, R's reason shows, and Draw the Figure works
/// once the folder does.
#[test]
fn reference_genes_says_why_its_figure_was_not_drawn() {
    let _alone = alone();
    let Some(w) = qpcr_world("codex") else {
        return;
    };
    let mut app = open(&w);
    open_step(&mut app, &w.project, REFERENCES, DRAW);
    app.press(DRAW).unwrap();
    let older = drawn(&mut app, &w, REFERENCES);

    let folder = figures(&w, true);
    open_step(&mut app, &w.project, WELLS, "id:guided-continue");
    app.press("id:guided-continue").unwrap();
    wait_for(&mut app, SAID);
    assert!(!on_page(&app, &older), "{}", texts(&app));
    // Under the pointer, the whole of it: the footer has room for one line.
    app.hover(SAID).unwrap();
    wait_for(&mut app, &format!("{SAID} >> nth=1"));
    app.hover(DRAW).unwrap();
    // The numbers are the step's own and stand; only the figure is gone.
    let kept = record(&w.project);
    assert!(matches!(
        step(&kept, REFERENCES).status,
        GuidedStatus::Done | GuidedStatus::Warning
    ));
    assert_eq!(step(&kept, REFERENCES).figures, []);
    assert!(std::fs::read_dir(&folder).unwrap().count() > 0);

    // Still so when the page is left and opened again.
    open_step(&mut app, &w.project, WELLS, "id:guided-continue");
    open_step(&mut app, &w.project, REFERENCES, DRAW);
    assert!(!on_page(&app, &older), "{}", texts(&app));

    figures(&w, false);
    app.press(DRAW).unwrap();
    drawn(&mut app, &w, REFERENCES);
    assert!(!app.screen().matches(SAID).unwrap(), "{}", texts(&app));
    wait_for(&mut app, "id:guided-continue");
    close(app, w);
}

/// Compare groups run again with its figures' folder shut: R's reason, no
/// older figure or table, the step out of date, and Run Again.
#[test]
fn compare_groups_says_why_its_figures_were_not_drawn() {
    let _alone = alone();
    let Some(w) = qpcr_world("codex") else {
        return;
    };
    let mut app = open(&w);
    open_step(&mut app, &w.project, COMPARE, "id:guided-continue");
    app.press("id:guided-continue").unwrap();
    let older = drawn(&mut app, &w, COMPARE);
    wait_for(&mut app, "id:qpcr-fold-0");

    figures(&w, true);
    app.press("id:qpcr-change-open").unwrap();
    wait_for(&mut app, "id:qpcr-compare-again");
    app.press("id:qpcr-change-pairs").unwrap();
    app.choose_menu_item("Every pair of groups (Tukey’s)")
        .unwrap();
    app.press("id:qpcr-compare-again").unwrap();
    wait_for(&mut app, SAID);
    assert!(!on_page(&app, &older), "{}", texts(&app));
    assert!(!app.screen().matches("id:qpcr-fold-0").unwrap());
    wait_record(&mut app, &w, "the step out of date", |analysis| {
        step(analysis, COMPARE).status == GuidedStatus::OutOfDate
    });

    // Still so when the page is left and opened again.
    open_step(&mut app, &w.project, WELLS, "id:guided-continue");
    open_step(&mut app, &w.project, COMPARE, "id:guided-continue");
    assert!(!on_page(&app, &older), "{}", texts(&app));

    app.press("id:guided-continue").unwrap();
    wait_for(&mut app, SAID);
    figures(&w, false);
    app.press("id:guided-run").unwrap();
    wait_record(&mut app, &w, "the groups compared again", |analysis| {
        step(analysis, COMPARE).status != GuidedStatus::OutOfDate
    });
    drawn(&mut app, &w, COMPARE);
    wait_for(&mut app, "id:qpcr-fold-0");
    assert!(!app.screen().matches(SAID).unwrap(), "{}", texts(&app));
    // What was chosen before it failed is what ran.
    assert_eq!(pairs_compared(&w), Some(1));
    close(app, w);
}

/// How many pairs of groups the saved run compared: none for each group
/// against the reference.
fn pairs_compared(w: &World) -> Option<usize> {
    step(&record(&w.project), COMPARE)
        .requests
        .iter()
        .find_map(|request| match request {
            QuickRequest::QpcrCompare { settings, .. } => Some(settings.comparison.pairs.len()),
            _ => None,
        })
}

/// Compare groups run again with every pair, and ended by `end` while R
/// holds still: the footer says `said`, nothing older shows, the step is out
/// of date, and Run Again compares every pair.
fn compare_groups_ended(said: &str, end: impl Fn(&mut Headless, &World)) {
    let _alone = alone();
    let Some(w) = qpcr_world("codex") else {
        return;
    };
    let mut app = open(&w);
    open_step(&mut app, &w.project, COMPARE, "id:guided-continue");
    app.press("id:guided-continue").unwrap();
    let older = drawn(&mut app, &w, COMPARE);
    wait_for(&mut app, "id:qpcr-fold-0");
    assert_eq!(pairs_compared(&w), Some(0));

    signal_r(&w, "-STOP");
    app.press("id:qpcr-change-open").unwrap();
    wait_for(&mut app, "id:qpcr-compare-again");
    app.press("id:qpcr-change-pairs").unwrap();
    app.choose_menu_item("Every pair of groups (Tukey’s)")
        .unwrap();
    app.press("id:qpcr-compare-again").unwrap();
    wait_for(&mut app, "id:guided-stop");
    end(&mut app, &w);
    wait_for(&mut app, said);
    assert!(!on_page(&app, &older), "{}", texts(&app));
    assert!(!app.screen().matches("id:qpcr-fold-0").unwrap());
    wait_record(&mut app, &w, "the step out of date", |analysis| {
        step(analysis, COMPARE).status == GuidedStatus::OutOfDate
    });

    app.press("id:guided-run").unwrap();
    wait_record(&mut app, &w, "the groups compared again", |analysis| {
        step(analysis, COMPARE).status != GuidedStatus::OutOfDate
    });
    drawn(&mut app, &w, COMPARE);
    wait_for(&mut app, "id:qpcr-fold-0");
    assert_eq!(pairs_compared(&w), Some(1));
    close(app, w);
}

#[test]
fn compare_groups_says_when_r_stopped() {
    compare_groups_ended("text:R stopped, so this step didn't finish.", |_, w| {
        signal_r(w, "-KILL")
    });
}

#[test]
fn compare_groups_can_be_stopped() {
    compare_groups_ended("text:/^Stopped after /", stop);
}

/// R stops while it draws: the footer says so, and Draw the Figure starts R
/// again and draws.
#[test]
fn reference_genes_says_when_r_stopped() {
    let _alone = alone();
    let Some(w) = qpcr_world("codex") else {
        return;
    };
    let mut app = open(&w);
    open_step(&mut app, &w.project, REFERENCES, DRAW);
    app.press(DRAW).unwrap();
    let older = drawn(&mut app, &w, REFERENCES);

    signal_r(&w, "-STOP");
    open_step(&mut app, &w.project, WELLS, "id:guided-continue");
    app.press("id:guided-continue").unwrap();
    wait_for(&mut app, "id:guide >> text:Drawing the reference genes…");
    signal_r(&w, "-KILL");
    wait_for(&mut app, "text:R stopped, so this step didn't finish.");
    assert!(!on_page(&app, &older), "{}", texts(&app));
    app.press(DRAW).unwrap();
    drawn(&mut app, &w, REFERENCES);
    close(app, w);
}

/// Stop while it draws: the footer says so, the step's own numbers stand,
/// and Draw the Figure draws.
#[test]
fn reference_genes_can_be_stopped_while_it_draws() {
    let _alone = alone();
    let Some(w) = qpcr_world("codex") else {
        return;
    };
    let mut app = open(&w);
    open_step(&mut app, &w.project, REFERENCES, DRAW);
    app.press(DRAW).unwrap();
    let older = drawn(&mut app, &w, REFERENCES);

    signal_r(&w, "-STOP");
    open_step(&mut app, &w.project, WELLS, "id:guided-continue");
    app.press("id:guided-continue").unwrap();
    wait_for(&mut app, "id:guided-stop");
    stop(&mut app, &w);
    wait_for(&mut app, "text:/^Stopped after /");
    assert!(!on_page(&app, &older), "{}", texts(&app));
    assert_ne!(
        step(&record(&w.project), REFERENCES).status,
        GuidedStatus::OutOfDate
    );
    app.press(DRAW).unwrap();
    drawn(&mut app, &w, REFERENCES);
    close(app, w);
}

/// No R on the device: the footer says so instead of nothing, with the way
/// to R and Python.
#[test]
fn reference_genes_says_when_there_is_no_r() {
    let _alone = alone();
    let Some(w) = qpcr_world("codex") else {
        return;
    };
    std::fs::remove_file(w.home.join("jupyter/kernels/ir/kernel.json")).unwrap();
    let mut app = open(&w);
    open_step(&mut app, &w.project, REFERENCES, DRAW);
    app.press(DRAW).unwrap();
    wait_for(&mut app, "text:Sandhill found no R to run this step in.");
    wait_for(&mut app, "id:guided-open-ready");
    close(app, w);
}
