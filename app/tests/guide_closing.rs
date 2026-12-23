//! Closing a project and quitting with a Guide open (Juanjose, 2026-12-23,
//! `docs/design/guide-background-plan.md`, phase 1), on nsh's headless
//! driver with real R:
//!
//! - only the R that the Guide started ends, and only when nobody else ran
//!   anything in it; a notebook's cell runs to its end;
//! - opened again, the Guide has an R of its own and the notebook its
//!   variables;
//! - while a step runs, the question and the quit card name it and say that
//!   it stops; it then says so in History, and nothing half-made is left;
//! - quitting waits for the daemon; Stop All ends a long step in seconds.
//!
//! A step is made long by its R: `file.rename`, with which the steps put
//! each finished file in its place, waits there while a file of the test's
//! is on the disk; an explored table's plot waits as ggplot2 loads.
//! Stop reaches it as it reaches any other R code.
//!
//! Needs what `guide_stop.rs` needs, and skips with a message as it does.
//! R's installed libraries are only read.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nsh_testing::{DialogAnswer, Headless};
use sandhill_proto::{
    Call, ChipChoice, ChipMethod, ChipSpikeIn, ChipTarget, GuidedLanguage, GuidedStatus,
    GuidedStepId, SessionInfo, SessionRun, SessionRuns, SessionStatus, Variables,
};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::{alone, blots_world, qpcr_world};
use support::guide_peaks::{call as agent_call, open_step, saved, step, texts, wait_for};
use support::guide_world::{World, atac_world, cells_world, chip_world, claude_world, record};
use support::{recovery, wait_outside, welcome_back};

const RUN: &str = "id:guided-run";
const QUALITY: GuidedStepId = GuidedStepId::Quality;
const LONG: Duration = Duration::from_secs(120);
/// What the Guide calls its count table in R.
const TABLE: &str = "LNCaP_R1881_counts";
const STOPS: &str = "Closing stops it, and it will need to run again.";

/// Each question asked: its title, its words and its buttons.
type Asked = Arc<Mutex<Vec<(String, String, Vec<String>)>>>;

fn name(w: &World) -> String {
    let name = Path::new(&w.project).file_name().unwrap();
    name.to_string_lossy().into_owned()
}

/// The world's R waits in `file.rename` while this file is there.
fn hold(w: &World) -> PathBuf {
    w.dir.path().canonicalize().unwrap().join("hold")
}

/// Made before the app opens: R reads it as it starts.
fn slow_steps(w: &World) {
    r_holds(
        w,
        "library(methods)\n  invisible(suppressMessages(trace(\"file.rename\", held, \
         print = FALSE, where = baseenv())))",
    );
}

/// `at` runs as R starts, with `held` to wait while the hold is there.
fn r_holds(w: &World, at: &str) {
    let hold = hold(w);
    std::fs::write(
        w.home.join(".Rprofile"),
        format!(
            "local({{\n  held <- bquote(while (file.exists(.({:?}))) Sys.sleep(0.1))\n  {at}\n}})\n",
            hold.to_string_lossy()
        ),
    )
    .unwrap();
}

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

/// Answers every question with `button`, and keeps what was asked.
fn answers(app: &mut Headless, button: &str) -> Asked {
    let asked = Asked::default();
    let (seen, button) = (asked.clone(), button.to_string());
    app.on_dialog(move |dialog| {
        seen.lock().unwrap().push((
            dialog.title.clone().unwrap_or_default(),
            dialog.message.clone().unwrap_or_default(),
            dialog.buttons.iter().map(|b| b.text.clone()).collect(),
        ));
        DialogAnswer::Press(button.clone())
    });
    asked
}

fn press_close(app: &mut Headless, w: &World) {
    app.press(&format!("id:close-project-{}", name(w))).unwrap();
}

/// The project's running sessions, oldest first.
fn sessions(w: &World) -> Vec<SessionInfo> {
    let all: Vec<SessionInfo> = recovery::call(&w.socket, Call::ListSessions);
    let mut found: Vec<_> = all
        .into_iter()
        .filter(|s| s.status == SessionStatus::Running && s.project.as_deref() == Some(&w.project))
        .collect();
    found.sort_by_key(|s| s.created_ms);
    found
}

fn runs(w: &World, session: &str) -> Vec<SessionRun> {
    let limit = Some(20);
    let session = session.to_string();
    recovery::call::<SessionRuns>(&w.socket, Call::SessionRuns { session, limit }).runs
}

