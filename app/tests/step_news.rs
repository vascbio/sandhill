//! A Guide's step told outside its project (Juanjose, 2026-12-23, Q1803 A,
//! `docs/design/guide-background-plan.md`, phase 5), on nsh's headless
//! driver with real R on PBMC3k's cells: Recent's words while it runs and
//! until its project is opened, the notification as a run of a minute or
//! more ends, once and only while the step isn't on screen, what a press on
//! it opens, and the step's name beside its R in the device menu.
//!
//! Notifications are recorded, never posted. A run is made more than a
//! minute old in the background program's own file of it, with that program
//! ended and started again around the change, as after an update.
//!
//! Needs what `guide_stop.rs` needs, and skips with a message as it does.

#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use nsh_testing::Headless;
use sandhill::notifications::{Act, asked, recorded};
use sandhill_proto::{Call, GuidedLanguage, GuidedStatus, GuidedStepId, SessionInfo, TerminalInfo};
use serde_json::Value;

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::alone;
use support::guide_held::{
    LONG, answers, close, ends_soon, hold, name, open, open_again, press_close, running,
    slow_steps, stands, start_step, wait_quit,
};
use support::guide_peaks::{open_step, texts, wait_for};
use support::guide_world::{World, cells_world};
use support::{recovery, wait_outside, welcome_back};

const RUN: &str = "id:guided-run";
/// Welcome's page of that name.
const RECENT: &str = "id:page-projects";
const QUALITY: GuidedStepId = GuidedStepId::Quality;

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

fn finishes(app: &mut Headless, w: &World, runs: usize) {
    wait_outside(app, "the step's result", LONG, || {
        stands(w, QUALITY) == (GuidedStatus::Done, runs)
    });
}

/// The background program's file of the project's run.
fn run_file(w: &World) -> PathBuf {
    let folder = w.state.join("step-runs");
    let mut found = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path().join("run.json"))
        .filter(|file| file.is_file());
    let one = found.next().expect("the run has a file");
    assert!(found.next().is_none(), "one project, one run");
    one
}

/// The background program ends and starts again; the step's R lives on. The
/// step began two minutes earlier than it did.
fn two_minutes_older(w: &mut World) {
    let file = run_file(w);
    older_in(w, &file);
}

/// The same with the file that says when the run began.
fn older_in(w: &mut World, file: &Path) {
    changed_in(w, file, |run| {
        let began = run["started_ms"].as_i64().unwrap();
        run["started_ms"] = (began - 120_000).into();
    });
}

