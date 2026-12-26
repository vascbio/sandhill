//! A single-cell step that goes on without its window (Juanjose,
//! 2026-12-23, Q1801 A, `docs/design/done/guide-background-plan.md`, phase 2), on
//! nsh's headless driver with real R on PBMC3k's cells:
//!
//! - closing and quitting say that it goes on, and it does;
//! - opened again, the Guide shows the step still running, or that it
//!   finished, failed or lost its R while the project was closed;
//! - Stop Kernels and Close, and Stop All, stop it;
//! - a daemon that is killed under an open window loses nothing;
//! - a step that an agent asked for keeps its name, what else its card
//!   runs goes on with the project closed, or once it is open again when a
//!   choice was changed since, and the agent is told how each ended;
//! - one that couldn't begin with the project closed says so on its page,
//!   with the choices it was to begin with, until one is changed.
//!
//! What a run leaves in the project wherever it is cut off is tested in the
//! daemon's crate (`crates/daemon/tests/step_runs.rs`).
//!
//! Needs what `guide_stop.rs` needs, and skips with a message as it does.
//! R's installed libraries are only read.

use std::path::Path;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_daemon::quick::{folder, guided, step_result};
use sandhill_proto::{
    Call, GuidedLanguage, GuidedStatus, GuidedStepId, QuickRequest, ScPythonCutoffs, StepRun,
    StepRunStart, StepRunStarted,
};
use serde_json::json;

use crate::support;

use support::guide_held::{
    LONG, answers, close, ends_soon, hold, name, omicverse_in_name, open, open_again, press_close,
    python_stand_in, running, samples, sessions, slow_steps, stands, start_step, steps_r, told,
    wait_quit,
};
use support::guide_peaks::{call as agent_call, open_step, step, texts, wait_for};
use support::guide_world::{World, cells_world, record};
use support::{recovery, wait_outside, welcome_back};

const RUN: &str = "id:guided-run";
const QUALITY: GuidedStepId = GuidedStepId::Quality;
const BUSY: &str = "text:/^Checking cell quality…/";
const WHILE_CLOSED: &str = "text:/^Finished at \\d\\d:\\d\\d, while this project was closed\\.$/";

/// PBMC3k's analysis with its samples read, and Quality check held in the
/// middle: its R's session.
fn held() -> Option<(World, Headless, String)> {
    let w = cells_world("claude", GuidedLanguage::R)?;
    slow_steps(&w);
    let mut app = open(&w);
    wait_for(&mut app, "text:Every sample has raw counts.");
    wait_for(&mut app, "text:Ready to continue");
    app.press("id:guided-continue").unwrap();
    wait_for(&mut app, RUN);
    let guide = start_step(&mut app, &w, QUALITY, RUN);
    Some((w, app, guide))
}

fn release(w: &World) {
    std::fs::remove_file(hold(w)).unwrap();
}

/// The step is in the record once, finished, with its line in `steps.R`.
fn finished_once(app: &mut Headless, w: &World, runs: usize) {
    wait_outside(app, "the step's result", LONG, || {
        stands(w, QUALITY).1 == runs
    });
    assert_eq!(stands(w, QUALITY).0, GuidedStatus::Done);
    let analysis = record(&w.project);
    let history = &step(&analysis, QUALITY).history;
    assert!(history.iter().all(|line| line.elapsed_ms.is_some()));
    let lines = steps_r(w);
    let ran = lines
        .iter()
        .filter(|l| l.contains("\"sc_quality\""))
        .count();
    assert_eq!(ran, runs, "{lines:?}");
}

/// Run is offered, with the project's tables in R.
fn ready(app: &mut Headless) {
    app.wait_until("Run to be offered", LONG, |screen| {
        screen.enabled(RUN).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
}

fn close_project(app: &mut Headless, w: &World, button: &str) -> (String, Vec<String>) {
    let asked = answers(app, button);
    press_close(app, w);
    welcome_back(app, LONG);
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].0, format!("Close {}?", name(w)));
    (asked[0].1.clone(), asked[0].2.clone())
}