/// The names of `session`'s variables, once it is idle.
fn variables(w: &World, session: &str) -> Vec<String> {
    let start = Instant::now();
    loop {
        let listed = support::guide_world::try_call(
            &w.socket,
            Call::ListVariables {
                session: session.into(),
                path: Vec::new(),
            },
        );
        match listed {
            Ok(listed) => {
                let listed: Variables = serde_json::from_value(listed).unwrap();
                return listed.variables.into_iter().map(|v| v.name).collect();
            }
            Err(err) => assert!(start.elapsed() < LONG, "{err}"),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The Guide's R once it has read the count table, beside `others`.
fn guides_r(app: &mut Headless, w: &World, others: &[&str]) -> String {
    let mut found = None;
    wait_outside(app, "the Guide's R reading its table", LONG, || {
        found = sessions(w)
            .into_iter()
            .filter(|s| !others.contains(&s.id.as_str()) && s.pending_runs == 0)
            .map(|s| s.id)
            .find(|id| variables(w, id).iter().any(|v| v == TABLE));
        found.is_some()
    });
    found.unwrap()
}

/// A notebook whose first cell keeps a number and then takes `seconds`.
fn write_notebook(w: &World, seconds: u32) {
    let cell = |id: &str, source: String| {
        json!({"cell_type": "code", "id": id, "metadata": {}, "outputs": [],
               "execution_count": null, "source": source})
    };
    std::fs::write(
        Path::new(&w.project).join("look.ipynb"),
        json!({
            "cells": [
                cell("slow", format!("kept <- 41\nSys.sleep({seconds})\ncat('slept\\n')")),
                cell("after", "cat('still', kept + 1, '\\n')".into()),
            ],
            "metadata": {"kernelspec": {"name": "ir", "language": "R",
                                        "display_name": "Test IRkernel"}},
            "nbformat": 4,
            "nbformat_minor": 5
        })
        .to_string(),
    )
    .unwrap();
}

/// The notebook opened from Files and its slow cell run: its R's session.
fn run_notebook(app: &mut Headless, w: &World, guide: &str) -> String {
    app.press("id:main-menu").unwrap();
    app.press("id:mm-guided-layout").unwrap();
    wait_for(app, "id:tab-files");
    app.press("id:tab-files").unwrap();
    wait_for(app, "text:look.ipynb");
    app.press("text:look.ipynb").unwrap();
    wait_for(app, "id:run-0");
    app.press("id:run-0").unwrap();
    let mut found = None;
    wait_outside(app, "the notebook's R running its cell", LONG, || {
        found = sessions(w)
            .into_iter()
            .find(|s| s.id != guide && s.pending_runs > 0)
            .map(|s| s.id);
        found.is_some()
    });
    found.unwrap()
}

/// The notebook's cell ran to its end, however long that took.
fn cell_finishes(w: &World, notebook: &str) {
    let start = Instant::now();
    loop {
        let all = runs(w, notebook);
        let cell = all.iter().find(|run| run.code.starts_with("kept <- 41"));
        if let Some(run) = cell.filter(|run| run.finished_ms.is_some()) {
            assert_eq!(run.status.as_deref(), Some("ok"), "{run:?}");
            return;
        }
        assert!(start.elapsed() < LONG, "the cell never finished: {all:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn running(w: &World, session: &str) -> bool {
    sessions(w).iter().any(|s| s.id == session)
}

fn ends_soon(app: &mut Headless, w: &World, session: &str) {
    let soon = Duration::from_secs(20);
    wait_outside(app, "the Guide's R ending", soon, || !running(w, session));
}

/// Quality check, or `id`, run by hand and held in the middle.
fn start_step(app: &mut Headless, w: &World, id: GuidedStepId, button: &str) -> String {
    std::fs::write(hold(w), "").unwrap();
    app.wait_until("the step to be ready", LONG, |screen| {
        screen.enabled(button).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{id:?}: {err}\n{}", texts(app)));
    app.press(button).unwrap();
    let mut found = None;
    wait_outside(app, "the step's code running", LONG, || {
        found = sessions(w)
            .into_iter()
            .filter(|s| s.pending_runs > 0)
            .map(|s| s.id)
            .find(|id| {
                runs(w, id).last().is_some_and(|run| {
                    run.finished_ms.is_none() && run.by.as_deref() == Some("Sandhill")
                })
            });
        found.is_some()
    });
    // Into its files, where it waits.
    app.wait(Duration::from_secs(2)).unwrap();
    wait_for(app, "id:guided-stop");
    found.unwrap()
}

/// The step says that it was stopped, in History's last line.
fn says_stopped(w: &World, id: GuidedStepId, before: (GuidedStatus, usize)) {
    let analysis = record(&w.project);
    let step = step(&analysis, id);
    let after = match before.0 {
        GuidedStatus::NotRun => GuidedStatus::NotRun,
        _ => GuidedStatus::OutOfDate,
    };
    assert_eq!((step.status, step.history.len()), (after, before.1 + 1));
    assert!(step.history.last().unwrap().stopped_ms.is_some());
}

fn stands(w: &World, id: GuidedStepId) -> (GuidedStatus, usize) {
    let analysis = record(&w.project);
    let step = step(&analysis, id);
    (step.status, step.history.len())
}

/// What `steps.R` says of the steps: not that they read the tables again.
fn steps_r(w: &World) -> Vec<String> {
    let all = std::fs::read_to_string(Path::new(&w.project).join("steps.R")).unwrap_or_default();
    all.lines()
        .filter(|line| !line.contains(r#""action":"load""#))
        .map(str::to_string)
        .collect()
}

fn wait_quit(app: &mut Headless, limit: Duration) {
    let start = Instant::now();
    while !app.quit() {
        assert!(start.elapsed() < limit, "quitting took {limit:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn close(app: Headless, mut w: World) {
    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// The project opened again from Welcome, or beside another.
fn open_again(app: &mut Headless, w: &World) {
    app.on_pick_paths(vec![PathBuf::from(&w.project)]).unwrap();
    app.press_key("mod+o").unwrap();
    wait_for(app, &format!("id:project-capsule-{}", name(w)));
}

#[test]
fn closing_leaves_a_notebooks_run_and_opens_each_in_its_own_r() {
    let _alone = alone();
    let Some(w) = claude_world() else { return };
    write_notebook(&w, 12);
    let mut app = open(&w);
    let guide = guides_r(&mut app, &w, &[]);
    let notebook = run_notebook(&mut app, &w, &guide);

    // The question counts the notebook's R only: the Guide's ends by itself.
    let asked = answers(&mut app, "Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    cell_finishes(&w, &notebook);
    ends_soon(&mut app, &w, &guide);
    assert_eq!(asked.lock().unwrap()[0].1, "1 kernel is running.");

    open_again(&mut app, &w);
    let again = guides_r(&mut app, &w, &[&notebook]);
    assert_ne!(again, guide);
    let theirs = variables(&w, &notebook);
    assert!(theirs.iter().any(|v| v == "kept"), "{theirs:?}");
    assert!(!theirs.iter().any(|v| v == TABLE), "{theirs:?}");
    app.press("id:file-tab-look.ipynb").unwrap();
    wait_for(&mut app, "id:run-1");
    app.press("id:run-1").unwrap();
    wait_for(&mut app, "text:/still 42/");
    assert_eq!(sessions(&w).len(), 2, "the notebook runs in the R it had");
    close(app, w);
}

#[test]
fn quitting_leaves_a_notebooks_run_and_waits_for_the_guides_r() {
    let _alone = alone();
    let Some(w) = claude_world() else { return };
    write_notebook(&w, 12);
    let mut app = open(&w);
    let guide = guides_r(&mut app, &w, &[]);
    let notebook = run_notebook(&mut app, &w, &guide);

    app.quit_request().unwrap();
    wait_for(&mut app, "id:quit-card");
    let words = texts(&app);
    assert!(!words.contains("can’t"), "no step runs: {words}");
    app.press("id:quit-keep-running-and-quit").unwrap();
    wait_quit(&mut app, Duration::from_secs(20));
    // Already gone as Sandhill leaves, not some time after.
    assert!(!running(&w, &guide), "Sandhill left before the Guide's R");
    assert!(running(&w, &notebook));
    cell_finishes(&w, &notebook);
    close(app, w);
}

#[test]
fn closing_names_the_step_that_stops_and_the_guide_says_so_later() {
    let _alone = alone();
    let Some(w) = claude_world() else { return };
    slow_steps(&w);
    let mut app = open(&w);
    open_step(&mut app, &w.project, QUALITY, RUN);
    let before = (
        stands(&w, QUALITY),
        saved(Path::new(&w.project)),
        steps_r(&w),
    );
    let guide = start_step(&mut app, &w, QUALITY, RUN);

    // Cancel: nothing happens to it.
    let asked = answers(&mut app, "Cancel");
    press_close(&mut app, &w);
    app.wait(Duration::from_secs(1)).unwrap();
    wait_for(&mut app, "id:guided-stop");
    let asked = asked.lock().unwrap().clone();
    let words = format!("Quality check is running. {STOPS}");
    let buttons = ["Close", "Stop Kernels and Close", "Cancel"].map(String::from);
    assert_eq!(
        asked,
        [(format!("Close {}?", name(&w)), words, buttons.to_vec())]
    );

    answers(&mut app, "Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    ends_soon(&mut app, &w, &guide);
    std::fs::remove_file(hold(&w)).unwrap();
    app.wait(Duration::from_secs(3)).unwrap();
    says_stopped(&w, QUALITY, before.0);
    assert_eq!(steps_r(&w), before.2, "a stopped step is not in steps.R");
    assert!(sessions(&w).is_empty());

    // Opened again, at once: its line in History, its last results kept,
    // and it runs.
    open_again(&mut app, &w);
    open_step(&mut app, &w.project, QUALITY, RUN);
    wait_for(&mut app, "id:guide-history >> text:/Stopped by you after /");
    assert!(saved(Path::new(&w.project)).len() >= before.1.len());
    app.wait_until("the step to be ready", LONG, |screen| {
        screen.enabled(RUN).unwrap_or(false)
    })
    .unwrap();
    app.press(RUN).unwrap();
    wait_outside(&mut app, "the step's next run", LONG, || {
        stands(&w, QUALITY).1 == before.0.1 + 2
    });
    close(app, w);
}

#[test]
fn quitting_names_the_step_that_stops_and_keeps_that_before_it_leaves() {
    let _alone = alone();
    let Some(w) = claude_world() else { return };
    slow_steps(&w);
    let mut app = open(&w);
    open_step(&mut app, &w.project, QUALITY, RUN);
    let before = stands(&w, QUALITY);
    let guide = start_step(&mut app, &w, QUALITY, RUN);

    app.quit_request().unwrap();
    wait_for(&mut app, "id:quit-card");
    let line = format!(
        "id:quit-card >> text:/ can keep running after Sandhill quits\\. Quality check in {} can’t: \
         it stops, and will need to run again\\.$/",
        name(&w)
    );
    wait_for(&mut app, &line);
    app.press("id:quit-keep-running-and-quit").unwrap();
    wait_quit(&mut app, Duration::from_secs(20));
    assert!(!running(&w, &guide), "Sandhill left before the Guide's R");
    says_stopped(&w, QUALITY, before);
    close(app, w);
}

#[test]
fn stop_all_ends_a_long_step_in_seconds() {
    let _alone = alone();
    let Some(mut w) = claude_world() else { return };
    slow_steps(&w);
    let mut app = open(&w);
    open_step(&mut app, &w.project, QUALITY, RUN);
    let before = stands(&w, QUALITY);
    start_step(&mut app, &w, QUALITY, RUN);

    app.quit_request().unwrap();
    wait_for(&mut app, "id:quit-card");
    app.press("id:quit-stop-all-and-quit").unwrap();
    wait_quit(&mut app, Duration::from_secs(20));
    says_stopped(&w, QUALITY, before);
    let start = Instant::now();
    while w.serve.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < LONG, "Stop All left the daemon running");
        std::thread::sleep(Duration::from_millis(50));
    }
    close(app, w);
}

#[test]
fn an_r_that_you_used_stays() {
    a_used_r_stays(None);
}

#[test]
fn an_r_that_an_agent_used_stays() {
    a_used_r_stays(Some("Claude".into()));
}

fn a_used_r_stays(by: Option<String>) {
    let _alone = alone();
    let Some(w) = claude_world() else { return };
    let mut app = open(&w);
    let guide = guides_r(&mut app, &w, &[]);
    let ran: sandhill_proto::RunStarted = recovery::call(
        &w.socket,
        Call::Execute {
            session: guide.clone(),
            code: "mine <- 1".into(),
            cell: None,
            quiet: false,
            by,
            quarto_text: None,
        },
    );
    wait_outside(&mut app, "the line's end", LONG, || {
        let done = runs(&w, &guide);
        done.iter()
            .any(|r| r.run == ran.run && r.finished_ms.is_some())
    });
    app.wait(Duration::from_secs(1)).unwrap();
    let asked = answers(&mut app, "Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    app.wait(Duration::from_secs(5)).unwrap();
    assert_eq!(asked.lock().unwrap()[0].1, "1 kernel is running.");
    assert!(running(&w, &guide), "the R in use was ended");

    // The Guide takes it back, with what was in it.
    open_again(&mut app, &w);
    assert_eq!(guides_r(&mut app, &w, &[]), guide);
    assert!(variables(&w, &guide).iter().any(|v| v == "mine"));
    assert_eq!(sessions(&w).len(), 1);
    close(app, w);
}

/// An idle R of the Guide's own ends with no question; one that an older
/// version started has no mark, so it stays, and the Guide never takes it.
#[test]
fn an_r_from_an_older_version_stays_and_the_guides_own_ends_unasked() {
    let _alone = alone();
    let Some(w) = claude_world() else { return };
    let older: SessionInfo = recovery::call(
        &w.socket,
        serde_json::from_value(json!({
            "method": "start_session",
            "params": {"kernel": "ir", "cwd": w.project, "project": w.project},
        }))
        .unwrap(),
    );
    let mut app = open(&w);
    let guide = guides_r(&mut app, &w, &[&older.id]);
    let asked = answers(&mut app, "Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    ends_soon(&mut app, &w, &guide);
    assert!(running(&w, &older.id));
    assert_eq!(asked.lock().unwrap()[0].1, "1 kernel is running.");

    // With the older one gone, nothing is left to ask about.
    let session = older.id.clone();
    let _: serde_json::Value = recovery::call(&w.socket, Call::Shutdown { session });
    open_again(&mut app, &w);
    let guide = guides_r(&mut app, &w, &[]);
    let asked = answers(&mut app, "Cancel");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    assert!(asked.lock().unwrap().is_empty(), "{asked:?}");
    ends_soon(&mut app, &w, &guide);
    close(app, w);
}

/// Closed while its R is still starting, a project leaves none behind; and
/// opened again at once, it doesn't take the one that is ending.
#[test]
fn closing_and_opening_quickly_leaves_one_r() {
    let _alone = alone();
    let Some(w) = claude_world() else { return };
    let mut app = open(&w);
    let asked = answers(&mut app, "Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    app.wait(Duration::from_secs(15)).unwrap();
    assert!(sessions(&w).is_empty(), "{:?}", sessions(&w));
    assert!(asked.lock().unwrap().is_empty(), "{asked:?}");

    open_again(&mut app, &w);
    let first = guides_r(&mut app, &w, &[]);
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    open_again(&mut app, &w);
    wait_for(&mut app, "id:guide-header");
    ends_soon(&mut app, &w, &first);
    let second = guides_r(&mut app, &w, &[&first]);
    app.wait(Duration::from_secs(5)).unwrap();
    assert!(running(&w, &second));
    assert_eq!(sessions(&w).len(), 1);
    close(app, w);
}

#[test]
fn closing_stops_an_agents_step_under_its_name() {
    an_agents_step_stops(false);
}

#[test]
fn quitting_stops_an_agents_step_and_tells_the_agent_first() {
    an_agents_step_stops(true);
}

/// An agent's run that the analyst approved: closing or quitting stops it,
/// it keeps the agent's name in History, and the agent, which still waits,
/// is told that it was closed.
fn an_agents_step_stops(quit: bool) {
    let _alone = alone();
    let Some(w) = cells_world("codex", GuidedLanguage::R) else {
        return;
    };
    slow_steps(&w);
    let mut app = open(&w);
    wait_for(&mut app, "text:Every sample has raw counts.");
    wait_for(&mut app, "text:Ready to continue");
    app.press("id:guided-continue").unwrap();
    wait_for(&mut app, "id:agent-composer");
    agent_call(&mut app, "guide_run", &json!({"step": QUALITY}));
    let run = "id:guide >> id:guide-run-yes";
    wait_for(&mut app, run);
    let guide = start_step(&mut app, &w, QUALITY, run);
    if quit {
        app.quit_request().unwrap();
        wait_for(&mut app, "id:quit-card");
        app.press("id:quit-keep-running-and-quit").unwrap();
        wait_quit(&mut app, Duration::from_secs(20));
        assert!(!running(&w, &guide), "Sandhill left before the Guide's R");
    } else {
        let asked = answers(&mut app, "Close");
        press_close(&mut app, &w);
        welcome_back(&mut app, LONG);
        assert_eq!(
            asked.lock().unwrap()[0].1,
            format!("Quality check is running. {STOPS}")
        );
        ends_soon(&mut app, &w, &guide);
    }
    let told = "The analysis was closed before the run ended.";
    wait_outside(&mut app, "the agent's answer", LONG, || {
        kept_in(&w.state, told)
    });
    says_stopped(&w, QUALITY, (GuidedStatus::NotRun, 0));
    let analysis = record(&w.project);
    let line = &step(&analysis, QUALITY).history[0];
    assert_eq!(line.author.as_ref().unwrap().agent, "Codex");
    close(app, w);
}

/// Whether a file of the background program's says `words`.
fn kept_in(folder: &Path, words: &str) -> bool {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => kept_in(&entry.path(), words),
            Ok(kind) if kind.is_file() => std::fs::read(entry.path())
                .is_ok_and(|all| String::from_utf8_lossy(&all).contains(words)),
            _ => false,
        })
}

/// Quitting in the moment after closing, when no project is open any more:
/// it still waits until the Guide's R has ended.
#[test]
fn quitting_right_after_closing_waits_too() {
    let _alone = alone();
    let Some(w) = claude_world() else { return };
    let mut app = open(&w);
    let guide = guides_r(&mut app, &w, &[]);
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    app.quit_request().unwrap();
    wait_for(&mut app, "id:quit-card");
    app.press("id:quit-keep-running-and-quit").unwrap();
    wait_quit(&mut app, Duration::from_secs(20));
    assert!(!running(&w, &guide), "Sandhill left before the Guide's R");
    close(app, w);
}

/// The other Guides whose steps run in R, each with a step held in the
/// middle: closed, its R ends and the step says that it was stopped.
#[test]
fn closing_stops_the_step_in_every_guide_with_an_r() {
    let _alone = alone();
    let chip = ChipChoice {
        method: ChipMethod::CutRun,
        target: ChipTarget::Factor,
        antibody: "AR".into(),
        spike_in: ChipSpikeIn::EColi,
    };
    let compare = GuidedStepId::CompareGroups;
    let guides = [
        (atac_world("claude"), QUALITY, RUN),
        (chip_world("claude", chip), QUALITY, RUN),
        (qpcr_world("codex"), compare, "id:guided-continue"),
        (blots_world("codex"), compare, "id:guided-continue"),
    ];
    for (w, id, button) in guides {
        let Some(w) = w else { continue };
        slow_steps(&w);
        let mut app = open(&w);
        open_step(&mut app, &w.project, id, button);
        let before = stands(&w, id);
        let guide = start_step(&mut app, &w, id, button);
        let asked = answers(&mut app, "Stop Kernels and Close");
        press_close(&mut app, &w);
        welcome_back(&mut app, LONG);
        let label = id.label_in(record(&w.project).kind);
        assert_eq!(
            asked.lock().unwrap()[0].1,
            format!("{label} is running. {STOPS}")
        );
        ends_soon(&mut app, &w, &guide);
        says_stopped(&w, id, before);
        close(app, w);
    }
}

/// The Console's Restart on the Guide's R makes it an R of its own again:
/// the tables are read into it, and it ends with the project, unasked.
#[test]
fn a_guides_r_started_again_in_the_console_is_still_its_own() {
    let _alone = alone();
    let Some(w) = claude_world() else { return };
    let mut app = open(&w);
    let first = guides_r(&mut app, &w, &[]);
    app.press("id:main-menu").unwrap();
    app.press("id:mm-guided-layout").unwrap();
    wait_for(&mut app, "label:Restart kernel");
    app.press("label:Restart kernel").unwrap();
    ends_soon(&mut app, &w, &first);
    let second = guides_r(&mut app, &w, &[&first]);
    let asked = answers(&mut app, "Cancel");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    assert!(asked.lock().unwrap().is_empty(), "{asked:?}");
    ends_soon(&mut app, &w, &second);
    close(app, w);
}

/// A table of the test's own, explored in Sandhill's storage.
fn explore(w: &mut World) {
    let table = w.home.join("de_results.csv");
    std::fs::write(
        &table,
        "gene,log2FoldChange,pvalue,padj\nEGFR,2.4,0.0001,0.002\nPTEN,-1.8,0.0003,0.004\n",
    )
    .unwrap();
    w.project = recovery::call(
        &w.socket,
        Call::QuickStart {
            tables: vec![table.to_string_lossy().into_owned()],
            new_table: false,
        },
    );
}

/// The explored table's R, with its table read.
fn explored_r(app: &mut Headless, w: &World) -> String {
    let mut found = None;
    wait_outside(app, "the table read into R", LONG, || {
        found = sessions(w)
            .into_iter()
            .map(|s| s.id)
            .find(|id| variables(w, id).iter().any(|v| v == "de_results"));
        found.is_some()
    });
    found.unwrap()
}

/// An explored table that isn't kept, the last of `plots` being drawn, and
/// its R. The first waits as ggplot2 loads, the next as it starts its plot.
fn drawing(plots: &[&str]) -> Option<(World, Headless, String)> {
    let mut w = claude_world()?;
    r_holds(
        &w,
        "setHook(packageEvent(\"ggplot2\", \"onLoad\"), function(...) {\n    eval(held)\n    \
         suppressMessages(trace(\"ggplot\", held, print = FALSE, \
         where = asNamespace(\"ggplot2\")))\n  })",
    );
    explore(&mut w);
    let mut app = open(&w);
    let own = explored_r(&mut app, &w);
    let press = |app: &mut Headless, plot: &str| {
        let plot = format!("id:guide >> text:{plot}");
        app.wait_until("the plot to be ready", LONG, |screen| {
            screen.enabled(&plot).unwrap_or(false)
        })
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
        app.press(&plot).unwrap();
    };
    let (last, before) = plots.split_last().unwrap();
    for plot in before {
        let ran = runs(&w, &own).len();
        press(&mut app, plot);
        wait_outside(&mut app, "the plot drawn", LONG, || {
            let runs = runs(&w, &own);
            runs.len() > ran && runs.iter().all(|run| run.finished_ms.is_some())
        });
        // Its window lies over the Guide.
        wait_for(&mut app, "id:plot-zoom-close");
        app.press("id:plot-zoom-close").unwrap();
    }
    std::fs::write(hold(&w), "").unwrap();
    press(&mut app, last);
    wait_outside(&mut app, "the plot being drawn", LONG, || {
        let last = runs(&w, &own).pop();
        last.is_some_and(|run| run.finished_ms.is_none())
    });
    Some((w, app, own))
}

/// Quitting with nothing kept yet: the card names the plot and the table,
/// and Sandhill leaves once its R and its copy have gone.
#[test]
fn quitting_names_what_an_explored_table_runs() {
    let _alone = alone();
    let Some((w, mut app, own)) = drawing(&["Volcano plot"]) else {
        return;
    };
    app.quit_request().unwrap();
    wait_for(&mut app, "id:quit-card");
    let line = "Making the volcano plot in de_results can’t: it stops, and will need to run \
                again.";
    wait_for(&mut app, &format!("id:quit-card >> text:/ {line}$/"));
    app.press("id:quit-keep-running-and-quit").unwrap();
    wait_quit(&mut app, Duration::from_secs(20));
    assert!(!running(&w, &own), "Sandhill left before the table's R");
    assert!(!Path::new(&w.project).exists(), "its copy is still there");
    close(app, w);
}

/// Quitting with a plot made and another being drawn: the running one is
/// named first, then its keep question comes as today.
#[test]
fn quitting_with_a_plot_made_names_the_next_before_asking_to_keep() {
    let _alone = alone();
    let Some((w, mut app, own)) = drawing(&["Volcano plot", "Genes up and down"]) else {
        return;
    };
    let asked = answers(&mut app, "Close");
    app.quit_request().unwrap();
    wait_for(&mut app, "id:quick-keep-confirm");
    let (title, words, _) = asked.lock().unwrap()[0].clone();
    assert_eq!(title, "Close de_results?");
    assert!(words.ends_with(STOPS), "{words}");
    app.press("text:Don't Keep").unwrap();
    welcome_back(&mut app, LONG);
    ends_soon(&mut app, &w, &own);
    let folder = PathBuf::from(&w.project);
    wait_outside(&mut app, "its copy going", LONG, || !folder.exists());
    close(app, w);
}

/// Closed: the plot is named and stopped, and its R and its copy in
/// Sandhill's storage go.
#[test]
fn closing_names_what_an_explored_table_runs() {
    let _alone = alone();
    let Some((w, mut app, own)) = drawing(&["Volcano plot"]) else {
        return;
    };
    let asked = answers(&mut app, "Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    let (title, words, buttons) = asked.lock().unwrap()[0].clone();
    assert_eq!(title, "Close de_results?");
    assert_eq!(
        words,
        format!("Sandhill is making the volcano plot. {STOPS}")
    );
    assert_eq!(buttons, ["Close", "Cancel"]);
    ends_soon(&mut app, &w, &own);
    let folder = PathBuf::from(&w.project);
    wait_outside(&mut app, "its copy going", LONG, || !folder.exists());
    close(app, w);
}

/// A kept one follows the Guide's rule: its idle R ends unasked, and its
/// folder stays.
#[test]
fn a_kept_tables_idle_r_ends_unasked() {
    let _alone = alone();
    let Some(mut w) = claude_world() else { return };
    explore(&mut w);
    w.project = recovery::call(
        &w.socket,
        Call::QuickKeep {
            project: w.project.clone(),
            parent: w.home.to_string_lossy().into_owned(),
            name: "de_results (Sandhill)".into(),
        },
    );
    let mut app = open(&w);
    let own = explored_r(&mut app, &w);
    app.wait(Duration::from_secs(1)).unwrap();
    let asked = answers(&mut app, "Cancel");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    assert!(asked.lock().unwrap().is_empty(), "{asked:?}");
    ends_soon(&mut app, &w, &own);
    assert!(Path::new(&w.project).is_dir());
    close(app, w);
}

/// A Python analysis's own Python, found by an OmicVerse in name only, as
/// its steps don't run here: a notebook's Python stays, its own ends.
#[test]
fn a_python_guides_own_python_ends_and_a_notebooks_stays() {
    let _alone = alone();
    let Some(w) = cells_world("claude", GuidedLanguage::Python) else {
        return;
    };
    let modules = w.home.join("modules");
    std::fs::create_dir_all(modules.join("omicverse")).unwrap();
    std::fs::write(modules.join("omicverse/__init__.py"), "").unwrap();
    let info = modules.join("omicverse-2.4.3.dist-info");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::write(
        info.join("METADATA"),
        "Metadata-Version: 2.1\nName: omicverse\nVersion: 2.4.3\n",
    )
    .unwrap();
    let notebooks: SessionInfo = recovery::call(
        &w.socket,
        Call::StartSession {
            kernel: "python3".into(),
            cwd: Some(w.project.clone()),
            project: Some(w.project.clone()),
        },
    );
    let mut app = open(&w);
    let mut own = None;
    wait_outside(&mut app, "the Guide's Python", LONG, || {
        own = sessions(&w)
            .into_iter()
            .find(|s| s.id != notebooks.id && s.pending_runs == 0)
            .map(|s| s.id);
        own.is_some()
    });
    let own = own.unwrap();
    app.wait(Duration::from_secs(2)).unwrap();
    assert!(runs(&w, &notebooks.id).is_empty());
    let asked = answers(&mut app, "Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    ends_soon(&mut app, &w, &own);
    app.wait(Duration::from_secs(2)).unwrap();
    assert!(running(&w, &notebooks.id));
    assert_eq!(asked.lock().unwrap()[0].1, "1 kernel is running.");
    close(app, w);
}

/// Stop Kernels and Close, beside a step that runs: the step stops, and the
/// notebook's cell with it.
#[test]
fn stop_kernels_and_close_ends_a_notebooks_too() {
    let _alone = alone();
    let Some(w) = claude_world() else { return };
    slow_steps(&w);
    write_notebook(&w, 60);
    let mut app = open(&w);
    open_step(&mut app, &w.project, QUALITY, RUN);
    let before = stands(&w, QUALITY);
    let guide = start_step(&mut app, &w, QUALITY, RUN);
    let notebook = run_notebook(&mut app, &w, &guide);
    let asked = answers(&mut app, "Stop Kernels and Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    ends_soon(&mut app, &w, &guide);
    ends_soon(&mut app, &w, &notebook);
    assert_eq!(
        asked.lock().unwrap()[0].1,
        format!("Quality check is running. {STOPS} 1 other kernel is running.")
    );
    says_stopped(&w, QUALITY, before);
    close(app, w);
}
