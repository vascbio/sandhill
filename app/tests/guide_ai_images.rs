//! The AI works the Immunofluorescence Guide (`docs/design/ai-guide-plan.md`,
//! “RT-qPCR, Western blot and immunofluorescence”, Juanjose, 2026-12-22), on
//! nsh's headless driver with the Claude Code and Codex stand-ins. Compare
//! groups runs in real R; Image quality and Find the cells run as the
//! daemon's own jobs with a stand-in reader (`fixtures/fake-image-reader.py`),
//! so what a real one measures is not checked here.
//!
//! Needs what `guide_ai.rs` needs, with ggplot2 in R, and skips with a
//! message as it does.

#![cfg(target_os = "macos")]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{
    Call, CellFinder, CellPreparation, FindCellSettings, GuidedAnalysis, GuidedStatus,
    GuidedStepId, QuickInstalling,
};
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::{alone, areas_world, cells_world};
use support::guide_held::{LONG, answers, open_again, press_close, told};
use support::guide_peaks::{
    call, come_back, go_elsewhere, open_elsewhere, open_step, outdated_report, pick_claude, saved,
    step, texts, wait_for, wait_record,
};
use support::guide_world::{World, record, try_call};
use support::{recovery, wait_outside, welcome_back};

const QUALITY: GuidedStepId = GuidedStepId::ImageQuality;
const FIND: GuidedStepId = GuidedStepId::FindCells;
const COMPARE: GuidedStepId = GuidedStepId::CompareGroups;
const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aPgAAAABJRU5ErkJggg==";

fn open(w: &World) -> Headless {
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    wait_for(&mut app, "id:agent-composer");
    app
}

fn no_card(app: &Headless) -> bool {
    app.screen()
        .accessibility(Some("id:guide-run-card"))
        .unwrap()
        .is_none()
}

/// Run on the card, once it can be pressed.
fn approve(app: &mut Headless, pane: &str) {
    let run = format!("id:{pane} >> id:guide-run-yes");
    wait_for(app, &run);
    app.wait_until("Run to be ready", Duration::from_secs(30), |screen| {
        screen.enabled(&run).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    app.press(&run).unwrap();
    app.wait_for_gone("id:guide-run-card", Duration::from_secs(15))
        .unwrap();
}

/// Every run's own folder and figure names carry new letters: the names
/// without them.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    'text: while let Some(next) = rest.chars().next() {
        for (named, letters) in [
            ("image-groups-", None),
            ("found-", None),
            ("paper-", Some(32)),
            ("image-", Some(32)),
        ] {
            let Some(after) = rest.strip_prefix(named) else {
                continue;
            };
            let run = after
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(after.len());
            let mixed = after[..run].chars().any(|c| c.is_ascii_digit())
                || after[..run].chars().any(|c| c.is_ascii_uppercase())
                || run == 6;
            if letters.map_or(mixed, |n| n == run) {
                out.push_str(named);
                rest = &after[run..];
                continue 'text;
            }
        }
        out.push(next);
        rest = &rest[next.len_utf8()..];
    }
    out
}

/// The record but for the names, how long the runs took, their History and
/// the letters drawn anew for looking at the samples blind.
fn as_run(analysis: &GuidedAnalysis) -> Value {
    let mut analysis = analysis.clone();
    analysis.imaging.as_mut().unwrap().revision = 0;
    for step in &mut analysis.steps {
        step.history.clear();
        step.last_run_ms = None;
        if let Some(letters) = step.facts["blind_samples"].as_object_mut() {
            letters
                .values_mut()
                .for_each(|letter| *letter = Value::Null);
        }
    }
    serde_json::from_str(&plain(&serde_json::to_string(&analysis).unwrap())).unwrap()
}

/// The files `saved` holds, by their plain names. A PDF says when it was
/// drawn, so only its name counts: its picture is the PNG's.
fn files(
    saved: &BTreeMap<String, Vec<u8>>,
    keep: impl Fn(&str) -> bool,
) -> BTreeMap<String, Vec<u8>> {
    saved
        .iter()
        .filter(|(name, _)| keep(name))
        .map(|(name, bytes)| {
            let bytes = if name.ends_with(".pdf") {
                Vec::new()
            } else {
                bytes.clone()
            };
            (plain(name), bytes)
        })
        .collect()
}