#[test]
fn a_closed_projects_step_goes_on_and_is_joined() {
    let Some((w, mut app, guide)) = held() else {
        return;
    };
    // Cancel: nothing happens to it.
    answers(&mut app, "Cancel");
    press_close(&mut app, &w);
    app.wait(Duration::from_secs(1)).unwrap();
    wait_for(&mut app, "id:guided-stop");

    let (words, buttons) = close_project(&mut app, &w, "Close");
    assert_eq!(
        words,
        format!(
            "Quality check is running and goes on after you close. Its result will be here when \
             you open {} again.",
            name(&w)
        )
    );
    assert_eq!(buttons, ["Close", "Stop Kernels and Close", "Cancel"]);
    app.wait(Duration::from_secs(5)).unwrap();
    assert!(running(&w, &guide), "closing ended the step's R");
    assert_eq!(stands(&w, QUALITY), (GuidedStatus::NotRun, 0));

    // As if it had never been closed: its page, its words and Stop.
    open_again(&mut app, &w);
    wait_for(&mut app, BUSY);
    wait_for(&mut app, "id:guided-stop");
    assert!(!app.screen().enabled(RUN).unwrap_or(false));
    app.wait(Duration::from_secs(3)).unwrap();
    wait_for(&mut app, BUSY);
    assert_eq!(sessions(&w).len(), 1, "the step's R is the Guide's");

    release(&w);
    finished_once(&mut app, &w, 1);
    wait_for(&mut app, "text:/^Quality check finished in /");
    wait_for(&mut app, "text:Ready to continue");
    ready(&mut app);
    assert!(running(&w, &guide), "the open project's R stays");
    assert!(!texts(&app).contains("while this project was closed"));
    close(app, w);
}

/// The project's folder reached by a link to where it is, as a server's
/// `~/data` is: the same analysis, with its one step and its one R.
#[test]
fn opened_by_a_link_the_step_is_joined_too() {
    let Some((w, mut app, guide)) = held() else {
        return;
    };
    close_project(&mut app, &w, "Close");
    let folder = Path::new(&w.project);
    let link = w.home.join("Link");
    std::os::unix::fs::symlink(folder.parent().unwrap(), &link).unwrap();
    app.on_open_dialog(vec![link.join(folder.file_name().unwrap())])
        .unwrap();
    app.press_key("mod+o").unwrap();
    wait_for(&mut app, &format!("id:project-capsule-{}", name(&w)));
    wait_for(&mut app, BUSY);
    assert!(!app.screen().enabled(RUN).unwrap_or(false));
    assert_eq!(sessions(&w).len(), 1);
    release(&w);
    finished_once(&mut app, &w, 1);
    wait_for(&mut app, "text:Ready to continue");
    ready(&mut app);
    assert_eq!(sessions(&w).len(), 1);
    assert!(running(&w, &guide));
    close(app, w);
}

/// The step has run again meanwhile, on another device or in an older
/// Sandhill: that result stays, and the page and History say that this
/// one's isn't there.
#[test]
fn a_result_that_gave_way_is_told() {
    let Some((w, mut app, _)) = held() else {
        return;
    };
    close_project(&mut app, &w, "Close");
    let mut newer = record(&w.project);
    let line = step_result::Line {
        at_ms: 1_700_000_000_000,
        took_ms: 5_000,
        ..Default::default()
    };
    step_result::ran(&mut newer, QUALITY, line);
    guided::save(Path::new(&w.project), newer).unwrap();
    release(&w);
    wait_outside(&mut app, "the run's line in History", LONG, || {
        step(&record(&w.project), QUALITY).history.len() == 2
    });
    open_again(&mut app, &w);
    wait_for(&mut app, "id:guide-error");
    let said = texts(&app);
    let why = "The result of this run was not saved: the step had run again before this run ended";
    assert!(said.contains(why), "{said}");
    wait_for(
        &mut app,
        "id:guide-history >> text:/Run by you · .* · result not saved: the step had run again/",
    );
    close(app, w);
}

