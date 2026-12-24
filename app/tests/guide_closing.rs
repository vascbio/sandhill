//! Closing a project and quitting with a Guide open (Juanjose, 2026-12-23,
//! `docs/design/done/guide-background-plan.md`, phase 1), on nsh's headless
//! driver with real R:
//!
//! - only the R that the Guide started ends, and only when nobody else ran
//!   anything in it; a notebook's cell runs to its end;
//! - opened again, the Guide has an R of its own and the notebook its
//!   variables;
//! - while a step runs, the question and the quit card name it and say
//!   that it goes on. It does, in every Guide with an R (phases 3 and 4),
//!   and its result is there afterwards;
//! - Stop Kernels and Close, and Stop All, stop it: History says so, and
//!   nothing half-made is left;
//! - what an explored table runs in its own window stops with it;
//! - quitting waits for the daemon; Stop All ends a long step in seconds;
//! - however often the project is opened, `steps.R` reads its count table
//!   once, and runs from the top by itself.
//!
//! `support/guide_held.rs` makes a step long; an explored table's plot
//! waits as ggplot2 loads. What becomes of a carried step in every other
//! way is `step_runs.rs`'s.
//!
//! Needs what `guide_stop.rs` needs, and skips with a message as it does.
//! R's installed libraries are only read.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nsh_testing::Headless;
use sandhill_proto::{
    Call, ChipChoice, ChipMethod, ChipSpikeIn, ChipTarget, GuidedLanguage, GuidedStatus,
    GuidedStepId, SessionInfo, Variables, skips,
};
use serde_json::json;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::{alone, blots_world, qpcr_world};
use support::guide_held::{
    LONG, answers, close, ends_soon, hold, name, omicverse_in_name, open, open_again, press_close,
    r_holds, running, runs, sessions, slow_steps, stands, start_step, steps_r, told, wait_quit,
};
use support::guide_peaks::{call as agent_call, open_step, saved, step, texts, wait_for};
use support::guide_world::{
    World, atac_world, cells_world, changed_world, chip_world, claude_world, record,
};
use support::{recovery, wait_outside, welcome_back};

const RUN: &str = "id:guided-run";
const QUALITY: GuidedStepId = GuidedStepId::Quality;
const CHANGED: GuidedStepId = GuidedStepId::Changed;
/// What the Guide calls its count table in R.
const TABLE: &str = "LNCaP_R1881_counts";
/// What an explored table's own window runs.
const STOPS: &str = "Closing stops it, and it will need to run again.";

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

