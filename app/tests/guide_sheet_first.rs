//! Nobody can press Run until the sample sheet has been read, by hand or on
//! an agent's card, so that no step starts on the groups that Sandhill
//! guesses from the samples' names (Juanjose, 2026-12-23,
//! `docs/design/guide-background-plan.md`, phase 3). On nsh's headless
//! driver with real R, which waits in the middle of reading the sheet while
//! a file of the test's is on the disk.
//!
//! The samples' names say Vehicle and R1881; the sheet's groups go across
//! them, so what a step ran with tells which it used.
//!
//! Needs what `guide_ai.rs` needs, and skips with a message as it does.
//! R's installed libraries are only read.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{
    Call, GuidedAnalysis, GuidedKind, GuidedLanguage, GuidedStatus, GuidedStepId, QuickRequest,
};
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_held::{LONG, close, hold, open, r_holds, runs, sessions, stands};
use support::guide_peaks::{call, open_step, pick_claude, step, texts, wait_for, wait_record};
use support::guide_world::{SAMPLES, World, claude_world, record};
use support::recovery::{self, signal_r};
use support::wait_outside;

const RUN: &str = "id:guided-run";
const CARD_RUN: &str = "id:guide >> id:guide-run-yes";
const READING: &str = "text:Reading the sample sheet…";
const QUALITY: GuidedStepId = GuidedStepId::Quality;

/// The made-up LNCaP counts with a sample sheet, `rows` of a treatment for
/// each sample, and R held where it reads the sheet.
fn world(rows: impl Fn(usize, &str) -> String) -> Option<World> {
    let mut w = claude_world()?;
    let lab = w.dir.path().canonicalize().unwrap().join("lab");
    let mut text = String::from("sample,treatment\n");
    for (i, sample) in SAMPLES.iter().enumerate() {
        text.push_str(&rows(i, sample));
    }
    let sheet = lab.join("samples.csv");
    std::fs::write(&sheet, text).unwrap();
    let path = |file: &Path| file.to_string_lossy().into_owned();
    w.project = recovery::call(
        &w.socket,
        Call::GuidedCreate {
            language: GuidedLanguage::R,
            kind: GuidedKind::BulkRnaseq,
            parent: path(&lab),
            name: "LNCaP sheet".into(),
            inputs: vec![path(&lab.join("LNCaP_R1881_counts.csv"))],
            sheet: Some(path(&sheet)),
        },
    );
    let mut analysis: GuidedAnalysis = record(&w.project);
    for step in &mut analysis.steps {
        if step.id == GuidedStepId::Samples {
            step.status = GuidedStatus::Done;
        }
    }
    let _: Value = recovery::call(
        &w.socket,
        Call::GuidedSave {
            project: w.project.clone(),
            analysis: Box::new(analysis),
        },
    );
    r_holds(
        &w,
        "library(methods)\n  sheet <- bquote(if (any(vapply(sys.calls(), function(call) \
         identical(call[[1L]], as.name(\"sample_factors\")), NA))) .(held))\n  \
         invisible(suppressMessages(trace(\"anyDuplicated\", sheet, print = FALSE, \
         where = baseenv())))",
    );
    Some(w)
}

/// Every other sample is A, across what the names say.
fn across(i: usize, sample: &str) -> String {
    format!("{sample},{}\n", if i.is_multiple_of(2) { "A" } else { "B" })
}