#[test]
fn a_step_that_finished_meanwhile_says_when() {
    let Some((w, mut app, guide)) = held() else {
        return;
    };
    close_project(&mut app, &w, "Close");
    release(&w);
    finished_once(&mut app, &w, 1);
    // Its R ends with it, as nobody else used it.
    ends_soon(&mut app, &w, &guide);

    open_again(&mut app, &w);
    wait_for(&mut app, WHILE_CLOSED);
    wait_for(&mut app, "text:Cells kept");
    // It stays until something else is done, also as the tables are read.
    ready(&mut app);
    wait_for(&mut app, WHILE_CLOSED);
    open_step(
        &mut app,
        &w.project,
        GuidedStepId::Clusters,
        "text:/^scop groups cells /",
    );
    open_step(&mut app, &w.project, QUALITY, "text:Ready to continue");
    assert!(!texts(&app).contains("while this project was closed"));

    // And told once: closed and opened again, it is a step like any other.
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    open_again(&mut app, &w);
    open_step(&mut app, &w.project, QUALITY, "text:Ready to continue");
    ready(&mut app);
    app.press(RUN).unwrap();
    finished_once(&mut app, &w, 2);
    close(app, w);
}

/// Opened again as the step's R is still ending: Run waits for the next one.
#[test]
fn opened_again_at_once_the_step_runs_again() {
    let Some((w, mut app, _)) = held() else {
        return;
    };
    close_project(&mut app, &w, "Close");
    release(&w);
    finished_once(&mut app, &w, 1);
    open_again(&mut app, &w);
    wait_for(&mut app, WHILE_CLOSED);
    ready(&mut app);
    app.press(RUN).unwrap();
    finished_once(&mut app, &w, 2);
    close(app, w);
}

#[test]
fn a_step_whose_r_stopped_meanwhile_says_so_until_it_runs_again() {
    let Some((w, mut app, guide)) = held() else {
        return;
    };
    close_project(&mut app, &w, "Close");
    recovery::signal_r(w.dir.path(), "-KILL");
    ends_soon(&mut app, &w, &guide);
    release(&w);
    app.wait(Duration::from_secs(4)).unwrap();
    assert_eq!(stands(&w, QUALITY), (GuidedStatus::NotRun, 0));

    open_again(&mut app, &w);
    let footer = "text:/^R stopped at \\d\\d:\\d\\d, so this step didn't finish\\.$/";
    let page = "text:/^R stopped before this step finished\\. Nothing already saved was changed/";
    wait_for(&mut app, footer);
    wait_for(&mut app, page);
    // A new R starts for the Guide meanwhile, and the words stay.
    ready(&mut app);
    wait_for(&mut app, footer);
    app.press(RUN).unwrap();
    finished_once(&mut app, &w, 1);
    wait_for(&mut app, "text:Ready to continue");
    assert!(!texts(&app).contains("R stopped"));

    // R stops with nothing running in it, and Run is pressed before anybody
    // has noticed: once is enough.
    ready(&mut app);
    recovery::signal_r(w.dir.path(), "-KILL");
    app.press(RUN).unwrap();
    finished_once(&mut app, &w, 2);
    wait_for(&mut app, "text:Ready to continue");
    assert!(!texts(&app).contains("R stopped"));
    close(app, w);
}

#[test]
fn quitting_leaves_the_step_to_the_background_program() {
    let Some((w, mut app, guide)) = held() else {
        return;
    };
    app.quit_request().unwrap();
    wait_for(&mut app, "id:quit-card");
    let line = format!(
        "id:quit-card >> text:/ can keep running after Sandhill quits\\. Quality check in {} goes \
         on too\\.$/",
        name(&w)
    );
    wait_for(&mut app, &line);
    app.press("id:quit-keep-running-and-quit").unwrap();
    wait_quit(&mut app, Duration::from_secs(20));
    assert!(running(&w, &guide), "quitting ended the step's R");
    drop(app);
    release(&w);
    let start = std::time::Instant::now();
    while stands(&w, QUALITY).1 == 0 {
        assert!(start.elapsed() < LONG, "the step never finished");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(stands(&w, QUALITY).0, GuidedStatus::Done);
    let mut w = w;
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// Stopped: its line in History, and nothing in `steps.R`.
fn stopped(w: &World) {
    assert_eq!(stands(w, QUALITY), (GuidedStatus::NotRun, 1));
    let analysis = record(&w.project);
    assert!(step(&analysis, QUALITY).history[0].stopped_ms.is_some());
    assert!(
        !steps_r(w)
            .iter()
            .any(|line| line.contains("\"sc_quality\""))
    );
}

#[test]
fn stop_all_stops_the_step() {
    let Some((mut w, mut app, _)) = held() else {
        return;
    };
    app.quit_request().unwrap();
    wait_for(&mut app, "id:quit-card");
    app.press("id:quit-stop-all-and-quit").unwrap();
    wait_quit(&mut app, Duration::from_secs(20));
    stopped(&w);
    let start = std::time::Instant::now();
    while w.serve.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < LONG, "Stop All left the daemon running");
        std::thread::sleep(Duration::from_millis(50));
    }
    close(app, w);
}

