//! The AI works the Bulk ATAC-seq Guide (`docs/design/ai-guide-plan.md`,
//! “Bulk ATAC-seq”, Juanjose, 2026-12-22), on nsh's headless driver with
//! the Claude Code and Codex stand-ins, which only use the test daemon's
//! own tools, sign in to nothing and contact no provider.
//!
//! - A step the Guide's footer would not run is refused, and so is the
//!   server's Start; neither shows a card.
//! - The Run card names the steps as this Guide does, and says Motifs'
//!   download; Don't Run leaves the analysis as it was.
//! - Quality check run for the agent in real R leaves the same files,
//!   record and `steps.R` as the run by hand before it, plus its line in
//!   History and its note in `steps.R`. The report names the AI only then.
//! - Suggested cores wait on Find the peaks until its Start, Apply starts
//!   nothing, and once it has run none are taken.
//! - A notebook loads the region counts, and its figure is listed in the
//!   Report step.
//!
//! Needs what `guide_ai.rs` needs, and skips with a message as it does.

#![cfg(target_os = "macos")]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{
    Call, GuideSuggestionState, GuidedAnalysis, GuidedStatus, GuidedStep, GuidedStepId,
};
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_world::{World, atac_world, record, step_index, try_call};
use support::recovery;

const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aPgAAAABJRU5ErkJggg==";

fn texts(app: &Headless) -> String {
    format!("{:?}", app.screen().texts())
}

fn wait_for(app: &mut Headless, selector: &str) {
    app.wait_for_within(selector, Duration::from_secs(90))
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
}

fn step(analysis: &GuidedAnalysis, id: GuidedStepId) -> &GuidedStep {
    analysis.steps.iter().find(|step| step.id == id).unwrap()
}

fn open_step(app: &mut Headless, project: &str, id: GuidedStepId, shows: &str) {
    let rail = format!("id:guided-step-{}", step_index(&record(project), id));
    wait_for(app, &rail);
    for _ in 0..40 {
        app.press(&rail).unwrap();
        if app.wait_for_within(shows, Duration::from_secs(3)).is_ok() {
            return;
        }
    }
    panic!("{id:?} never showed {shows}\n{}", texts(app));
}

/// Has the stand-in call one of its Guide tools, once its last turn ended.
fn call(app: &mut Headless, tool: &str, arguments: &Value) {
    // A finished step's notice lies over Send for a moment.
    app.wait_for_gone("text:/ finished in /", Duration::from_secs(30))
        .unwrap();
    app.type_text(
        "id:agent-composer",
        &format!("Guide tool {tool} {arguments}"),
    )
    .unwrap();
    app.wait_until("the agent's turn to end", Duration::from_secs(90), |s| {
        s.accessibility(Some("id:agent-send"))
            .ok()
            .flatten()
            .and_then(|button| button.label)
            .as_deref()
            == Some("Send")
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    app.press("id:agent-send").unwrap();
}

/// Waits on the record, which the window saves after it draws.
fn wait_record(app: &mut Headless, w: &World, what: &str, done: impl Fn(&GuidedAnalysis) -> bool) {
    for _ in 0..600 {
        if done(&record(&w.project)) {
            return;
        }
        app.wait(Duration::from_millis(200)).unwrap();
    }
    panic!("{what}\n{}", texts(app));
}

/// The files the steps save, by their path in the project.
fn saved(project: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![project.join("results")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(project).unwrap().to_string_lossy();
                files.insert(name.into_owned(), std::fs::read(&path).unwrap());
            }
        }
    }
    files
}

fn report(w: &World) -> String {
    let written: sandhill_proto::GuidedReportWritten = recovery::call(
        &w.socket,
        Call::GuidedReport {
            project: w.project.clone(),
            render: false,
        },
    );
    std::fs::read_to_string(Path::new(&w.project).join(written.file)).unwrap()
}

#[test]
fn the_ai_works_the_atac_guide() {
    // Each world puts its own stand-in first on this process's PATH as it
    // opens, so both are made before either opens.
    let (Some(codex), Some(claude)) = (atac_world("codex"), atac_world("claude")) else {
        return;
    };
    works(codex, "Codex");
    works(claude, "Claude Code");
}

