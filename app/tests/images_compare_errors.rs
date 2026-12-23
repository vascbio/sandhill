//! Immunofluorescence's Compare groups, when its run ends early (Juanjose,
//! 2026-12-23): with an error, by Stop, or because its program is gone. The
//! result before goes from the page and the step is out of date, with the
//! report after it, as in the RT-qPCR and Western blot Guides
//! (`qpcr_draw_errors.rs`). It is a job of its own, so it stays so with
//! Sandhill closed. What was measured in the photographs stays.
//!
//! Compare groups runs in real R. Needs what `guide_ai_images.rs` needs, and
//! skips with a message as it does.

#![cfg(target_os = "macos")]

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{GuidedAnalysis, GuidedStatus, GuidedStepId};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::bench_errors::{COMPARE, close, on_page, open_with, press_once_on};
use support::guide_bench::{alone, areas_world};
use support::guide_peaks::{open_step, step, texts, wait_for, wait_record};
use support::guide_world::{World, record};

const AREAS: GuidedStepId = GuidedStepId::PositiveAreas;
const REPORT: GuidedStepId = GuidedStepId::Report;
const RUN: &str = "id:compare-run";
const AGAIN: &str = "id:compare-again";
const EXPLORE: &str = "id:compare-explore";
const STOPPED: &str = "id:guided-footer >> text:Comparing stopped.";

#[derive(Clone, Copy, PartialEq)]
enum End {
    Error,
    Stop,
    Lost,
}

fn rscript(w: &World) -> PathBuf {
    w.messages.parent().unwrap().join("Rscript")
}

/// R's place taken by a program that ends as the test says: at once with an
/// error, or not until it is stopped.
fn stand_in(w: &World, end: End) -> PathBuf {
    let at = rscript(w);
    let real = std::fs::read_link(&at).unwrap();
    std::fs::remove_file(&at).unwrap();
    let body = match end {
        End::Error => "echo 'Error: the samples could not be compared' >&2\nexit 1\n",
        End::Stop | End::Lost => "while :; do sleep 1; done\n",
    };
    std::fs::write(&at, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
    real
}

/// The stand-in R and the job that started it, ended as a crash ends them.
fn lose(app: &mut Headless, w: &World) {
    let at = rscript(w).canonicalize().unwrap();
    for _ in 0..200 {
        let listed = Command::new("/bin/ps")
            .args(["-ww", "-axo", "pid=,ppid=,command="])
            .output()
            .unwrap();
        let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
        let found = listed
            .lines()
            .find(|line| line.contains(&*at.to_string_lossy()) && line.contains("/bin/sh"));
        if let Some(line) = found {
            let pids: Vec<&str> = line.split_whitespace().take(2).collect();
            assert!(pids[1].parse::<u32>().unwrap() > 1, "{line}");
            let sent = Command::new("/bin/kill")
                .args(["-KILL", pids[1], pids[0]])
                .status()
                .unwrap();
            assert!(sent.success());
            return;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    panic!("the job never started R\n{}", texts(app));
}

/// Compare groups' figures on its page, once it has ended well.
fn compared(app: &mut Headless, w: &World, runs: usize) -> Vec<String> {
    wait_record(app, w, "the groups compared", |now| {
        let step = step(now, COMPARE);
        step.history.len() == runs && !step.figures.is_empty()
    });
    let mut shown: Vec<String> = step(&record(&w.project), COMPARE)
        .figures
        .iter()
        .map(|figure| format!("id:guide-figure-{}", figure.file))
        .collect();
    shown.push(EXPLORE.into());
    for it in &shown {
        wait_for(app, it);
    }
    shown
}

fn ends(end: End) {
    let _alone = alone();
    let Some(w) = areas_world("codex") else {
        return;
    };
    let daemon = w.dir.app_daemon(&w.exe).unwrap();
    let mut app = open_with(&w, &daemon);
    open_step(&mut app, &w.project, COMPARE, RUN);
    press_once_on(&mut app, RUN);
    let older = compared(&mut app, &w, 1);
    open_step(&mut app, &w.project, REPORT, "id:report-write");
    press_once_on(&mut app, "id:report-write");
    wait_for(&mut app, "id:report-open");
    let before = record(&w.project);
    assert_eq!(step(&before, REPORT).status, GuidedStatus::Done);
    open_step(&mut app, &w.project, COMPARE, AGAIN);

    let real = stand_in(&w, end);
    press_once_on(&mut app, AGAIN);
    match end {
        End::Error => {}
        End::Stop => {
            wait_for(&mut app, "id:images-stop");
            app.press("id:images-stop").unwrap();
            wait_for(&mut app, "id:images-stop-confirm");
            app.press("id:images-stop-confirm").unwrap();
        }
        End::Lost => lose(&mut app, &w),
    }
    wait_for(&mut app, STOPPED);
    let put_away = |now: &GuidedAnalysis| {
        [COMPARE, REPORT].map(|id| step(now, id).status) == [GuidedStatus::OutOfDate; 2]
    };
    wait_record(&mut app, &w, "both steps out of date", put_away);
    let gone = |app: &Headless| {
        assert!(!on_page(app, &older), "{}", texts(app));
        assert!(!app.screen().matches(AGAIN).unwrap(), "{}", texts(app));
        assert!(!app.screen().matches("id:guided-continue").unwrap());
    };
    gone(&app);
    if end == End::Error {
        wait_for(&mut app, "text:/the samples could not be compared/");
    }

    // What the photographs gave stays as it was, and so does the report's
    // file, which can be opened but not written from what was put away.
    let now = record(&w.project);
    let kept = |analysis: &GuidedAnalysis| {
        let steps = analysis.steps.iter();
        let steps = steps.filter(|step| ![COMPARE, REPORT].contains(&step.id));
        (steps.cloned().collect::<Vec<_>>(), analysis.imaging.clone())
    };
    assert_eq!(kept(&now), kept(&before));
    assert_eq!(step(&now, AREAS).status, GuidedStatus::Done);
    assert_eq!(now.report_file, before.report_file);
    open_step(&mut app, &w.project, REPORT, "id:report-open");
    assert!(!app.screen().enabled("id:report-write").unwrap());

    // Still so with Sandhill closed and opened again, with R as it was.
    drop(app);
    let at = rscript(&w);
    std::fs::remove_file(&at).unwrap();
    std::os::unix::fs::symlink(real, &at).unwrap();
    let mut app = open_with(&w, &daemon);
    open_step(&mut app, &w.project, COMPARE, RUN);
    gone(&app);
    assert!(put_away(&record(&w.project)));

    press_once_on(&mut app, RUN);
    compared(&mut app, &w, 2);
    assert!(!app.screen().matches(STOPPED).unwrap(), "{}", texts(&app));
    let now = record(&w.project);
    assert_eq!(
        step(&now, COMPARE).facts["tests"],
        step(&before, COMPARE).facts["tests"]
    );
    close(app, w);
}

#[test]
fn an_error_puts_the_older_result_away() {
    ends(End::Error);
}

#[test]
fn stop_puts_the_older_result_away() {
    ends(End::Stop);
}

#[test]
fn a_lost_program_puts_the_older_result_away() {
    ends(End::Lost);
}