/// The step's R lives on, and the next daemon takes both up again.
#[test]
fn a_daemon_killed_under_the_window_loses_nothing() {
    let Some((mut w, mut app, guide)) = held() else {
        return;
    };
    w.serve.kill().unwrap();
    w.serve.wait().unwrap();
    wait_for(
        &mut app,
        "text:/^The connection ended\\. The step goes on without it/",
    );
    w.serve = recovery::serve(&w.exe, &w.home, &w.state, None);
    // Connected again from the device menu, with the project still open.
    app.press("id:main-menu").unwrap();
    app.press("id:mm-guided-layout").unwrap();
    wait_for(&mut app, "id:device-capsule");
    app.press("id:device-capsule").unwrap();
    wait_for(&mut app, "id:c-connect");
    app.press("id:c-connect").unwrap();
    wait_for(&mut app, BUSY);
    wait_for(&mut app, "id:guided-stop");
    assert!(running(&w, &guide));
    release(&w);
    finished_once(&mut app, &w, 1);
    wait_for(&mut app, "text:Ready to continue");
    assert!(!texts(&app).contains("while this project was closed"));
    close(app, w);
}

/// R's own error, met while nobody looked: the page says it, and goes on
/// saying it once the tables are read.
#[test]
fn a_step_that_failed_meanwhile_says_why() {
    let Some((w, mut app, _)) = held() else {
        return;
    };
    close_project(&mut app, &w, "Close");
    lose_what_it_makes(&w);
    release(&w);
    app.wait(Duration::from_secs(10)).unwrap();
    assert_eq!(stands(&w, QUALITY), (GuidedStatus::NotRun, 0));
    open_again(&mut app, &w);
    wait_for(&mut app, "id:guide-error");
    let said = texts(&app);
    ready(&mut app);
    wait_for(&mut app, "id:guide-error");
    assert!(!said.contains("daemon error"), "{said}");
    app.press(RUN).unwrap();
    finished_once(&mut app, &w, 1);
    wait_for(&mut app, "text:Ready to continue");
    close(app, w);
}

/// The folder that R writes the step's new files into goes away, so that it
/// can't save them.
fn lose_what_it_makes(w: &World) {
    let staged = Path::new(&w.project).join(".sandhill/staged");
    std::fs::rename(staged, w.home.join("staged")).unwrap();
}

/// The same when the project was opened before it failed: the tables that
/// waited for the step are read after it, and leave what it said.
#[test]
fn a_joined_step_that_fails_says_why_too() {
    let Some((w, mut app, _)) = held() else {
        return;
    };
    close_project(&mut app, &w, "Close");
    lose_what_it_makes(&w);
    open_again(&mut app, &w);
    wait_for(&mut app, BUSY);
    release(&w);
    wait_for(&mut app, "id:guide-error");
    ready(&mut app);
    app.wait(Duration::from_secs(2)).unwrap();
    wait_for(&mut app, "id:guide-error");
    assert_eq!(stands(&w, QUALITY), (GuidedStatus::NotRun, 0));
    close(app, w);
}

/// Quality check as another window starts it.
fn start_elsewhere(app: &mut Headless, w: &World, session: &str) -> StepRun {
    let request = QuickRequest::ScQualityPython {
        samples: samples(w),
        cutoffs: ScPythonCutoffs {
            max_mito: 12.0,
            ..ScPythonCutoffs::default()
        },
        output: sandhill_proto::SC_PYTHON_FILTERED.into(),
    };
    let started: StepRunStarted = recovery::call(
        &w.socket,
        Call::StartStepRun {
            project: w.project.clone(),
            run: Box::new(StepRunStart {
                session: session.into(),
                step: Some(QUALITY),
                words: "Checking cell quality…".into(),
                requests: vec![request],
                author: None,
                changes: Vec::new(),
                ..Default::default()
            }),
        },
    );
    wait_for(app, BUSY);
    wait_for(app, "id:guided-stop");
    started.run.unwrap()
}

