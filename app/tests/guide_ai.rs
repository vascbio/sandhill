//! The AI and the Guide (`docs/design/ai-guide-plan.md`, Juanjose,
//! 2026-12-13, Q1318–Q1330), on nsh's headless driver: a Bulk RNA-seq
//! analysis whose Quality check and Find changed genes ran, with made-up
//! human results, and a Codex stand-in that only uses the test daemon's
//! own tools. It never contacts a provider and signs in to nothing.
//!
//! - The three faults of Q1330: the agent's Explore tools reach the open
//!   window; the stand-in is given the Guide's tools; and a new
//!   conversation's box starts with the Guide chip.
//! - Ask AI on a step, a figure and a warning fills the box and sends
//!   nothing (Q1320); the message then carries one line about the Guide
//!   and none of its tables.
//! - The agent's suggestion is a card on its step; nothing of the
//!   analysis changes before Apply, Apply changes the choices and runs
//!   nothing, and Dismiss only takes the card away (Q1322).
//! - A run request waits in both places, and declining it leaves the
//!   analysis alone. A notebook figure enters the report by the user's click.
//!   This also runs with Claude Code, including its live Plan and Bypass modes.
//!
//! Against a test-owned sandhilld and a temporary home with IRkernel: the
//! Guide opens its steps once the count table is read into the project's
//! R. R's installed libraries are only read, and no step runs. Skips (with
//! a message) unless sandhilld is built, R has IRkernel and jsonlite, and
//! the test Python is there for the stand-in. A file of its own, so its
//! `HOME` is its own process's.

#![cfg(target_os = "macos")]

use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::{
    Call, GuideSuggestion, GuideSuggestionState, GuidedAnalysis, GuidedStatus, GuidedStep,
    GuidedStepId, QuickAgentTool, SessionInfo, SessionRuns,
};
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_peaks::{come_back, go_elsewhere, open_elsewhere};
use support::guide_world::{
    PCA, WARNING, World, claude_world, record, step_index, try_call, world,
};
use support::{recovery, wait_outside};

const WARNING_QUESTION: &str = "Is this a problem for my analysis, and what can I do about it?";

fn texts(app: &Headless) -> String {
    format!("{:?}", app.screen().texts())
}

fn wait_for(app: &mut Headless, selector: &str) {
    app.wait_for_within(selector, Duration::from_secs(90))
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
}

/// Opens step `index` from the step list, once the Guide lets it: until
/// the count table is read into R, the Guide goes back to its own step.
fn open_step(app: &mut Headless, index: usize, shows: &str) {
    let rail = format!("id:guided-step-{index}");
    wait_for(app, &rail);
    for _ in 0..40 {
        app.press(&rail).unwrap();
        if app.wait_for_within(shows, Duration::from_secs(3)).is_ok() {
            return;
        }
    }
    panic!("step {index} never showed {shows}\n{}", texts(app));
}