/// The background program ends, and finds the run's `file` changed as it
/// starts again.
fn changed_in(w: &mut World, file: &Path, change: impl FnOnce(&mut Value)) {
    w.serve.kill().unwrap();
    w.serve.wait().unwrap();
    let mut run: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    change(&mut run);
    std::fs::write(file, run.to_string()).unwrap();
    w.serve = recovery::serve(&w.exe, &w.home, &w.state, None);
    // It has the step's R again before it answers.
    let start = Instant::now();
    let list = || recovery::try_call::<Vec<SessionInfo>>(&w.socket, Call::ListSessions);
    while list().is_err() {
        assert!(
            start.elapsed() < LONG,
            "the background program never answered"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// How many notifications the tests before this one left: the list is the
/// whole program's, and their projects have the same name.
static BEFORE: AtomicUsize = AtomicUsize::new(0);

/// One test at a time, each with only its own notifications.
fn begin() -> impl Drop {
    let alone = alone();
    BEFORE.store(recorded().len(), Ordering::SeqCst);
    alone
}

/// What was shown for `w`'s steps: each notification's id, title and words.
fn told(w: &World) -> Vec<[String; 3]> {
    let ours = format!("{}: ", name(w));
    let all = recorded().into_iter().skip(BEFORE.load(Ordering::SeqCst));
    all.filter_map(|act| match act {
        Act::Show { id, title, body } if title.starts_with(&ours) => Some([id, title, body]),
        _ => None,
    })
    .collect()
}

fn is_told(app: &mut Headless, w: &World, times: usize) {
    wait_outside(app, "the notification", LONG, || told(w).len() >= times);
    // Its R ends too, which is said once more.
    app.wait(Duration::from_secs(2)).unwrap();
    assert_eq!(told(w).len(), times, "{:?}", told(w));
}

/// Pressed, as macOS reports a press to the app.
fn press_notice(app: &mut Headless, id: &str) {
    app.engine().control().dispatch_event(
        nsh_core::ROOT_ID,
        nsh_core::EventKind::Notification,
        nsh_core::EventPayload::Map(vec![(
            nsh_core::notifications::NotificationEvent::PRESSED,
            nsh_core::PayloadValue::Str(id.to_owned()),
        )]),
    );
}

fn close_project(app: &mut Headless, w: &World) {
    answers(app, "Close");
    press_close(app, w);
    welcome_back(app, LONG);
    app.press(RECENT).unwrap();
}

/// Recent's row of the project, in the group titled `group`.
fn recent(w: &World, group: &str, words: &str) -> String {
    format!(
        "id:recent-group-{group} >> id:project-{} >> id:project-state >> text:{words}",
        w.project
    )
}

/// Recent has nothing more to say of the project, nor of its R, which ends
/// a moment after the project has closed.
fn nothing_to_say(app: &mut Headless, w: &World) {
    wait_for(app, &recent(w, "opened-before", "opened today"));
}

/// With the step running, which quitting asks about.
fn quit(app: &mut Headless) {
    app.quit_request().unwrap();
    wait_for(app, "id:quit-card");
    app.press("id:quit-keep-running-and-quit").unwrap();
    wait_quit(app, Duration::from_secs(20));
}

/// Sandhill opened with no project: Welcome alone.
fn open_on_welcome(w: &World) -> Headless {
    recovery::set_env(&w.dir.app_daemon(&w.exe).unwrap(), &w.home, &w.state);
    let mut app = Headless::start(support::app_config(1650.0, 962.0)).unwrap();
    app.wait_for_within(RECENT, LONG).unwrap();
    app.press(RECENT).unwrap();
    app
}

/// Connected again from the device menu, with the project still open.
fn reconnect(app: &mut Headless) {
    wait_for(
        app,
        "text:/^The connection ended\\. The step goes on without it/",
    );
    app.press("id:device-capsule").unwrap();
    wait_for(app, "id:c-connect");
    app.press("id:c-connect").unwrap();
    wait_for(app, "text:/^Checking cell quality…/");
}

#[test]
fn a_closed_projects_step_is_told_once_and_opened_from_there() {
    let _alone = begin();
    let Some((mut w, mut app, guide)) = held() else {
        return;
    };
    // Run asked macOS whether Sandhill may notify (here only recorded).
    assert!(asked());
    // Beside its R in the device menu.
    app.press("id:main-menu").unwrap();
    app.press("id:mm-guided-layout").unwrap();
    wait_for(&mut app, "id:device-capsule");
    app.press("id:device-capsule").unwrap();
    wait_for(
        &mut app,
        "id:device-kernels >> text:/^· Quality check(, Console)?$/",
    );
    app.press_key("escape").unwrap();

    close_project(&mut app, &w);
    wait_for(&mut app, &recent(&w, "running", "Checking cell quality"));
    wait_for(&mut app, &recent(&w, "running", "/^ · \\d+s$/"));
    wait_for(&mut app, "text:1 running");
    quit(&mut app);
    drop(app);
    two_minutes_older(&mut w);

    // A Sandhill opened under it, with no project open.
    let mut app = open_on_welcome(&w);
    wait_for(&mut app, &recent(&w, "running", "Checking cell quality"));
    wait_for(&mut app, &recent(&w, "running", "/^ · 2m \\d\\ds$/"));
    assert!(told(&w).is_empty());
    release(&w);
    finishes(&mut app, &w, 1);
    is_told(&mut app, &w, 1);
    let [id, title, body] = told(&w).remove(0);
    assert_eq!(title, format!("{}: quality check finished", name(&w)));
    assert!(body.starts_with("Ran on This Mac in 2m "), "{body}");
    ends_soon(&mut app, &w, &guide);
    wait_for(
        &mut app,
        &recent(&w, "opened-before", "Quality check finished"),
    );

    // Pressed: its project opens, on the step.
    press_notice(&mut app, &id);
    wait_for(&mut app, &format!("id:project-capsule-{}", name(&w)));
    wait_for(&mut app, "text:Cells kept");
    // Shown there, Recent says nothing more of it.
    close_project(&mut app, &w);
    nothing_to_say(&mut app, &w);
    assert_eq!(told(&w).len(), 1);
    close(app, w);
}

#[test]
fn a_step_that_ended_before_sandhill_was_opened_is_only_in_recent() {
    let _alone = begin();
    let Some((mut w, mut app, guide)) = held() else {
        return;
    };
    close_project(&mut app, &w);
    quit(&mut app);
    drop(app);
    two_minutes_older(&mut w);
    // Its R is gone, too.
    recovery::signal_r(w.dir.path(), "-KILL");
    let start = Instant::now();
    while running(&w, &guide) || run_file_end(&w).is_null() {
        assert!(start.elapsed() < LONG, "the step never ended");
        std::thread::sleep(Duration::from_millis(100));
    }
    release(&w);

    let mut app = open_on_welcome(&w);
    wait_for(
        &mut app,
        &recent(&w, "opened-before", "Quality check didn’t finish"),
    );
    app.wait(Duration::from_secs(2)).unwrap();
    assert!(told(&w).is_empty(), "{:?}", told(&w));
    // Until the project is opened, which says it there.
    open_again(&mut app, &w);
    wait_for(&mut app, "text:/^R stopped at \\d\\d:\\d\\d, so this step/");
    close_project(&mut app, &w);
    nothing_to_say(&mut app, &w);
    close(app, w);
}

fn run_file_end(w: &World) -> Value {
    let run: Value = serde_json::from_slice(&std::fs::read(run_file(w)).unwrap()).unwrap();
    run["end"].clone()
}

/// With the window open, which shows the end itself and says so at once.
/// Its device's own link is gone since the background program ended.
#[test]
fn an_open_projects_step_is_told_only_while_it_is_out_of_sight() {
    let _alone = begin();
    let Some((mut w, mut app, _)) = held() else {
        return;
    };
    app.press("id:main-menu").unwrap();
    app.press("id:mm-guided-layout").unwrap();
    wait_for(&mut app, "id:device-capsule");
    two_minutes_older(&mut w);
    reconnect(&mut app);
    release(&w);
    finishes(&mut app, &w, 1);
    wait_for(&mut app, "text:Ready to continue");
    app.wait(Duration::from_secs(2)).unwrap();
    assert!(told(&w).is_empty(), "it was on screen: {:?}", told(&w));

    // Another step of the Guide shows as it ends.
    start_step(&mut app, &w, QUALITY, RUN);
    two_minutes_older(&mut w);
    reconnect(&mut app);
    open_step(
        &mut app,
        &w.project,
        GuidedStepId::Clusters,
        "text:/^scop groups cells /",
    );
    release(&w);
    finishes(&mut app, &w, 2);
    is_told(&mut app, &w, 1);
    let [id, ..] = told(&w).remove(0);
    press_notice(&mut app, &id);
    wait_for(&mut app, "text:Cells kept");
    assert!(!texts(&app).contains("scop groups cells"));
    close(app, w);
}

/// Under a minute, and stopped by the analyst: Recent alone has it.
#[test]
fn a_short_run_shows_no_notification() {
    let _alone = begin();
    let Some((w, mut app, _)) = held() else {
        return;
    };
    close_project(&mut app, &w);
    release(&w);
    finishes(&mut app, &w, 1);
    wait_for(
        &mut app,
        &recent(&w, "opened-before", "Quality check finished"),
    );
    assert!(Path::new(&w.project).is_dir());
    assert!(told(&w).is_empty(), "{:?}", told(&w));
    close(app, w);
}

/// Immunofluorescence's steps are jobs, which only the background program
/// knows of. The stand-in reader of `guide_ai_images.rs` checks the images.
#[test]
fn an_image_step_is_told_as_the_others_are() {
    let _alone = begin();
    let Some(mut w) = support::guide_bench::cells_world("codex") else {
        return;
    };
    let quality = GuidedStepId::ImageQuality;
    let held = w.dir.path().join("hold-images");
    std::fs::write(&held, "").unwrap();
    let mut app = open(&w);
    open_step(&mut app, &w.project, quality, "id:quality-check");
    app.press("id:quality-check").unwrap();
    wait_for(&mut app, "id:images-stop");
    assert!(asked());
    close_project(&mut app, &w);
    wait_for(&mut app, &recent(&w, "running", "Checking the images"));
    quit(&mut app);
    drop(app);
    let jobs: Vec<TerminalInfo> = recovery::call(&w.socket, Call::ListTerminals);
    let job = jobs.iter().find(|job| job.running).unwrap();
    let file = w.state.join("terminals").join(&job.id).join("meta.json");
    older_in(&mut w, &file);

    let mut app = open_on_welcome(&w);
    wait_for(&mut app, &recent(&w, "running", "Checking the images"));
    wait_for(&mut app, &recent(&w, "running", "/^ · 2m \\d\\ds$/"));
    std::fs::remove_file(&held).unwrap();
    is_told(&mut app, &w, 1);
    let [id, title, body] = told(&w).remove(0);
    assert_eq!(title, format!("{}: image quality finished", name(&w)));
    assert!(body.starts_with("Ran on This Mac in 2m "), "{body}");
    wait_for(
        &mut app,
        &recent(&w, "opened-before", "Image quality finished"),
    );

    press_notice(&mut app, &id);
    wait_for(&mut app, &format!("id:project-capsule-{}", name(&w)));
    wait_for(&mut app, "text:Check Again");
    close_project(&mut app, &w);
    nothing_to_say(&mut app, &w);
    assert_eq!(told(&w).len(), 1);
    close(app, w);
}

/// A step that a newer Sandhill began, in one that is older again: the page
/// says so as the project opens, and Run doesn't go over it. The newer one
/// has its result.
#[test]
fn a_newer_sandhills_step_is_said_on_its_page() {
    let _alone = begin();
    let Some((mut w, mut app, _)) = held() else {
        return;
    };
    close_project(&mut app, &w);
    quit(&mut app);
    drop(app);
    let file = run_file(&w);
    let version = |run: &mut Value, more: i64| {
        run["version"] = (run["version"].as_i64().unwrap() + more).into();
    };
    changed_in(&mut w, &file, |run| version(run, 1));
    let newer = std::fs::read(&file).unwrap();

    let mut app = open(&w);
    let said = "text:/^A newer Sandhill began a step of this analysis/";
    wait_for(&mut app, said);
    wait_for(&mut app, RUN);
    app.wait(Duration::from_secs(1)).unwrap();
    app.press(RUN).unwrap();
    app.wait(Duration::from_secs(1)).unwrap();
    wait_for(&mut app, said);
    assert_eq!(std::fs::read(&file).unwrap(), newer);
    assert_eq!(stands(&w, QUALITY).1, 0);
    drop(app);

    changed_in(&mut w, &file, |run| version(run, -1));
    release(&w);
    let mut app = open(&w);
    finishes(&mut app, &w, 1);
    wait_for(&mut app, "text:Cells kept");
    close(app, w);
}