/// Another Mac's window starts a step in a Python Guide: this one shows it
/// and can stop it; and it goes on when both are closed.
#[test]
fn another_windows_step_in_python_is_followed_stopped_and_joined() {
    let Some(w) = cells_world("claude", GuidedLanguage::Python) else {
        return;
    };
    omicverse_in_name(&w);
    let mut app = open(&w);
    wait_for(&mut app, "id:guide-header");
    let mut own = None;
    wait_outside(&mut app, "the Guide's Python", LONG, || {
        own = sessions(&w)
            .into_iter()
            .find(|s| s.guide && s.pending_runs == 0)
            .map(|s| s.id);
        own.is_some()
    });
    let own = own.unwrap();
    app.wait(Duration::from_secs(2)).unwrap();
    // By the record the step has run before.
    let (_, before) = stands(&w, QUALITY);

    python_stand_in(&w, &own);
    let first = start_elsewhere(&mut app, &w, &own);
    open_step(&mut app, &w.project, QUALITY, "id:guided-stop");
    support::click(&mut app, "id:guided-stop");
    wait_for(&mut app, "id:guided-stop-confirm");
    app.press("id:guided-stop-confirm").unwrap();
    wait_for(
        &mut app,
        "text:/^You stopped this step’s last run after .+ from the run before it\\.$/",
    );
    assert_eq!(stands(&w, QUALITY).1, before + 1);

    let second = start_elsewhere(&mut app, &w, &own);
    assert_ne!(second.id, first.id);
    close_project(&mut app, &w, "Close");
    assert!(running(&w, &own));
    // The page shows the choices it runs with, which no record says yet.
    open_again(&mut app, &w);
    wait_for(&mut app, BUSY);
    wait_for(&mut app, "text:/12% mitochondrial/");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    release(&w);
    wait_outside(&mut app, "the step's result", LONG, || {
        stands(&w, QUALITY).1 == before + 2
    });
    ends_soon(&mut app, &w, &own);
    open_again(&mut app, &w);
    // On the step that ran, with its result. The line below says what this
    // Python lacks for the real step, so not when it finished.
    wait_for(&mut app, "text:Every cell was kept.");
    assert_eq!(stands(&w, QUALITY).0, GuidedStatus::Done);
    close(app, w);
}

/// A card of an agent's with Quality check, then Clusters, approved, and
/// Quality check held in the middle.
fn approved() -> Option<(World, Headless, String)> {
    let w = cells_world("codex", GuidedLanguage::R)?;
    slow_steps(&w);
    let mut app = open(&w);
    wait_for(&mut app, "text:Every sample has raw counts.");
    wait_for(&mut app, "text:Ready to continue");
    app.press("id:guided-continue").unwrap();
    wait_for(&mut app, "id:agent-composer");
    let asks = json!({"step": QUALITY, "then": [GuidedStepId::Clusters]});
    agent_call(&mut app, "guide_run", &asks);
    let run = "id:guide >> id:guide-run-yes";
    wait_for(&mut app, run);
    let guide = start_step(&mut app, &w, QUALITY, run);
    Some((w, app, guide))
}

/// How often the agents' conversations have `words`.
fn said(w: &World, words: &str) -> usize {
    fn count(folder: &Path, words: &str) -> usize {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        entries
            .map(|entry| match std::fs::read(entry.path()) {
                Ok(all) => String::from_utf8_lossy(&all).matches(words).count(),
                Err(_) => count(&entry.path(), words),
            })
            .sum()
    }
    count(&w.state.join("terminals"), words)
}

/// What the agent hears of Quality check when Clusters has to wait for a
/// window.
const WAITS: &str = "Still to run: Clusters";