/// Presses Send once the agent's last turn has ended (while a turn runs
/// the round button is Stop).
fn send(app: &mut Headless) {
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

/// Every message the stand-in was sent, as Codex's input items.
fn messages(path: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn suggestions(socket: &std::path::Path, project: &str) -> Vec<GuideSuggestion> {
    recovery::call(
        socket,
        Call::GuideSuggestions {
            project: project.into(),
        },
    )
}

fn step(analysis: &GuidedAnalysis, id: GuidedStepId) -> &GuidedStep {
    analysis.steps.iter().find(|step| step.id == id).unwrap()
}

/// How many runs the project's R has had: a step that ran adds one.
fn runs(socket: &std::path::Path, project: &str) -> usize {
    let sessions: Vec<SessionInfo> = recovery::call(socket, Call::ListSessions);
    sessions
        .iter()
        .filter(|s| s.project.as_deref() == Some(project))
        .map(|s| {
            recovery::call::<SessionRuns>(
                socket,
                Call::SessionRuns {
                    session: s.id.clone(),
                    limit: Some(500),
                },
            )
            .runs
            .len()
        })
        .sum()
}

#[test]
fn the_ai_sees_the_guide() {
    let Some(mut w) = world(true) else { return };
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    wait_for(&mut app, "id:agents-pane");
    let analysis = record(&w.project);
    let quality = step_index(&analysis, GuidedStepId::Quality);
    let changed = step_index(&analysis, GuidedStepId::Changed);
    open_step(&mut app, quality, &format!("text:{WARNING}"));

    // Q1330, the first fault: the agent's Explore tools reach this window.
    // From the move to nsh until 2026-12-13 the window never said it held
    // the session, and the daemon answered "Open this session in Explore
    // a Table first."
    let state = try_call(
        &w.socket,
        Call::QuickAgent {
            project: w.project.clone(),
            tool: QuickAgentTool::State,
            params: json!({}),
        },
    )
    .expect("quick_state reaches the open window");
    assert!(state["card"]["factors"]["value"].is_array(), "{state}");
    // The daemon knows the step the Guide shows.
    let guide = try_call(
        &w.socket,
        Call::GuideAgent {
            project: w.project.clone(),
            tool: sandhill_proto::GuideAgentTool::State,
            params: json!({}),
            agent: None,
            conversation: None,
        },
    )
    .unwrap();
    assert_eq!(guide["open_step"], "quality", "{guide}");

    // Q1330, the third: a new conversation's box starts with the Guide
    // chip for the open step (Q1318; it started with nothing, though the
    // rule said the analysis's tables), and the notice says what an agent
    // reads of the analysis (Q1319).
    wait_for(
        &mut app,
        "id:agent-guide-chip >> text:Guide · Quality check",
    );
    wait_for(
        &mut app,
        "text:Your messages, and what the AI reads of this analysis (its choices, results, tables and figures), are sent to OpenAI (Codex). Sample and group names are part of it.",
    );
    // With project notes, the notice names them too (Juanjose, 2026-12-17,
    // Q1439; `docs/design/rho-ideas-plan.md`): a section added as Add to
    // Notes adds it, and the window told.
    try_call(
        &w.socket,
        Call::NotesAdd {
            project: w.project.clone(),
            key: "guide-ai/notes".into(),
            section: sandhill_proto::NotesSection {
                title: "Beside the Guide".into(),
                found: vec!["A section added by the test, as Add to Notes adds one".into()],
                ..Default::default()
            },
            agent: Some("Codex".into()),
            conversation: None,
        },
    )
    .unwrap();
    wait_for(
        &mut app,
        "text:Your messages, what the AI reads of this analysis (its choices, results, tables and figures), and the project notes are sent to OpenAI (Codex). Sample and group names are part of it.",
    );
    // The chip alone sends nothing: Send waits for words.
    assert!(!app.screen().enabled("id:agent-send").unwrap());

    // Q1344: the current step has a results row and, only while the step
    // has a warning, a separate warning row. Pressing it restores the
    // Guide chip even if the user took it off the draft.
    let warning_row = "id:agent-starter >> text:Explain the warning in";
    wait_for(&mut app, warning_row);
    app.press("id:agent-guide-chip-off").unwrap();
    app.press(warning_row).unwrap();
    wait_for(&mut app, "text:Explain the warning in Quality check.");
    wait_for(
        &mut app,
        "id:agent-guide-chip >> text:Guide · Quality check",
    );
    assert!(app.screen().matches("id:agent-start").unwrap());
    assert!(messages(&w.messages).is_empty());

    open_step(
        &mut app,
        changed,
        "id:agent-starter >> text:Guide · Find changed genes",
    );
    assert!(!app.screen().matches(warning_row).unwrap());
    app.press("id:agent-starter >> text:Guide · Find changed genes")
        .unwrap();
    wait_for(&mut app, "text:Explain the results of Find changed genes.");
    wait_for(
        &mut app,
        "id:agent-guide-chip >> text:Guide · Find changed genes",
    );
    assert!(messages(&w.messages).is_empty());
    open_step(&mut app, quality, &format!("text:{WARNING}"));

    // Ask AI: at the end of the step's title line, beside the figure's
    // name and at the end of the warning.
    for entry in [
        "id:guide-ask-step".to_string(),
        format!("id:guide-ask-figure-{PCA}"),
        "id:guide-ask-check-0".to_string(),
    ] {
        wait_for(&mut app, &entry);
    }
    // On the figure: the chip names it, and the question waits in the box.
    app.press(&format!("id:guide-ask-figure-{PCA}")).unwrap();
    wait_for(&mut app, "id:agent-guide-chip >> text:Quality check · PCA");
    wait_for(&mut app, "text:What does this figure show for my samples?");
    // On the warning: the same chip says the warning instead.
    app.press("id:guide-ask-check-0").unwrap();
    wait_for(
        &mut app,
        "id:agent-guide-chip >> text:Quality check · warning",
    );
    wait_for(&mut app, &format!("text:{WARNING_QUESTION}"));
    // Nothing was sent by either press (Q1320): no conversation began.
    assert!(app.screen().matches("id:agent-start").unwrap());
    assert!(messages(&w.messages).is_empty());
    assert!(suggestions(&w.socket, &w.project).is_empty());

    // He sends it. The stand-in reads the step with guide_state and
    // suggests a change to Find changed genes.
    let record_before = record(&w.project);
    send(&mut app);
    wait_for(
        &mut app,
        "text:/Quality check is done, with a warning\\. .* Its warning: R1881_2 is more like the Vehicle samples/",
    );
    wait_for(&mut app, "text:/I put a suggestion in the Guide/");
    let sent = messages(&w.messages);
    assert_eq!(sent.len(), 1);
    let message = sent[0].to_string();
    assert!(message.contains(WARNING_QUESTION), "{message}");
    assert!(
        message.contains(
            "Sandhill: the user is asking about the Guide: this check of the step Quality check (done, with a warning) of the Bulk RNA-seq analysis LNCaP R1881"
        ),
        "{message}"
    );
    assert!(message.contains(WARNING), "{message}");
    // One line about the Guide: none of the count table goes with it.
    assert!(!message.contains("ENSG"), "{message}");
    assert!(message.len() < 1500, "{}", message.len());
    // The story says the steps in plain words, with Show in Guide.
    wait_for(&mut app, "id:agent-work >> text:/^Worked for /");
    // The steps fold once the turn has ended: open them if they have.
    if app
        .wait_for_within("text:Read the Guide: Quality check", Duration::from_secs(2))
        .is_err()
    {
        app.press("id:agent-work").unwrap();
    }
    wait_for(&mut app, "text:Read the Guide: Quality check");
    wait_for(&mut app, "text:Suggested a change to Find changed genes");
    // The suggestion waits; nothing of the analysis changed.
    let waiting = suggestions(&w.socket, &w.project);
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].state, GuideSuggestionState::Waiting);
    assert_eq!(waiting[0].agent, "Codex");
    assert_eq!(record(&w.project), record_before);
    // The step list says so on its step; the Guide didn't move.
    wait_for(
        &mut app,
        &format!("id:guided-step-{changed} >> id:guide-suggestions-waiting >> text:1 suggestion"),
    );
    assert!(app.screen().shows(WARNING));
    // The next message's chip follows the open step again.
    wait_for(
        &mut app,
        "id:agent-guide-chip >> text:Guide · Quality check",
    );

    // Show in Guide opens the step, with the card at its top: who, what
    // and why, each change in the Guide's words from what the step ran
    // with, and what Apply will cost.
    app.press("id:agent-show-in-guide").unwrap();
    let card = format!("id:guide-suggestion-{}", waiting[0].id);
    wait_for(&mut app, &card);
    for words in [
        "Codex suggests",
        "Compare the groups within each day",
        "Batch handling",
        "None",
        "Batch in the model",
        "Which factor identifies the batches?",
        "not set",
        "day",
        "This step has run. Apply changes its choices; it will then be out of date. Nothing runs until you press Run Again.",
    ] {
        wait_for(&mut app, &format!("{card} >> text:{words}"));
    }
    wait_for(
        &mut app,
        "id:agent-guide-chip >> text:Guide · Find changed genes",
    );
    assert_eq!(record(&w.project), record_before);

    // Apply: the choices change as under Change…, which shows them; the
    // step is out of date, and nothing ran (Q1322).
    let ran_before = runs(&w.socket, &w.project);
    app.press(&format!("id:guide-suggestion-apply-{}", waiting[0].id))
        .unwrap();
    app.wait_for_gone(&card, Duration::from_secs(60)).unwrap();
    wait_for(&mut app, "text:Which factor identifies the batches?");
    wait_for(
        &mut app,
        &format!("id:guided-step-{changed} >> text:Out of date: run it again"),
    );
    wait_outside(
        &mut app,
        "Apply to be recorded",
        Duration::from_secs(60),
        || {
            suggestions(&w.socket, &w.project).iter().any(|suggestion| {
                suggestion.id == waiting[0].id && suggestion.state == GuideSuggestionState::Applied
            }) && step(&record(&w.project), GuidedStepId::Changed).status == GuidedStatus::OutOfDate
        },
    );
    let after = record(&w.project);
    let was = step(&record_before, GuidedStepId::Changed);
    let now = step(&after, GuidedStepId::Changed);
    // What it ran with, its files and its figures are as they were: the
    // record changes them only when the step runs.
    assert_eq!(now.requests, was.requests);
    assert_eq!(now.outputs, was.outputs);
    assert_eq!(now.figures, was.figures);
    assert_eq!(runs(&w.socket, &w.project), ran_before, "Apply ran nothing");
    app.wait_for_gone("id:guide-suggestions-waiting", Duration::from_secs(60))
        .unwrap();

    // Another suggestion, dismissed: the card goes and nothing changes.
    app.type_text("id:agent-composer", "Guide: suggest edgeR")
        .unwrap();
    send(&mut app);
    wait_outside(
        &mut app,
        "the second suggestion",
        Duration::from_secs(90),
        || suggestions(&w.socket, &w.project).len() == 2,
    );
    let second = suggestions(&w.socket, &w.project)[0].clone();
    let card = format!("id:guide-suggestion-{}", second.id);
    wait_for(&mut app, &format!("{card} >> text:edgeR"));
    // The step is out of date now: the card says what Apply does to a
    // step that isn't finished.
    wait_for(
        &mut app,
        &format!(
            "{card} >> text:Apply changes this step's choices. Nothing runs until you run the step."
        ),
    );
    let before_dismiss = record(&w.project);
    app.press(&format!("id:guide-suggestion-dismiss-{}", second.id))
        .unwrap();
    app.wait_for_gone(&card, Duration::from_secs(60)).unwrap();
    wait_outside(
        &mut app,
        "Dismiss to be recorded",
        Duration::from_secs(60),
        || suggestions(&w.socket, &w.project)[0].state == GuideSuggestionState::Dismissed,
    );
    assert_eq!(record(&w.project), before_dismiss);

    // What a step doesn't offer never becomes a card: the agent is told why.
    app.type_text("id:agent-composer", "Guide: suggest code")
        .unwrap();
    send(&mut app);
    wait_for(
        &mut app,
        "text:/The Guide refused that: .*only method or batch/",
    );
    assert_eq!(suggestions(&w.socket, &w.project).len(), 2);

    // The chip's ×: the next message goes without a word about the Guide.
    app.press("id:agent-guide-chip-off").unwrap();
    app.wait_for_gone("id:agent-guide-chip", Duration::from_secs(30))
        .unwrap();
    app.type_text("id:agent-composer", "Thanks").unwrap();
    send(&mut app);
    wait_outside(
        &mut app,
        "the last message",
        Duration::from_secs(90),
        || messages(&w.messages).len() == 4,
    );
    let last = messages(&w.messages)[3].to_string();
    assert!(
        last.contains("Thanks") && !last.contains("the Guide"),
        "{last}"
    );
    // And it is back for the message after that.
    wait_for(
        &mut app,
        "id:agent-guide-chip >> text:Guide · Find changed genes",
    );

    // With the right column hidden (Continue Without AI, the title bar's
    // button, ⌘I) the Guide shows no Ask AI, and shows it again with the
    // column (Q1321).
    app.press("id:toggle-right").unwrap();
    app.wait_for_gone("id:guide-ask-step", Duration::from_secs(30))
        .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    app.press("id:toggle-right").unwrap();
    wait_for(&mut app, "id:guide-ask-step");

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
    // Opening a headless app points SANDHILL_DAEMON at that world's
    // temporary launcher. Prepare both worlds before opening either.
    let codex = world(true).expect("the Codex Guide test world");
    let claude = claude_world().expect("the Claude Code Guide test world");
    run_card_and_notebook(codex, "Codex");
    run_card_and_notebook(claude, "Claude Code");
}