fn wait_on(app: &mut Headless, button: &str) {
    app.wait_until("Run to be on", LONG, |screen| {
        screen.enabled(button).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
}

/// Off now and for a while; pressed all the same, it starts nothing.
fn stays_off(app: &mut Headless, w: &World, button: &str) {
    let before = stands(w, QUALITY);
    for _ in 0..10 {
        let on = app.screen().enabled(button).unwrap_or(false);
        assert!(!on, "{}", texts(app));
        app.wait(Duration::from_millis(200)).unwrap();
    }
    let _ = app.press(button);
    app.wait(Duration::from_secs(1)).unwrap();
    assert_eq!(stands(w, QUALITY), before);
    let all = runs(w, &sessions(w)[0].id);
    assert!(!all.iter().any(|run| run.code.contains("pca")), "{all:?}");
}

/// Quality check ran `times` times, and coloured by the sheet's groups.
fn ran_with_the_sheets_groups(app: &mut Headless, w: &World, times: usize) {
    wait_record(app, w, "Quality check", |analysis| {
        step(analysis, QUALITY).history.len() == times
    });
    let analysis = record(&w.project);
    let step = step(&analysis, QUALITY);
    assert!(
        matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning),
        "{step:?}"
    );
    let colours: Vec<_> = step
        .requests
        .iter()
        .filter_map(|request| match request {
            QuickRequest::Plot { settings, .. } => Some(serde_json::to_string(settings).unwrap()),
            _ => None,
        })
        .collect();
    assert!(!colours.is_empty());
    for settings in colours {
        assert!(settings.contains("treatment"), "{settings}");
        assert!(!settings.contains("Vehicle\""), "{settings}");
    }
}

/// By hand: Run is off until the sheet is read. The same after R stopped:
/// Run starts R again, and the step waits for the sheet once more.
#[test]
fn run_waits_for_the_sample_sheet() {
    let Some(w) = world(across) else { return };
    std::fs::write(hold(&w), "").unwrap();
    let mut app = open(&w);
    open_step(&mut app, &w.project, QUALITY, READING);
    stays_off(&mut app, &w, RUN);
    std::fs::remove_file(hold(&w)).unwrap();
    wait_on(&mut app, RUN);
    app.press(RUN).unwrap();
    ran_with_the_sheets_groups(&mut app, &w, 1);

    wait_on(&mut app, RUN);
    let first = sessions(&w)[0].id.clone();
    signal_r(w.dir.path(), "-KILL");
    wait_outside(&mut app, "R to be gone", LONG, || sessions(&w).is_empty());
    wait_on(&mut app, RUN);
    std::fs::write(hold(&w), "").unwrap();
    app.press(RUN).unwrap();
    wait_outside(&mut app, "R started again", LONG, || {
        sessions(&w).iter().any(|s| s.id != first)
    });
    wait_for(&mut app, READING);
    stays_off(&mut app, &w, RUN);
    std::fs::remove_file(hold(&w)).unwrap();
    ran_with_the_sheets_groups(&mut app, &w, 2);
    close(app, w);
}

/// An agent's card: its Run is off until the sheet is read, and the step
/// then takes the sheet's groups.
#[test]
fn an_agents_card_waits_for_the_sample_sheet() {
    let Some(w) = world(across) else { return };
    std::fs::write(hold(&w), "").unwrap();
    let mut app = open(&w);
    wait_for(&mut app, "id:agent-composer");
    pick_claude(&mut app);
    open_step(&mut app, &w.project, QUALITY, READING);
    call(&mut app, "guide_run", &json!({"step": QUALITY}));
    wait_for(&mut app, CARD_RUN);
    stays_off(&mut app, &w, CARD_RUN);
    std::fs::remove_file(hold(&w)).unwrap();
    wait_on(&mut app, CARD_RUN);
    app.press(CARD_RUN).unwrap();
    ran_with_the_sheets_groups(&mut app, &w, 1);
    let analysis = record(&w.project);
    let history = &step(&analysis, QUALITY).history;
    assert!(history[0].author.is_some(), "{history:?}");
    close(app, w);
}

/// A sheet that can't be read: the groups stay a guess, and Run stays off
/// and says what to do.
#[test]
fn a_sheet_that_cant_be_read_leaves_run_off() {
    // Vehicle_1 twice.
    let twice = |i: usize, sample: &str| {
        let again = if i == 0 {
            across(1, sample)
        } else {
            String::new()
        };
        across(i, sample) + &again
    };
    let Some(w) = world(twice) else { return };
    let mut app = open(&w);
    open_step(&mut app, &w.project, QUALITY, RUN);
    wait_for(&mut app, "text:/more than once/");
    stays_off(&mut app, &w, RUN);
    close(app, w);
}