fn until(what: &str, there: impl Fn() -> bool) {
    let start = std::time::Instant::now();
    while !there() {
        assert!(start.elapsed() < LONG, "{what} never came");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn ran_for_the_agent(w: &World) {
    let analysis = record(&w.project);
    for id in [QUALITY, GuidedStepId::Clusters] {
        let [line] = &step(&analysis, id).history[..] else {
            panic!("{id:?} ran more than once, or never");
        };
        assert_eq!(line.author.as_ref().unwrap().agent, "Codex", "{id:?}");
    }
}

/// The project was closed as `approved` left it. Both steps run to their
/// end, in the R that they began in, and the agent, which still waits for
/// its request, hears of both.
fn goes_on_while_closed(w: &World, guide: &str) {
    release(w);
    until("the card's end", || {
        stands(w, GuidedStepId::Clusters) == (GuidedStatus::Done, 1)
    });
    ran_for_the_agent(w);
    let analysis = record(&w.project);
    let result = step(&analysis, GuidedStepId::Clusters).sentence.clone();
    let result = result.unwrap();
    until("the agent's answer", || said(w, &result) > 0);
    until("the end of its R", || sessions(w).is_empty());
    assert!(!running(w, guide));
    assert_eq!(said(w, WAITS), 0);
    // Its request had the answer: none waits for the next message.
    assert_eq!(told(w), [] as [serde_json::Value; 0]);
}

/// The same, but another choice was made since Run: Clusters waits, the
/// agent hears of Quality check, and Clusters runs once the project is open
/// again. What came of it waits for the next message.
fn waits_for_a_window(w: &World, opened: impl FnOnce() -> Headless) {
    assert_eq!(said(w, WAITS), 0);
    let root = Path::new(&w.project);
    let mut card = folder::card(root).unwrap();
    card.cutoffs.lfc += 0.5;
    folder::save_card(root, &card).unwrap();
    release(w);
    until("the agent's answer", || said(w, WAITS) > 0);
    assert_eq!(stands(w, QUALITY), (GuidedStatus::Done, 1));
    // Nothing more runs while it is closed.
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(stands(w, GuidedStepId::Clusters).1, 0);
    let once = said(w, WAITS);

    let mut app = opened();
    wait_outside(&mut app, "the card's next step", LONG, || {
        stands(w, GuidedStepId::Clusters) == (GuidedStatus::Done, 1)
    });
    wait_outside(&mut app, "its answer", LONG, || !told(w).is_empty());
    app.wait(Duration::from_secs(2)).unwrap();
    let all = told(w);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0]["status"], "completed", "{all:?}");
    assert_eq!(all[0]["steps"].as_array().unwrap().len(), 1);
    assert_eq!(all[0]["steps"][0]["step"], json!(GuidedStepId::Clusters));
    assert_eq!(said(w, WAITS), once, "told once");
    ran_for_the_agent(w);
}

#[test]
fn an_agents_card_goes_on_after_closing() {
    let Some((w, mut app, guide)) = approved() else {
        return;
    };
    let (words, _) = close_project(&mut app, &w, "Close");
    assert!(words.contains("goes on after you close"), "{words}");
    goes_on_while_closed(&w, &guide);
    open_again(&mut app, &w);
    app.wait(Duration::from_secs(2)).unwrap();
    ran_for_the_agent(&w);
    assert!(!app.screen().matches("id:guided-stop").unwrap());
    close(app, w);
}