fn works(mut w: World, agent: &str) {
    let folder = Path::new(&w.project).to_path_buf();
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    wait_for(&mut app, "id:agent-composer");
    open_step(&mut app, &w.project, GuidedStepId::Quality, "id:guided-run");
    app.wait_until(
        "the Guide to finish loading its counts",
        Duration::from_secs(90),
        |screen| screen.enabled("id:guided-run").unwrap_or(false),
    )
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));

    if agent == "Claude Code" {
        app.press("id:agent-model").unwrap();
        wait_for(&mut app, "id:model-picker-tab-claude");
        app.press("id:model-picker-tab-claude").unwrap();
        let model = "id:agent-model-option >> text:Sonnet 5.5";
        wait_for(&mut app, model);
        app.press(model).unwrap();
        wait_for(&mut app, "id:agent-model >> text:Sonnet 5.5");
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:model-picker", Duration::from_secs(15))
            .unwrap();
        wait_for(&mut app, "text:/are sent to Anthropic/");
    }

    // Refused as the footer would, with no card and nothing changed.
    let before = record(&w.project);
    for (arguments, said) in [
        (json!({"step": "changed"}), "text:/Run Nearby genes first/"),
        (
            json!({"step": "motifs"}),
            "text:/Find changed regions first/",
        ),
        (
            json!({"step": "find-peaks"}),
            "text:/Start on a server stays with the analyst/",
        ),
    ] {
        call(&mut app, "guide_run", &arguments);
        wait_for(&mut app, said);
        assert!(
            app.screen()
                .accessibility(Some("id:guide-run-card"))
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(record(&w.project), before);

    // The card says every step it would run, as this Guide names them, and
    // the download Run allows.
    call(
        &mut app,
        "guide_run",
        &json!({"step": "nearby-genes", "then": ["changed", "motifs"]}),
    );
    wait_for(
        &mut app,
        &format!("id:agents-pane >> text:{agent} wants to run Nearby genes"),
    );
    wait_for(
        &mut app,
        "id:agents-pane >> text:Then runs Find changed regions, Motifs.",
    );
    wait_for(&mut app, "id:agents-pane >> text:/JASPAR 2024’s motifs/");
    // The card is as wide as the message box under it, Run inside both.
    let right = |selector: &str| {
        let at = app.screen().layout(selector).unwrap().unwrap().bounds;
        at.origin.x.0 + at.size.width.0
    };
    let edge = right("id:agent-box-tray");
    let card = right("id:agents-pane >> id:guide-run-card");
    assert!((card - edge).abs() < 1.0, "card {card}, message box {edge}");
    assert!(right("id:agents-pane >> id:guide-run-yes") < edge);
    app.press("id:agents-pane >> id:guide-run-no").unwrap();
    app.wait_for_gone("id:guide-run-card", Duration::from_secs(15))
        .unwrap();
    assert_eq!(record(&w.project), before);

    // By hand first, then for the agent.
    app.press("id:guided-run").unwrap();
    wait_record(&mut app, &w, "Quality check by hand", |analysis| {
        step(analysis, GuidedStepId::Quality).history.len() == 1
    });
    let steps_file = folder.join("steps.R");
    let by_hand = (
        record(&w.project),
        saved(&folder),
        std::fs::read_to_string(&steps_file).unwrap(),
    );
    assert!(!report(&w).contains("AI assistance contributed"));
    call(&mut app, "guide_run", &json!({"step": "quality"}));
    wait_for(&mut app, "id:agents-pane >> id:guide-run-card");
    wait_for(&mut app, "id:guide >> id:guide-run-card");
    app.wait_until("Run to be ready", Duration::from_secs(30), |screen| {
        screen
            .enabled("id:guide >> id:guide-run-yes")
            .unwrap_or(false)
    })
    .unwrap();
    let waiting = record(&w.project);
    assert_eq!(step(&waiting, GuidedStepId::Quality).history.len(), 1);
    app.press("id:guide >> id:guide-run-yes").unwrap();
    app.wait_for_gone("id:guide-run-card", Duration::from_secs(15))
        .unwrap();
    wait_for(
        &mut app,
        &format!("text:/Run for {agent}, approved by you/"),
    );
    wait_record(&mut app, &w, "Quality check for the agent", |analysis| {
        step(analysis, GuidedStepId::Quality).history.len() == 2
    });
    let mut after = record(&w.project);
    let quality = after
        .steps
        .iter_mut()
        .find(|step| step.id == GuidedStepId::Quality)
        .unwrap();
    let entry = quality.history.pop().unwrap();
    assert_eq!(entry.author.unwrap().agent, agent);
    assert!(entry.elapsed_ms.is_some());
    // Everything else is the run by hand's, but how long it took.
    quality.last_run_ms = step(&by_hand.0, GuidedStepId::Quality).last_run_ms;
    after.report_file.clone_from(&by_hand.0.report_file);
    after.report_sha256.clone_from(&by_hand.0.report_sha256);
    assert_eq!(after, by_hand.0);
    assert_eq!(saved(&folder), by_hand.1);
    let script = std::fs::read_to_string(&steps_file).unwrap();
    let (notes, again): (Vec<&str>, Vec<&str>) = script
        .strip_prefix(&by_hand.2)
        .expect("steps.R only grows")
        .lines()
        .partition(|line| line.starts_with("# "));
    let [note] = notes.as_slice() else {
        panic!("one note: {notes:?}");
    };
    assert!(
        note.contains(&format!("choices proposed by {agent}"))
            && note.ends_with("approved in Sandhill"),
        "{note}"
    );
    assert!(by_hand.2.ends_with(&format!("{}\n", again.join("\n"))));
    let written = report(&w);
    assert!(written.contains(&format!("Quality check by {agent}")));
    assert!(written.contains("with the analyst’s approval"));

    // The peaks are found, so there is no Start left to choose cores for.
    call(&mut app, "guide_suggest", &more_cores());
    wait_for(&mut app, "text:/Find the peaks has run already/");

    // A notebook on the region counts, and its figure in the Report step.
    call(
        &mut app,
        "guide_notebook",
        &json!({"name": "regions", "files": [sandhill_proto::ATAC_COUNTS]}),
    );
    wait_for(&mut app, "id:guide-notebook-source");
    let source = std::fs::read_to_string(folder.join("notebooks/regions.qmd")).unwrap();
    assert!(source.contains("# Find the peaks ·"), "{source}");
    assert!(source.contains("read.delim"), "{source}");
    try_call(
        &w.socket,
        Call::GuideReportAdd {
            project: w.project.clone(),
            notebook: "notebooks/regions.qmd".into(),
            caption: "Counts in each region".into(),
            code: "hist(guide_results[[1]][[2]])".into(),
            png: PNG.into(),
        },
    )
    .unwrap();
    app.press("id:guide-tab").unwrap();
    open_step(
        &mut app,
        &w.project,
        GuidedStepId::Report,
        "id:guide-report-figures >> text:Counts in each region",
    );
    assert!(report(&w).contains("Counts in each region"));

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

fn more_cores() -> Value {
    json!({"step": "find-peaks", "title": "Use more cores",
           "reason": "The server is free.", "changes": {"cores": 24}})
}

/// Before the server's Start, suggested cores are a card on Find the
/// peaks, and Apply starts nothing.
#[test]
fn suggested_cores_wait_for_the_analysts_start() {
    let Some(mut w) = atac_world("codex") else {
        return;
    };
    let mut planned = record(&w.project);
    planned.inputs.clear();
    planned.reads.as_mut().unwrap().counts = None;
    for step in &mut planned.steps {
        if step.id != GuidedStepId::Reads {
            step.status = GuidedStatus::NotRun;
            step.outputs.clear();
        }
    }
    let _: Value = recovery::call(
        &w.socket,
        Call::GuidedSave {
            project: w.project.clone(),
            analysis: Box::new(planned),
        },
    );
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    wait_for(&mut app, "id:agent-composer");
    call(&mut app, "guide_suggest", &more_cores());
    wait_for(&mut app, "text:/The suggestion is a card in the Guide/");
    open_step(
        &mut app,
        &w.project,
        GuidedStepId::FindPeaks,
        "id:guide >> text:Use more cores",
    );
    let peaks = step(&record(&w.project), GuidedStepId::FindPeaks).clone();
    // The page first reads what the pipeline needs here.
    app.wait_until("Apply to be on", Duration::from_secs(90), |s| {
        s.enabled("id:guide-suggestion-apply-s1").unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    app.press("id:guide-suggestion-apply-s1").unwrap();
    app.wait_for_gone("text:Use more cores", Duration::from_secs(15))
        .unwrap();
    let mut decided = None;
    for _ in 0..100 {
        let kept: Vec<sandhill_proto::GuideSuggestion> = recovery::call(
            &w.socket,
            Call::GuideSuggestions {
                project: w.project.clone(),
            },
        );
        decided = kept.first().map(|suggestion| suggestion.state);
        if decided == Some(GuideSuggestionState::Applied) {
            break;
        }
        app.wait(Duration::from_millis(100)).unwrap();
    }
    assert_eq!(decided, Some(GuideSuggestionState::Applied));
    assert_eq!(step(&record(&w.project), GuidedStepId::FindPeaks), &peaks);

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