/// The step says that it was stopped, in History's last line, and is what it
/// was before (Juanjose, 2026-12-23, Q1807).
fn says_stopped(w: &World, id: GuidedStepId, before: (GuidedStatus, usize)) {
    let analysis = record(&w.project);
    let step = step(&analysis, id);
    assert_eq!((step.status, step.history.len()), (before.0, before.1 + 1));
    assert!(step.history.last().unwrap().stopped_ms.is_some());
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

/// What closing says of a step that runs.
fn goes_on(w: &World) -> String {
    format!(
        "Find changed genes is running and goes on after you close. Its result will be here when \
         you open {} again.",
        name(w)
    )
}

/// The step ran to its end without a window, with its figures.
fn finishes(w: &World, runs: usize) {
    let start = Instant::now();
    while stands(w, CHANGED) != (GuidedStatus::Done, runs) {
        assert!(start.elapsed() < LONG, "{:?}", stands(w, CHANGED));
        std::thread::sleep(Duration::from_millis(100));
    }
    let analysis = record(&w.project);
    let step = step(&analysis, CHANGED);
    assert!(step.history.last().unwrap().stopped_ms.is_none());
    for file in step
        .outputs
        .iter()
        .chain(step.figures.iter().map(|f| &f.file))
    {
        assert!(Path::new(&w.project).join(file).is_file(), "{file}");
    }
}

#[test]
fn closing_names_the_step_that_goes_on_and_its_result_is_there_later() {
    let _alone = alone();
    let Some(w) = changed_world() else { return };
    slow_steps(&w);
    let mut app = open(&w);
    open_step(&mut app, &w.project, CHANGED, RUN);
    let before = stands(&w, CHANGED);
    let guide = start_step(&mut app, &w, CHANGED, RUN);

    // Cancel: nothing happens to it.
    let asked = answers(&mut app, "Cancel");
    press_close(&mut app, &w);
    app.wait(Duration::from_secs(1)).unwrap();
    wait_for(&mut app, "id:guided-stop");
    let asked = asked.lock().unwrap().clone();
    let buttons = ["Close", "Stop Kernels and Close", "Cancel"].map(String::from);
    assert_eq!(
        asked,
        [(
            format!("Close {}?", name(&w)),
            goes_on(&w),
            buttons.to_vec()
        )]
    );

    answers(&mut app, "Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    app.wait(Duration::from_secs(3)).unwrap();
    assert!(running(&w, &guide), "closing ended the step's R");
    assert_eq!(stands(&w, CHANGED), before);
    std::fs::remove_file(hold(&w)).unwrap();
    finishes(&w, before.1 + 1);
    // Nobody else used its R.
    ends_soon(&mut app, &w, &guide);
    assert!(sessions(&w).is_empty());

    open_again(&mut app, &w);
    wait_for(
        &mut app,
        "text:/^Finished at \\d\\d:\\d\\d, while this project was closed\\.$/",
    );
    open_step(&mut app, &w.project, CHANGED, "id:guided-change");
    wait_for(&mut app, "id:guide-history >> text:/Run by you/");
    close(app, w);
}

#[test]
fn quitting_names_the_step_that_goes_on_without_the_window() {
    let _alone = alone();
    let Some(w) = changed_world() else { return };
    slow_steps(&w);
    let mut app = open(&w);
    open_step(&mut app, &w.project, CHANGED, RUN);
    let before = stands(&w, CHANGED);
    let guide = start_step(&mut app, &w, CHANGED, RUN);

    app.quit_request().unwrap();
    wait_for(&mut app, "id:quit-card");
    let line = format!(
        "id:quit-card >> text:/ can keep running after Sandhill quits\\. Find changed genes in {} \
         goes on too\\.$/",
        name(&w)
    );
    wait_for(&mut app, &line);
    app.press("id:quit-keep-running-and-quit").unwrap();
    wait_quit(&mut app, Duration::from_secs(20));
    assert!(running(&w, &guide), "quitting ended the step's R");
    std::fs::remove_file(hold(&w)).unwrap();
    finishes(&w, before.1 + 1);
    close(app, w);
}

#[test]
fn stop_all_ends_a_long_step_in_seconds() {
    let _alone = alone();
    let Some(mut w) = claude_world() else { return };
    slow_steps(&w);
    let mut app = open(&w);
    open_step(&mut app, &w.project, CHANGED, RUN);
    let before = stands(&w, CHANGED);
    start_step(&mut app, &w, CHANGED, RUN);

    app.quit_request().unwrap();
    wait_for(&mut app, "id:quit-card");
    app.press("id:quit-stop-all-and-quit").unwrap();
    wait_quit(&mut app, Duration::from_secs(20));
    says_stopped(&w, CHANGED, before);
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
            chunk_lines: None,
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

/// Quitting in the moment after closing, when no project is open any more:
/// it still waits until the Guide's R has ended.
/// The tables that `steps.R` reads, once for each time.
fn readings(w: &World) -> Vec<String> {
    let all = std::fs::read_to_string(Path::new(&w.project).join("steps.R")).unwrap();
    let read = all
        .lines()
        .filter_map(|line| line.split_once(r#""action":"load","file":""#));
    let mut files: Vec<String> = read
        .map(|(_, rest)| rest.split('"').next().unwrap().to_string())
        .collect();
    files.sort();
    files
}

/// Opened three times, two steps run and opened twice more: each table's
/// reading is in `steps.R` once. A fresh R that runs the whole file in a
/// copy without results writes the same tables again.
#[test]
fn steps_r_reads_a_table_once_however_often_the_project_opens() {
    let _alone = alone();
    let Some(w) = claude_world() else { return };
    let project = Path::new(&w.project);
    let mut app = open(&w);
    let mut guide = guides_r(&mut app, &w, &[]);
    let again = |app: &mut Headless, guide: &str| {
        press_close(app, &w);
        welcome_back(app, LONG);
        ends_soon(app, &w, guide);
        open_again(app, &w);
        guides_r(app, &w, &[])
    };
    let first = readings(&w);
    assert_eq!(first.len(), 1);
    for _ in 0..2 {
        guide = again(&mut app, &guide);
        assert_eq!(readings(&w), first);
    }
    for id in [QUALITY, CHANGED] {
        open_step(&mut app, &w.project, id, RUN);
        app.wait_until("the step to be ready", LONG, |screen| {
            screen.enabled(RUN).unwrap_or(false)
        })
        .unwrap();
        app.press(RUN).unwrap();
        wait_outside(&mut app, "the step's result", LONG, || {
            !step(&record(&w.project), id).figures.is_empty()
        });
        app.wait_for_gone("id:guided-stop", LONG).unwrap();
    }
    for _ in 0..2 {
        guide = again(&mut app, &guide);
        // The tables that the step made are read as well.
        wait_for(&mut app, "id:guide-header");
        app.wait(Duration::from_secs(3)).unwrap();
    }
    let read = readings(&w);
    let mut once = read.clone();
    once.dedup();
    let script = std::fs::read_to_string(project.join("steps.R")).unwrap();
    assert!(read == once && read.len() > first.len(), "{script}");

    let fresh = w.dir.path().join("elsewhere");
    for folder in ["data", ".sandhill"] {
        std::fs::create_dir_all(fresh.join(folder)).unwrap();
        for file in std::fs::read_dir(project.join(folder)).unwrap().flatten() {
            if file.path().is_file() {
                std::fs::copy(file.path(), fresh.join(folder).join(file.file_name())).unwrap();
            }
        }
    }
    std::fs::copy(project.join("steps.R"), fresh.join("steps.R")).unwrap();
    let ran = std::process::Command::new("Rscript")
        .args(["--vanilla", "steps.R"])
        .current_dir(&fresh)
        .env("HOME", &w.home)
        .envs(std::env::var_os("SANDHILL_TEST_R_LIBS").map(|libs| ("R_LIBS", libs)))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{said}\n{script}");
    // Not the table of results that the project came with.
    let made = |project: &Path| {
        let mut all = saved(project);
        all.retain(|file, _| file.starts_with(&format!("results/{TABLE}")));
        all
    };
    let (by_the_script, by_the_guide) = (made(&fresh), made(project));
    assert_eq!(by_the_guide.len(), 2);
    let names = by_the_script.keys();
    assert!(by_the_script == by_the_guide, "{names:?}");
    close(app, w);
}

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

/// The Guides whose steps run in R, each with a step held in the middle:
/// closed, the step goes on, and its R ends once its result is there.
/// Opened meanwhile, the project shows it running.
#[test]
fn closing_leaves_the_step_in_every_guide_with_an_r() {
    let _alone = alone();
    let chip = ChipChoice {
        method: ChipMethod::CutRun,
        target: ChipTarget::Factor,
        antibody: "AR".into(),
        spike_in: ChipSpikeIn::EColi,
    };
    let compare = GuidedStepId::CompareGroups;
    let guides = [
        (claude_world(), QUALITY, RUN),
        (atac_world("claude"), QUALITY, RUN),
        (chip_world("claude", chip), QUALITY, RUN),
        (qpcr_world("codex"), compare, "id:guided-continue"),
        (blots_world("codex"), compare, "id:guided-continue"),
    ];
    for (w, id, button) in guides {
        let Some(w) = w else { continue };
        skips::went_on();
        slow_steps(&w);
        let mut app = open(&w);
        open_step(&mut app, &w.project, id, button);
        let before = stands(&w, id);
        let guide = start_step(&mut app, &w, id, button);
        let asked = answers(&mut app, "Close");
        press_close(&mut app, &w);
        welcome_back(&mut app, LONG);
        let label = id.label_in(record(&w.project).kind);
        let name = name(&w);
        assert_eq!(
            asked.lock().unwrap()[0].1,
            format!(
                "{label} is running and goes on after you close. Its result will be here when \
                 you open {name} again."
            )
        );
        app.wait(Duration::from_secs(2)).unwrap();
        assert!(running(&w, &guide), "{label}: its R ended");
        assert_eq!(stands(&w, id), before);

        // Opened again: the step still runs there, also once its R is
        // taken up. Closed once more, it goes on all the same.
        open_again(&mut app, &w);
        wait_for(&mut app, "id:guided-stop");
        app.wait(Duration::from_secs(3)).unwrap();
        assert!(app.screen().matches("id:guided-stop").unwrap(), "{label}");
        press_close(&mut app, &w);
        welcome_back(&mut app, LONG);
        std::fs::remove_file(hold(&w)).unwrap();
        wait_outside(&mut app, "the step's result", LONG, || {
            stands(&w, id).1 == before.1 + 1
        });
        let analysis = record(&w.project);
        let step = step(&analysis, id);
        assert!(
            matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning),
            "{label}: {:?}",
            step.status
        );
        assert!(step.history.last().unwrap().stopped_ms.is_none());
        assert!(!step.figures.is_empty(), "{label} has no figures");
        ends_soon(&mut app, &w, &guide);
        close(app, w);
    }
}

/// Run pressed while R is only starting, in the Guides that need it for few
/// steps: the background program doesn't have the step yet, so the question
/// says that closing stops it, and nothing of it runs later.
#[test]
fn closing_says_that_a_step_waiting_for_r_stops() {
    let _alone = alone();
    let Some(w) = qpcr_world("codex") else { return };
    r_holds(&w, "eval(held)");
    std::fs::write(hold(&w), "").unwrap();
    let mut app = open(&w);
    let compare = GuidedStepId::CompareGroups;
    open_step(&mut app, &w.project, compare, "id:guided-continue");
    let before = stands(&w, compare);
    app.press("id:guided-continue").unwrap();
    wait_for(&mut app, "text:Starting R…");
    let asked = answers(&mut app, "Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    assert_eq!(
        asked.lock().unwrap()[0].1,
        "Compare groups is running. Closing stops it, and it will need to run again."
    );
    std::fs::remove_file(hold(&w)).unwrap();
    app.wait(Duration::from_secs(8)).unwrap();
    assert_eq!(stands(&w, compare), before);
    open_again(&mut app, &w);
    wait_for(&mut app, "id:guided-continue");
    close(app, w);
}

/// The same for an agent, whose card has Run on it: the background program
/// has the step, so it goes on, or doesn't when closing is to stop it.
fn an_agents_step_waits_for_r(button: &str) {
    let _alone = alone();
    let Some(w) = qpcr_world("codex") else { return };
    r_holds(&w, "eval(held)");
    std::fs::write(hold(&w), "").unwrap();
    let mut app = open(&w);
    let compare = GuidedStepId::CompareGroups;
    open_step(&mut app, &w.project, compare, "id:guided-continue");
    let before = stands(&w, compare);
    wait_for(&mut app, "id:agent-composer");
    agent_call(&mut app, "guide_run", &json!({"step": compare}));
    let run = "id:guide >> id:guide-run-yes";
    app.wait_until("Run to be ready", LONG, |screen| {
        screen.enabled(run).unwrap_or(false)
    })
    .unwrap();
    app.press(run).unwrap();
    wait_for(&mut app, "text:Starting R…");
    let gives_up = w.messages.with_file_name("give-up");
    std::fs::write(&gives_up, "silent").unwrap();
    wait_outside(&mut app, "the agent to stop waiting", LONG, || {
        !gives_up.exists()
    });
    let asked = answers(&mut app, button);
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    let words = asked.lock().unwrap()[0].1.clone();
    assert!(
        words.starts_with("Compare groups is running and goes on after you close."),
        "{words}"
    );
    assert_eq!(stands(&w, compare), before);
    std::fs::remove_file(hold(&w)).unwrap();
    wait_outside(&mut app, "the agent's answer", LONG, || {
        !told(&w).is_empty()
    });
    let [answer] = &told(&w)[..] else {
        panic!("{:?}", told(&w))
    };
    let ran = stands(&w, compare).1 - before.1;
    if button == "Close" {
        assert_eq!((&answer["status"], ran), (&json!("completed"), 1));
    } else {
        assert_eq!((&answer["status"], ran), (&json!("stopped"), 0));
    }
    // Its R ends with it.
    wait_outside(&mut app, "the Guide's R ending", LONG, || {
        sessions(&w).is_empty()
    });
    app.wait(Duration::from_secs(2)).unwrap();
    assert_eq!(stands(&w, compare).1 - before.1, ran);
    close(app, w);
}

#[test]
fn an_agents_step_waiting_for_r_goes_on() {
    an_agents_step_waits_for_r("Close");
}

#[test]
fn an_agents_step_waiting_for_r_stops_with_the_kernels() {
    an_agents_step_waits_for_r("Stop Kernels and Close");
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
    omicverse_in_name(&w);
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
    open_step(&mut app, &w.project, CHANGED, RUN);
    let before = stands(&w, CHANGED);
    let ran = steps_r(&w);
    let guide = start_step(&mut app, &w, CHANGED, RUN);
    let notebook = run_notebook(&mut app, &w, &guide);
    let asked = answers(&mut app, "Stop Kernels and Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    ends_soon(&mut app, &w, &guide);
    ends_soon(&mut app, &w, &notebook);
    assert_eq!(
        asked.lock().unwrap()[0].1,
        format!("{} 1 other kernel is running.", goes_on(&w))
    );
    says_stopped(&w, CHANGED, before);
    assert_eq!(steps_r(&w), ran, "a stopped step is not in steps.R");
    close(app, w);
}