#[test]
fn an_agents_card_waits_for_the_window_once_a_choice_changed() {
    let Some((w, mut app, guide)) = approved() else {
        return;
    };
    app.quit_request().unwrap();
    wait_for(&mut app, "id:quit-card");
    app.press("id:quit-keep-running-and-quit").unwrap();
    wait_quit(&mut app, Duration::from_secs(20));
    assert!(running(&w, &guide), "quitting ended the step's R");
    drop(app);
    waits_for_a_window(&w, || open(&w));
    let mut w = w;
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// Clusters couldn't begin with the project closed, as the folder wasn't
/// trusted then. Its page says so once the project opens, and has the
/// choices that it was to begin with, until one of them is changed. It is
/// slow because Quality check has to run twice: Clusters has its choices
/// only after the first.
#[test]
fn a_step_that_couldnt_begin_meanwhile_says_why_on_its_page() {
    let Some(w) = cells_world("codex", GuidedLanguage::R) else {
        return;
    };
    slow_steps(&w);
    let mut app = open(&w);
    wait_for(&mut app, "text:Ready to continue");
    app.press("id:guided-continue").unwrap();
    // Clusters has its choices once Quality check has run.
    start_step(&mut app, &w, QUALITY, RUN);
    release(&w);
    finished_once(&mut app, &w, 1);
    let (clusters, field) = (GuidedStepId::Clusters, "id:sc-resolution");
    let line = "text:/^Codex asked for this step, but it couldn’t begin while the project was \
                closed\\. .*trust/";
    let typed = |app: &Headless| {
        let text = app.screen().input_text(field).unwrap();
        text.unwrap_or_default().to_owned()
    };
    open_step(&mut app, &w.project, clusters, field);
    // After the 0.5 that is there.
    app.type_text(field, "7").unwrap();
    wait_for(&mut app, "id:agent-composer");
    let asks = json!({"step": QUALITY, "then": [clusters]});
    agent_call(&mut app, "guide_run", &asks);
    let run = "id:guide >> id:guide-run-yes";
    open_step(&mut app, &w.project, QUALITY, run);
    let guide = start_step(&mut app, &w, QUALITY, run);
    close_project(&mut app, &w, "Close");
    let path = || w.project.clone();
    recovery::call::<serde_json::Value>(&w.socket, Call::UntrustFolder { path: path() });
    release(&w);
    ends_soon(&mut app, &w, &guide);
    wait_outside(&mut app, "the agent's answer", LONG, || {
        said(&w, "trust") > 0
    });
    assert_eq!(stands(&w, QUALITY), (GuidedStatus::Done, 2));
    assert_eq!(stands(&w, clusters).1, 0);
    recovery::call::<serde_json::Value>(&w.socket, Call::TrustFolder { path: path() });

    open_again(&mut app, &w);
    open_step(&mut app, &w.project, clusters, line);
    assert_eq!(typed(&app), "0.57");
    // Also once R is there and the tables are read.
    ready(&mut app);
    assert!(app.screen().matches(line).unwrap(), "{}", texts(&app));
    app.type_text(field, "1").unwrap();
    app.wait_for_gone(line, LONG).unwrap();
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    open_again(&mut app, &w);
    open_step(&mut app, &w.project, clusters, field);
    ready(&mut app);
    assert!(!app.screen().matches(line).unwrap());
    assert_eq!(stands(&w, clusters).1, 0);
    close(app, w);
}

/// Stopped as the project closes, with the agent no longer waiting: History
/// and the page say so, what came of it is kept for the agent's next message,
/// and nothing of the card runs.
#[test]
fn stop_kernels_and_close_ends_an_agents_card() {
    let Some((w, mut app, guide)) = approved() else {
        return;
    };
    let gives_up = w.messages.with_file_name("give-up");
    std::fs::write(&gives_up, "cancel").unwrap();
    wait_outside(&mut app, "the agent to stop waiting", LONG, || {
        !gives_up.exists()
    });
    app.wait(Duration::from_secs(1)).unwrap();
    close_project(&mut app, &w, "Stop Kernels and Close");
    ends_soon(&mut app, &w, &guide);
    wait_outside(&mut app, "the step's line", LONG, || {
        stands(&w, QUALITY).1 == 1
    });
    stopped(&w);
    wait_outside(&mut app, "the agent's answer", LONG, || {
        !told(&w).is_empty()
    });
    let all = told(&w);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0]["status"], "stopped", "{all:?}");
    assert_eq!(all[0]["problem"], "The analyst stopped the step.");
    release(&w);
    open_again(&mut app, &w);
    wait_for(
        &mut app,
        "text:/^Stopped after .+\\. Run it again to continue\\.$/",
    );
    ready(&mut app);
    app.wait(Duration::from_secs(3)).unwrap();
    assert!(!app.screen().matches("id:guided-stop").unwrap());
    assert_eq!(stands(&w, GuidedStepId::Clusters).1, 0);
    assert_eq!(told(&w).len(), 1);
    close(app, w);
}