/// The job the analyst's own press starts, to its record. The job before it
/// ends a moment after its own record, so this one asks again until then.
fn by_hand(w: &World, id: GuidedStepId, job: &Call) {
    let started = (0..100).find_map(|_| match try_call(&w.socket, job.clone()) {
        Ok(started) => Some(started),
        Err(err) if err.to_string().contains("already running") => {
            std::thread::sleep(Duration::from_millis(100));
            None
        }
        Err(err) => panic!("{err:#}"),
    });
    let started: QuickInstalling = serde_json::from_value(started.unwrap()).unwrap();
    for _ in 0..300 {
        if step(&record(&w.project), id).history.len() == 1 {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let log = std::fs::read_to_string(started.log).unwrap_or_default();
    panic!("{id:?} did not finish: {log}");
}

/// - Find the cells waits for Image quality, and a step the analyst
///   confirms is refused; neither shows a card.
/// - One card runs Image quality, then Find the cells. Both leave what the
///   same jobs left by hand, each with its own line in History.
/// - Once the analyst has corrected cells, finding them again is refused.
#[test]
fn the_ai_checks_the_images_and_finds_the_cells() {
    let _alone = alone();
    let Some(mut w) = cells_world("codex") else {
        return;
    };
    let fresh = std::fs::read(Path::new(&w.project).join(sandhill_proto::GUIDED_RECORD)).unwrap();
    by_hand(
        &w,
        QUALITY,
        &Call::CheckImages {
            project: w.project.clone(),
            allow_scheduler_node: false,
            author: None,
        },
    );
    let revision = record(&w.project).imaging.unwrap().revision;
    by_hand(
        &w,
        FIND,
        &Call::FindImageCells {
            project: w.project.clone(),
            revision,
            settings: FindCellSettings {
                finder: CellFinder::Classical,
                preparation: CellPreparation::Culture,
                ..FindCellSettings::default()
            },
            trial: false,
            replace_fixes: false,
            allow_scheduler_node: false,
            author: None,
        },
    );
    let hand = record(&w.project);
    let folder = Path::new(&w.project);
    let kept = saved(folder);
    // The analysis as it was before, for the agent.
    std::fs::write(folder.join(sandhill_proto::GUIDED_RECORD), fresh).unwrap();

    let mut app = open(&w);
    open_step(&mut app, &w.project, FIND, "id:find-cells");
    for (step, said) in [
        ("find-cells", "text:/Check the images first/"),
        (
            "check-cells",
            "text:/The analyst confirms the other steps in the Guide/",
        ),
    ] {
        call(&mut app, "guide_run", &json!({"step": step}));
        wait_for(&mut app, said);
        assert!(no_card(&app));
    }

    call(
        &mut app,
        "guide_run",
        &json!({"step": QUALITY, "then": [FIND]}),
    );
    wait_for(
        &mut app,
        "id:agents-pane >> text:Codex wants to run Image quality",
    );
    wait_for(&mut app, "id:agents-pane >> text:Then runs Find the cells.");
    // Its card is on Image quality's page, one press away.
    assert!(!app.screen().shows("id:guide >> id:guide-run-yes"));
    app.press("id:agents-pane >> text:Show in Guide").unwrap();
    approve(&mut app, "guide");
    wait_record(&mut app, &w, "both steps for the agent", |analysis| {
        step(analysis, FIND).history.len() == 1
    });
    let after = record(&w.project);
    for id in [QUALITY, FIND] {
        let ran = step(&after, id);
        assert_eq!(ran.history.len(), 1);
        assert_eq!(ran.history[0].author.as_ref().unwrap().agent, "Codex");
        assert!(ran.history[0].elapsed_ms.is_some() && ran.last_run_ms.is_some());
        assert!(step(&hand, id).history[0].author.is_none());
    }
    assert_eq!(as_run(&after), as_run(&hand));
    let new = |name: &str| !kept.contains_key(name);
    assert_eq!(
        files(&saved(folder), new),
        files(&kept, |name| name.starts_with("results/cells/"))
    );
    wait_for(&mut app, "text:/Run for Codex, approved by you/");

    // The agent is told what ran, and may ask again until a cell is corrected.
    app.wait(Duration::from_secs(1)).unwrap();
    let mut corrected = record(&w.project);
    corrected
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::CheckCells)
        .unwrap()
        .facts["corrections"] = json!({"f1": [{"kind": "remove", "cell": 4, "at_ms": 1}]});
    std::fs::write(
        folder.join(sandhill_proto::GUIDED_RECORD),
        serde_json::to_vec(&corrected).unwrap(),
    )
    .unwrap();
    call(&mut app, "guide_run", &json!({"step": FIND}));
    wait_for(&mut app, "text:/would drop the analyst’s own corrections/");
    assert!(no_card(&app));

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// The project closed while the images are being checked: the check goes on
/// for the agent, and the cells are found once the project is open again.
/// The agent hears of each as it ends.
#[test]
fn the_ais_card_goes_on_after_closing() {
    let _alone = alone();
    let Some(mut w) = cells_world("codex") else {
        return;
    };
    let hold = w.dir.path().join("hold-images");
    std::fs::write(&hold, "").unwrap();
    let mut app = open(&w);
    open_step(&mut app, &w.project, QUALITY, "id:guided-footer");
    call(
        &mut app,
        "guide_run",
        &json!({"step": QUALITY, "then": [FIND]}),
    );
    approve(&mut app, "guide");
    wait_for(&mut app, "id:images-stop");
    let gives_up = w.messages.with_file_name("give-up");
    std::fs::write(&gives_up, "silent").unwrap();
    wait_outside(&mut app, "the agent to stop waiting", LONG, || {
        !gives_up.exists()
    });
    answers(&mut app, "Close");
    press_close(&mut app, &w);
    welcome_back(&mut app, LONG);
    assert!(told(&w).is_empty(), "the check still runs");

    std::fs::remove_file(&hold).unwrap();
    wait_outside(&mut app, "the first answer", LONG, || !told(&w).is_empty());
    let first = &told(&w)[0];
    assert_eq!(first["status"], "waiting", "{first}");
    assert_eq!(first["steps"][0]["step"], json!(QUALITY));
    assert_eq!(first["waiting"], json!([FIND]));
    app.wait(Duration::from_secs(2)).unwrap();
    assert!(step(&record(&w.project), FIND).history.is_empty());

    open_again(&mut app, &w);
    wait_outside(&mut app, "the second answer", LONG, || told(&w).len() == 2);
    let second = &told(&w)[1];
    assert_eq!(second["status"], "completed", "{second}");
    assert_eq!(second["steps"][0]["step"], json!(FIND));
    let after = record(&w.project);
    for id in [QUALITY, FIND] {
        let ran = step(&after, id);
        assert_eq!(ran.history.len(), 1, "{id:?}");
        assert_eq!(ran.history[0].author.as_ref().unwrap().agent, "Codex");
    }
    app.wait(Duration::from_secs(1)).unwrap();
    assert_eq!(told(&w).len(), 2);
    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// The daemon killed while the images are checked again for the agent. The
/// job goes on without it, and the next daemon tells the agent how it
/// ended: with its own result, or, when the Mac took the job down too, that
/// there is none. The result from before isn't given for it, not even once
/// the job is off the list.
fn the_next_daemon_tells(dies: bool, listed: bool) {
    let _alone = alone();
    let Some(mut w) = cells_world("codex") else {
        return;
    };
    let check = Call::CheckImages {
        project: w.project.clone(),
        allow_scheduler_node: false,
        author: None,
    };
    by_hand(&w, QUALITY, &check);
    let mut app = open(&w);
    open_step(&mut app, &w.project, QUALITY, "id:guided-footer");
    let hold = w.dir.path().join("hold-images");
    std::fs::write(&hold, "").unwrap();
    call(&mut app, "guide_run", &json!({"step": QUALITY}));
    approve(&mut app, "guide");
    wait_for(&mut app, "id:images-stop");
    let gives_up = w.messages.with_file_name("give-up");
    std::fs::write(&gives_up, "silent").unwrap();
    wait_outside(&mut app, "the agent to stop waiting", LONG, || {
        !gives_up.exists()
    });

    w.serve.kill().unwrap();
    w.serve.wait().unwrap();
    assert!(told(&w).is_empty());
    let runs = std::fs::read_dir(w.state.join("step-runs")).unwrap();
    let card = runs
        .flatten()
        .find(|file| file.file_name().to_string_lossy().starts_with("card-"))
        .unwrap();
    let card: Value = serde_json::from_slice(&std::fs::read(card.path()).unwrap()).unwrap();
    let job = card["runs"]["by"]["job"]["terminal"].as_str().unwrap();
    if dies {
        recovery::signal_those(w.dir.path(), job, "-KILL");
    }
    if !listed {
        std::fs::remove_dir_all(w.state.join("terminals").join(job)).unwrap();
    }
    std::fs::remove_file(&hold).unwrap();
    if !dies {
        wait_record(&mut app, &w, "the job's result", |analysis| {
            step(analysis, QUALITY).history.len() == 2
        });
    }
    w.serve = recovery::serve(&w.exe, &w.home, &w.state, None);
    wait_outside(&mut app, "the agent's answer", LONG, || {
        !told(&w).is_empty()
    });
    app.wait(Duration::from_secs(1)).unwrap();
    let all = told(&w);
    assert_eq!(all.len(), 1, "{all:?}");
    let ran = step(&record(&w.project), QUALITY).history.len();
    if dies {
        assert_eq!((&all[0]["status"], ran), (&json!("stopped"), 1), "{all:?}");
        assert_eq!(all[0]["steps"], json!([]));
        assert!(!all[0]["problem"].as_str().unwrap().is_empty());
    } else {
        assert_eq!(
            (&all[0]["status"], ran),
            (&json!("completed"), 2),
            "{all:?}"
        );
    }
    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

#[test]
fn the_ais_job_goes_on_without_its_daemon() {
    the_next_daemon_tells(false, true);
}

#[test]
fn the_ais_job_that_died_with_its_daemon_has_no_result() {
    the_next_daemon_tells(true, true);
}

#[test]
fn the_ais_job_that_is_off_the_list_has_no_result() {
    the_next_daemon_tells(true, false);
}

/// - Compare groups in real R for the agent leaves the tables, figures and
///   record the run by hand before it left, plus its line in History.
/// - The report's methods name the AI only once it has run.
/// - A notebook reads the comparison's table by its step and name, and its
///   figure goes into the report.
#[test]
fn the_ai_compares_the_stained_areas() {
    let _alone = alone();
    let Some(mut w) = areas_world("claude") else {
        return;
    };
    let folder = Path::new(&w.project).to_path_buf();
    let mut app = open(&w);
    pick_claude(&mut app);
    open_step(&mut app, &w.project, COMPARE, "id:compare-run");
    open_elsewhere(&mut app, &w);
    app.wait_until("the measures", Duration::from_secs(60), |screen| {
        screen.enabled("id:compare-run").unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    let start = saved(&folder);
    // It ends with another project in front.
    app.press("id:compare-run").unwrap();
    go_elsewhere(&mut app);
    wait_record(&mut app, &w, "Compare groups by hand", |analysis| {
        step(analysis, COMPARE).history.len() == 1
    });
    come_back(&mut app, &w);
    wait_for(&mut app, "id:compare-again");
    let hand = record(&w.project);
    let kept = saved(&folder);
    let methods = write_report(&mut app, &w);
    assert!(!methods.contains("AI assistance contributed"), "{methods}");

    open_step(&mut app, &w.project, COMPARE, "id:compare-again");
    let before = saved(&folder);
    call(&mut app, "guide_run", &json!({"step": COMPARE}));
    approve(&mut app, "agents-pane");
    wait_record(&mut app, &w, "Compare groups for the agent", |analysis| {
        step(analysis, COMPARE).history.len() == 2
    });
    let after = record(&w.project);
    let ran = step(&after, COMPARE);
    assert_eq!(ran.history[1].author.as_ref().unwrap().agent, "Claude Code");
    assert!(ran.history[0].author.is_none());
    let mut same = after.clone();
    // Only the report written in between is out of date now.
    let report = |analysis: &GuidedAnalysis| step(analysis, GuidedStepId::Report).clone();
    assert_eq!(report(&after).status, GuidedStatus::OutOfDate);
    *same.steps.last_mut().unwrap() = report(&hand);
    same.steps[0].methods.clone_from(&hand.steps[0].methods);
    same.report_file.clone_from(&hand.report_file);
    same.report_sha256.clone_from(&hand.report_sha256);
    assert_eq!(as_run(&same), as_run(&hand));
    let by_hand = files(&kept, |name| !start.contains_key(name));
    assert!(by_hand.len() > 4, "{:?}", by_hand.keys());
    assert_eq!(
        files(&saved(&folder), |name| !before.contains_key(name)),
        by_hand
    );
    let methods = write_report(&mut app, &w);
    assert!(
        methods.contains("Compare groups by Claude Code"),
        "{methods}"
    );
    assert!(methods.contains("with the analyst’s approval"), "{methods}");

    let table = ran
        .outputs
        .iter()
        .find(|file| file.ends_with("/samples.csv"))
        .unwrap();
    call(
        &mut app,
        "guide_notebook",
        &json!({"name": "areas", "files": [table]}),
    );
    wait_for(&mut app, "id:guide-notebook-source");
    let source = std::fs::read_to_string(folder.join("notebooks/areas.qmd")).unwrap();
    assert!(
        source.contains(r#"guide_table("compare-groups", "samples.csv")"#),
        "{source}"
    );
    try_call(
        &w.socket,
        Call::GuideReportAdd {
            project: w.project.clone(),
            notebook: "notebooks/areas.qmd".into(),
            caption: "Stained area of every field".into(),
            code: "hist(guide_results[[1]]$value)".into(),
            png: PNG.into(),
        },
    )
    .unwrap();
    outdated_report(&w);
    app.press("id:guide-tab").unwrap();
    open_step(
        &mut app,
        &w.project,
        GuidedStepId::Report,
        "id:guide-report-figures >> text:Stained area of every field",
    );
    let methods = write_report(&mut app, &w);
    assert!(methods.contains("notebooks/"), "{methods}");
    let written = record(&w.project).report_file.unwrap();
    let written = std::fs::read_to_string(folder.join(written)).unwrap();
    assert!(written.contains("Stained area of every field"), "{written}");
    assert!(written.contains("## Pictures for the paper"), "{written}");

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// Write the Report, to its end: the methods beside it.
fn write_report(app: &mut Headless, w: &World) -> String {
    let write = "id:report-write";
    open_step(app, &w.project, GuidedStepId::Report, write);
    app.wait_until("the report's button", Duration::from_secs(60), |screen| {
        screen.enabled(write).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    let methods = |analysis: &GuidedAnalysis| {
        let step = step(analysis, GuidedStepId::Report);
        (step.status == GuidedStatus::Done)
            .then(|| step.facts["methods_file"].as_str().map(str::to_owned))
            .flatten()
    };
    let before = methods(&record(&w.project));
    app.press(write).unwrap();
    wait_record(app, w, "the report", |analysis| {
        methods(analysis).is_some_and(|file| Some(&file) != before.as_ref())
    });
    // The job ends a moment after its record; a request before that is
    // told a run is going.
    wait_for(app, "id:report-open-methods");
    let file = methods(&record(&w.project)).unwrap();
    std::fs::read_to_string(Path::new(&w.project).join(file)).unwrap()
}