fn run_card_and_notebook(mut w: World, agent: &str) {
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    wait_for(&mut app, "id:agent-composer");
    let before = record(&w.project);
    open_step(
        &mut app,
        step_index(&before, GuidedStepId::Quality),
        &format!("text:{WARNING}"),
    );
    app.wait_until(
        "the Guide to finish loading its counts",
        Duration::from_secs(90),
        |screen| screen.enabled("id:guided-run").unwrap_or(false),
    )
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    let session_runs = runs(&w.socket, &w.project);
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
        app.type_text("id:agent-composer", "Ask to run Quality check in Plan mode")
            .unwrap();
        send(&mut app);
        wait_for(&mut app, "text:/Switch modes to ask to run a step/");
        assert!(
            app.screen()
                .accessibility(Some("id:guide-run-card"))
                .unwrap()
                .is_none()
        );
        assert_eq!(record(&w.project), before);
    }
    app.type_text("id:agent-composer", "Ask to run Quality check")
        .unwrap();
    send(&mut app);
    wait_for(&mut app, "id:agents-pane >> id:guide-run-card");
    wait_for(
        &mut app,
        &format!("text:{agent} wants to run Quality check"),
    );
    wait_for(&mut app, "id:guide-run-yes");
    assert_eq!(record(&w.project), before);
    assert_eq!(runs(&w.socket, &w.project), session_runs);
    app.press("id:agents-pane >> id:guide-run-no").unwrap();
    app.wait_for_gone("id:guide-run-card", Duration::from_secs(15))
        .unwrap();
    wait_for(&mut app, "text:/declined/");
    assert_eq!(record(&w.project), before);
    assert_eq!(runs(&w.socket, &w.project), session_runs);

    if agent == "Claude Code" {
        app.type_text("id:agent-composer", "Bypass and ask to run Quality check")
            .unwrap();
        send(&mut app);
        wait_for(&mut app, "id:agents-pane >> id:guide-run-card");
        assert_eq!(record(&w.project), before);
        assert_eq!(runs(&w.socket, &w.project), session_runs);
        app.press("id:agents-pane >> id:guide-run-no").unwrap();
        app.wait_for_gone("id:guide-run-card", Duration::from_secs(15))
            .unwrap();
    }

    app.type_text("id:agent-composer", "Make a Guide notebook")
        .unwrap();
    send(&mut app);
    wait_for(&mut app, "id:quarto-page");
    wait_for(&mut app, "id:guide-notebook-source");
    let notebook =
        std::fs::read_to_string(std::path::Path::new(&w.project).join("notebooks/comparison.qmd"))
            .unwrap();
    assert!(notebook.contains("SHA-256"));
    assert!(notebook.contains("results/counts_deseq2_R1881_vs_Vehicle.csv"));
    assert_eq!(record(&w.project), before);
    wait_for(&mut app, "id:agent-code-target >> text:Code File");
    app.press("id:run-line-from-the-guide >> id:chunk-run")
        .unwrap();
    wait_for(&mut app, "id:run-line-from-the-guide >> text:/Output/");
    wait_for(&mut app, "id:run-line-from-the-guide >> id:chunk-run");
    app.type_text("id:agent-composer", "Draw the notebook figure")
        .unwrap();
    send(&mut app);
    wait_for(&mut app, "id:guide-report-add");
    app.press("id:guide-report-add").unwrap();
    app.type_text("id:guide-report-caption", "Mean counts and fold changes")
        .unwrap();
    assert!(app.screen().enabled("id:guide-report-add-confirm").unwrap());
    app.press("id:guide-report-add-confirm").unwrap();
    app.wait_until(
        "the report figure result",
        Duration::from_secs(12),
        |screen| {
            screen.texts().iter().any(|text| {
                text.contains("Figure added to the report")
                    || text.contains("Could not add the figure")
            })
        },
    )
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    let figures = try_call(
        &w.socket,
        Call::GuideReportFigures {
            project: w.project.clone(),
        },
    )
    .unwrap();
    assert_eq!(
        figures[0]["caption"],
        "Mean counts and fold changes",
        "{}",
        texts(&app)
    );
    assert_eq!(figures.as_array().unwrap().len(), 1);

    if agent == "Claude Code" {
        app.wait_for_gone("text:Figure added to the report", Duration::from_secs(15))
            .unwrap();
        app.press("id:guide-tab").unwrap();
        open_elsewhere(&mut app, &w);
        open_step(
            &mut app,
            step_index(&before, GuidedStepId::Quality),
            &format!("text:{WARNING}"),
        );
        app.type_text("id:agent-composer", "Ask to run Quality check")
            .unwrap();
        send(&mut app);
        wait_for(&mut app, "id:agents-pane >> id:guide-run-card");
        wait_for(&mut app, "id:guide >> id:guide-run-card");
        // Press the Guide's copy. The conversation's copy must close too.
        let ran = |w: &World| {
            step(&record(&w.project), GuidedStepId::Quality)
                .history
                .len()
        };
        let runs = ran(&w);
        app.press("id:guide >> id:guide-run-yes").unwrap();
        app.wait_for_gone("id:guide-run-card", Duration::from_secs(15))
            .unwrap();
        // The run ends with another project in front.
        go_elsewhere(&mut app);
        wait_outside(&mut app, "the run", Duration::from_secs(120), || {
            ran(&w) == runs + 1
        });
        come_back(&mut app, &w);
        wait_for(&mut app, "text:/Run for Claude Code, approved by you/");
        wait_for(&mut app, "text:/completed/");
        let after = record(&w.project);
        let quality = step(&after, GuidedStepId::Quality);
        let history = quality.history.last().unwrap();
        assert_eq!(history.author.as_ref().unwrap().agent, "Claude Code");
        assert!(history.elapsed_ms.is_some());
        let report: sandhill_proto::GuidedReportWritten = recovery::call(
            &w.socket,
            Call::GuidedReport {
                project: w.project.clone(),
                render: false,
            },
        );
        let report =
            std::fs::read_to_string(std::path::Path::new(&w.project).join(report.file)).unwrap();
        assert!(report.contains("Quality check by Claude Code"));
        assert!(report.contains("with the analyst’s approval"));
        assert!(report.contains("Mean counts and fold changes"));
    }

    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
