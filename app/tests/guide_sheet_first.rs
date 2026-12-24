//! Nobody can press Run until the sample sheet has been read, by hand, on
//! an agent's card or with Run Again, so that no step starts on the groups
//! that Sandhill guesses from the samples' names (Juanjose, 2026-12-23,
//! `docs/design/done/guide-background-plan.md`, phase 3). On nsh's headless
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
    skips,
};
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::airway::{no_deseq2, no_pinned_pubomixr};
use support::guide_bench::alone;
use support::guide_held::{
    LONG, answers, close, hold, open, open_again, press_close, r_holds, runs, sessions, stands,
};
use support::guide_peaks::{call, open_step, pick_claude, step, texts, wait_for, wait_record};
use support::guide_world::{SAMPLES, World, claude_world, record};
use support::recovery::{self, signal_r};
use support::{wait_outside, welcome_back};

const RUN: &str = "id:guided-run";
const CARD_RUN: &str = "id:guide >> id:guide-run-yes";
const READING: &str = "text:Reading the sample sheet…";
const QUALITY: GuidedStepId = GuidedStepId::Quality;
const CHANGED: GuidedStepId = GuidedStepId::Changed;
const PATHWAYS: GuidedStepId = GuidedStepId::Pathways;

/// The made-up LNCaP counts with a sample sheet, `rows` of a treatment for
/// each sample, and R held where it reads the sheet. The steps `before` have
/// run.
fn world(before: &[GuidedStepId], rows: impl Fn(usize, &str) -> String) -> Option<World> {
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
        if before.contains(&step.id) {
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

/// Whether R can run Find changed genes and draw its figures.
#[track_caller]
fn finds_genes(w: &World) -> bool {
    let why = no_deseq2(&w.home).or_else(|| no_pinned_pubomixr(&w.home));
    if let Some(why) = &why {
        skips::test(why);
    }
    why.is_none()
}

fn wait_on(app: &mut Headless, button: &str) {
    app.wait_until("Run to be on", LONG, |screen| {
        screen.enabled(button).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
}

/// Off now and for a while; pressed all the same, it starts nothing.
fn stays_off(app: &mut Headless, w: &World, button: &str) {
    let steps = [QUALITY, CHANGED, PATHWAYS];
    let before = steps.map(|id| stands(w, id));
    for _ in 0..10 {
        let on = app.screen().enabled(button).unwrap_or(false);
        assert!(!on, "{}", texts(app));
        app.wait(Duration::from_millis(200)).unwrap();
    }
    let _ = app.press(button);
    app.wait(Duration::from_secs(1)).unwrap();
    assert_eq!(steps.map(|id| stands(w, id)), before);
    let all = runs(w, &sessions(w)[0].id);
    let step = |code: &str| {
        ["pca", "differential", "enrich"]
            .iter()
            .any(|a| code.contains(a))
    };
    assert!(!all.iter().any(|run| step(&run.code)), "{all:?}");
}

/// `id` ran `times` times, and with the sheet's groups.
fn ran_with_the_sheets_groups(app: &mut Headless, w: &World, id: GuidedStepId, times: usize) {
    wait_record(app, w, "the step", |analysis| {
        step(analysis, id).history.len() == times
    });
    let analysis = record(&w.project);
    let step = step(&analysis, id);
    assert!(
        matches!(step.status, GuidedStatus::Done | GuidedStatus::Warning),
        "{step:?}"
    );
    let with_groups: Vec<_> = step
        .requests
        .iter()
        .filter(|request| !matches!(request, QuickRequest::Load { .. }))
        .collect();
    assert!(!with_groups.is_empty());
    for request in with_groups {
        let asked = serde_json::to_value(request).unwrap();
        if let QuickRequest::Differential { .. } = request {
            // The names' groups are offered as well; what is compared counts.
            let design = &asked["settings"]["design"];
            assert_eq!(design["formula"], "~ treatment", "{asked}");
            assert!(asked.to_string().contains("\"treatment\""), "{asked}");
        } else {
            assert!(asked.to_string().contains("treatment"), "{asked}");
            assert!(!asked.to_string().contains("Vehicle\""), "{asked}");
        }
    }
}

/// By hand: Run is off until the sheet is read. The same after R stopped:
/// Run starts R again, and the step waits for the sheet once more.
#[test]
fn run_waits_for_the_sample_sheet() {
    let _alone = alone();
    let Some(w) = world(&[GuidedStepId::Samples], across) else {
        return;
    };
    std::fs::write(hold(&w), "").unwrap();
    let mut app = open(&w);
    open_step(&mut app, &w.project, QUALITY, READING);
    stays_off(&mut app, &w, RUN);
    std::fs::remove_file(hold(&w)).unwrap();
    wait_on(&mut app, RUN);
    app.press(RUN).unwrap();
    ran_with_the_sheets_groups(&mut app, &w, QUALITY, 1);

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
    ran_with_the_sheets_groups(&mut app, &w, QUALITY, 2);
    close(app, w);
}

/// An agent's card: its Run is off until the sheet is read, and the step
/// then takes the sheet's groups.
fn a_card_waits_for_the_sample_sheet(id: GuidedStepId) {
    let _alone = alone();
    let before = [GuidedStepId::Samples, QUALITY];
    let before = if id == CHANGED {
        &before[..]
    } else {
        &before[..1]
    };
    let Some(w) = world(before, across).filter(|w| id == QUALITY || finds_genes(w)) else {
        return;
    };
    std::fs::write(hold(&w), "").unwrap();
    let mut app = open(&w);
    wait_for(&mut app, "id:agent-composer");
    pick_claude(&mut app);
    open_step(&mut app, &w.project, id, READING);
    call(&mut app, "guide_run", &json!({"step": id}));
    wait_for(&mut app, CARD_RUN);
    stays_off(&mut app, &w, CARD_RUN);
    std::fs::remove_file(hold(&w)).unwrap();
    wait_on(&mut app, CARD_RUN);
    app.press(CARD_RUN).unwrap();
    ran_with_the_sheets_groups(&mut app, &w, id, 1);
    let analysis = record(&w.project);
    let history = &step(&analysis, id).history;
    assert!(history[0].author.is_some(), "{history:?}");
    close(app, w);
}

#[test]
fn an_agents_card_waits_for_the_sample_sheet() {
    a_card_waits_for_the_sample_sheet(QUALITY);
}

#[test]
fn an_agents_card_for_changed_genes_waits_for_the_sample_sheet() {
    a_card_waits_for_the_sample_sheet(CHANGED);
}

/// A sheet that can't be read: the groups stay a guess, and Run stays off
/// and says what to do.
#[test]
fn a_sheet_that_cant_be_read_leaves_run_off() {
    let _alone = alone();
    // Vehicle_1 twice.
    let twice = |i: usize, sample: &str| {
        let again = if i == 0 {
            across(1, sample)
        } else {
            String::new()
        };
        across(i, sample) + &again
    };
    let Some(w) = world(&[GuidedStepId::Samples], twice) else {
        return;
    };
    let mut app = open(&w);
    open_step(&mut app, &w.project, QUALITY, RUN);
    wait_for(&mut app, "text:/more than once/");
    stays_off(&mut app, &w, RUN);
    close(app, w);
}

/// Find changed genes, and Pathways after it, wait for the sheet as Quality
/// check does, each time the analysis opens.
#[test]
fn find_changed_genes_and_pathways_wait_for_the_sample_sheet() {
    let _alone = alone();
    let before = [GuidedStepId::Samples, QUALITY];
    let Some(w) = world(&before, across).filter(finds_genes) else {
        return;
    };
    std::fs::write(hold(&w), "").unwrap();
    let mut app = open(&w);
    open_step(&mut app, &w.project, CHANGED, READING);
    stays_off(&mut app, &w, RUN);
    std::fs::remove_file(hold(&w)).unwrap();
    wait_on(&mut app, RUN);
    app.press(RUN).unwrap();
    ran_with_the_sheets_groups(&mut app, &w, CHANGED, 1);

    answers(&mut app, "Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    wait_outside(&mut app, "R to be gone", LONG, || sessions(&w).is_empty());
    std::fs::write(hold(&w), "").unwrap();
    open_again(&mut app, &w);
    open_step(&mut app, &w.project, PATHWAYS, READING);
    stays_off(&mut app, &w, RUN);
    std::fs::remove_file(hold(&w)).unwrap();
    wait_on(&mut app, RUN);
    close(app, w);
}

/// R stopped in the middle of reading the sheet, with the groups still a
/// guess: Run Again starts R, and the step takes the sheet's groups once
/// they are read.
fn run_again_takes_the_sheets_groups(id: GuidedStepId) {
    let _alone = alone();
    let before = [GuidedStepId::Samples, QUALITY];
    let before = if id == CHANGED {
        &before[..]
    } else {
        &before[..1]
    };
    let Some(w) = world(before, across).filter(|w| id == QUALITY || finds_genes(w)) else {
        return;
    };
    std::fs::write(hold(&w), "").unwrap();
    let mut app = open(&w);
    open_step(&mut app, &w.project, id, READING);
    let first = sessions(&w)[0].id.clone();
    signal_r(w.dir.path(), "-KILL");
    wait_outside(&mut app, "R to be gone", LONG, || sessions(&w).is_empty());
    wait_on(&mut app, RUN);
    app.press(RUN).unwrap();
    wait_outside(&mut app, "R started again", LONG, || {
        sessions(&w).iter().any(|s| s.id != first)
    });
    wait_for(&mut app, READING);
    stays_off(&mut app, &w, RUN);
    std::fs::remove_file(hold(&w)).unwrap();
    ran_with_the_sheets_groups(&mut app, &w, id, 1);
    close(app, w);
}

#[test]
fn quality_check_run_again_takes_the_sheets_groups() {
    run_again_takes_the_sheets_groups(QUALITY);
}

#[test]
fn changed_genes_run_again_take_the_sheets_groups() {
    run_again_takes_the_sheets_groups(CHANGED);
}
