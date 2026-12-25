//! An agent that stops waiting for its Guide run still hears what came of
//! it (`docs/decisions/agents.md`, Juanjose, 2026-12-13 and 2026-12-22): with
//! the next message to its own conversation, once, with who answered, also
//! after another project was in front, when several results wait, and when
//! the agent quit meanwhile. Declined, stopped, finished, and declined
//! after the analysis was closed; Immunofluorescence's jobs too. On nsh's headless driver with the
//! Claude Code and Codex stand-ins (their `give-up` file) and real R.
//!
//! Needs what `guide_ai.rs` and `guide_ai_bench.rs` need, and skips with a
//! message as they do.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::time::Duration;

use nsh_testing::Headless;
use sandhill_proto::GuidedStepId;
use serde_json::{Value, json};

#[path = "../../crates/daemon/tests/common/mod.rs"]
mod common;
mod support;

use support::guide_bench::{alone, cells_world, qpcr_world};
use support::guide_held::told;
use support::guide_peaks::{
    come_back, go_elsewhere, open_elsewhere, open_step, pick_claude, step, texts, wait_for,
    wait_record,
};
use support::guide_world::{World, claude_world, record};
use support::recovery::{self, signal_r};

const CARD: &str = "id:guide >> id:guide-run-card";
const RUN: &str = "id:guide >> id:guide-run-yes";

fn open(w: &World, shows: (GuidedStepId, &str)) -> Headless {
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, "id:guide-header");
    wait_for(&mut app, "id:agent-composer");
    open_step(&mut app, &w.project, shows.0, shows.1);
    app
}

fn until(app: &mut Headless, what: &str, done: impl Fn() -> bool) {
    for _ in 0..450 {
        if done() {
            return;
        }
        app.wait(Duration::from_millis(200)).unwrap();
    }
    panic!("{what}\n{}", texts(app));
}

/// Sends `text` in the conversation shown, once its last turn has ended.
fn send(app: &mut Headless, text: &str) {
    app.wait_for_gone("text:/ finished in /", Duration::from_secs(30))
        .unwrap();
    app.type_text("id:agent-composer", text).unwrap();
    app.wait_until("Send", Duration::from_secs(90), |screen| {
        let button = screen.accessibility(Some("id:agent-send")).ok().flatten();
        button.and_then(|b| b.label).as_deref() == Some("Send")
            && screen.enabled("id:agent-send").unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    app.press("id:agent-send").unwrap();
}

/// Everything the agent was given with each message, oldest first.
fn heard(log: &Path) -> Vec<String> {
    fn words(value: &Value, into: &mut String) {
        match value {
            Value::String(text) => {
                into.push_str(text);
                into.push('\n');
            }
            Value::Array(values) => values.iter().for_each(|v| words(v, into)),
            Value::Object(values) => values.values().for_each(|v| words(v, into)),
            _ => {}
        }
    }
    let log = std::fs::read_to_string(log).unwrap_or_default();
    log.lines()
        .map(|line| {
            let mut text = String::new();
            words(&serde_json::from_str(line).unwrap(), &mut text);
            text
        })
        .collect()
}

/// `text` sent, and what the agent was given with it.
fn hears(app: &mut Headless, log: &Path, text: &str) -> String {
    let before = heard(log).len();
    send(app, text);
    until(app, "the message to arrive", || heard(log).len() > before);
    let message = heard(log).pop().unwrap();
    assert!(message.contains(text), "{message}");
    message
}

/// The agent stops waiting, as `how` says.
fn gives_up(app: &mut Headless, w: &World, how: &str) {
    let file = w.messages.with_file_name("give-up");
    std::fs::write(file.with_extension("new"), how).unwrap();
    std::fs::rename(file.with_extension("new"), &file).unwrap();
    until(app, "the agent to stop waiting", || !file.exists());
    if how != "silent" {
        // Its line to Sandhill closes a moment later, and its card says so.
        wait_for(app, "id:guide >> text:/ asked .* ago\\. It hears/");
    }
}

fn press_run(app: &mut Headless) {
    app.wait_until("Run to be ready", Duration::from_secs(120), |screen| {
        screen.enabled(RUN).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(app)));
    app.press(RUN).unwrap();
}

/// Two runs asked for in one turn. The agent stops waiting for the first,
/// which the analyst declines, and then for the second (`how`), which `run`
/// approves. Another conversation hears nothing of it; this one hears both,
/// oldest first, and only once.
fn both_arrive_once(
    app: &mut Headless,
    w: &World,
    log: &Path,
    step: GuidedStepId,
    how: [&str; 2],
    run: impl FnOnce(&mut Headless),
    came: &str,
) {
    let ask = format!("guide_run {}", json!({"step": step}));
    send(app, &format!("Guide tool {ask} | {ask}"));
    wait_for(app, CARD);
    gives_up(app, w, how[0]);
    app.press("id:guide >> id:guide-run-no").unwrap();
    app.wait_for_gone(CARD, Duration::from_secs(15)).unwrap();
    std::fs::write(w.messages.with_file_name("go-on"), "").unwrap();
    wait_for(app, CARD);
    gives_up(app, w, how[1]);
    wait_for(app, "id:agents-pane >> text:I stopped waiting.");
    run(app);

    app.press("id:agent-new").unwrap();
    app.wait_for_gone("text:I stopped waiting.", Duration::from_secs(30))
        .unwrap();
    let other = hears(app, log, "Another conversation");
    assert!(!other.contains("the analyst\""), "{other}");
    // The new conversation is shown once it has begun, which closes the list.
    wait_for(
        app,
        "id:agents-pane >> text:/^(Ready|Local agent reply)\\.$/",
    );

    app.press("id:agent-history").unwrap();
    let item = "id:agent-history-item >> text:/Guide tool guide_run/";
    wait_for(app, item);
    app.press(item).unwrap();
    wait_for(app, "id:agents-pane >> text:I stopped waiting.");
    let told = hears(app, log, "What came of it?");
    let at = |words: &str| {
        assert_eq!(told.matches(words).count(), 1, "{words} in {told}");
        told.find(words).unwrap()
    };
    let declined = at("\"declined_by\":\"the analyst\"");
    assert!(declined < at("\"approved_by\":\"the analyst\""), "{told}");
    assert!(declined < at(came), "{told}");
    at("\"status\":\"declined\"");
    let again = hears(app, log, "And now?");
    assert!(!again.contains("the analyst\""), "{again}");
}

/// Claude Code tells its server that it gives up, then quits: the next
/// message starts it again. The run approved is stopped by the analyst.
#[test]
fn claude_hears_what_came_of_its_runs_with_the_next_message() {
    let _alone = alone();
    let Some(mut w) = claude_world() else {
        return;
    };
    let quality = GuidedStepId::Quality;
    let log = w.messages.with_file_name("claude-guide-messages.jsonl");
    let mut app = open(&w, (quality, "id:guided-run"));
    pick_claude(&mut app);
    let root = w.dir.path().to_path_buf();
    both_arrive_once(
        &mut app,
        &w,
        &log,
        quality,
        ["cancel", "quit"],
        |app| {
            app.wait_until("Run to be ready", Duration::from_secs(120), |screen| {
                screen.enabled(RUN).unwrap_or(false)
            })
            .unwrap();
            signal_r(&root, "-STOP");
            press_run(app);
            wait_for(app, "id:guided-stop");
            app.press("id:guided-stop").unwrap();
            wait_for(app, "id:guided-stop-confirm");
            app.press("id:guided-stop-confirm").unwrap();
            wait_for(app, "text:Stopping…");
            signal_r(&root, "-CONT");
            // On a step that had finished before, its page says it.
            wait_for(
                app,
                "text:/^(Stopped after|You stopped this step’s last run after) /",
            );
        },
        "\"status\":\"stopped\"",
    );
    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// Codex ends its server, then says nothing at all. The run approved ends
/// while another project is in front. At last its card is open as the
/// analysis closes: it is there again when that opens, and can be declined.
#[test]
fn codex_hears_what_came_of_its_runs_with_the_next_message() {
    let _alone = alone();
    let Some(mut w) = qpcr_world("codex") else {
        return;
    };
    let compare = GuidedStepId::CompareGroups;
    let log = w.messages.clone();
    let mut app = open(&w, (compare, "id:guided-continue"));
    open_elsewhere(&mut app, &w);
    both_arrive_once(
        &mut app,
        &w,
        &log,
        compare,
        ["quit", "silent"],
        |app| {
            press_run(app);
            go_elsewhere(app);
            wait_record(app, &w, "the run", |analysis| {
                step(analysis, compare).history.len() == 1
            });
            come_back(app, &w);
        },
        "\"status\":\"completed\"",
    );

    send(
        &mut app,
        &format!("Guide tool guide_run {}", json!({"step": compare})),
    );
    wait_for(&mut app, CARD);
    gives_up(&mut app, &w, "cancel");
    let name = Path::new(&w.project).file_name().unwrap().to_string_lossy();
    app.press(&format!("id:close-project-{name}")).unwrap();
    app.wait_for_gone("id:guide-header", Duration::from_secs(30))
        .unwrap();
    // The card stays where it was, for whoever opens the project next.
    drop(app);
    assert_eq!(told(&w), [] as [Value; 0]);
    let mut app = recovery::open(
        &w.dir.app_daemon(&w.exe).unwrap(),
        &w.home,
        &w.state,
        &w.project,
    );
    wait_for(&mut app, CARD);
    wait_for(
        &mut app,
        "id:guide >> text:/^Codex asked .* ago\\. It hears/",
    );
    app.wait_until("Run to be ready", Duration::from_secs(120), |screen| {
        screen.enabled(RUN).unwrap_or(false)
    })
    .unwrap_or_else(|err| panic!("{err}\n{}", texts(&app)));
    app.press("id:guide >> id:guide-run-no").unwrap();
    app.wait_for_gone(CARD, Duration::from_secs(15)).unwrap();
    until(&mut app, "the declined card's answer", || {
        let kept = told(&w);
        kept.len() == 1 && kept[0]["status"] == "declined"
    });
    assert_eq!(step(&record(&w.project), compare).history.len(), 1);
    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}

/// Immunofluorescence's steps run as the daemon's own jobs: one that the
/// analyst stops is told the same way.
#[test]
fn a_stopped_image_job_is_told_with_the_next_message() {
    let _alone = alone();
    let Some(mut w) = cells_world("codex") else {
        return;
    };
    let quality = GuidedStepId::ImageQuality;
    let log = w.messages.clone();
    let mut app = open(&w, (quality, "id:guided-footer"));
    let hold = w.dir.path().join("hold-images");
    std::fs::write(&hold, "").unwrap();
    both_arrive_once(
        &mut app,
        &w,
        &log,
        quality,
        ["cancel", "silent"],
        |app| {
            press_run(app);
            wait_for(app, "id:images-stop");
            app.press("id:images-stop").unwrap();
            wait_for(app, "id:images-stop-confirm");
            app.press("id:images-stop-confirm").unwrap();
            wait_for(app, "text:Checking the images stopped before the end.");
        },
        "\"status\":\"stopped\"",
    );
    assert!(step(&record(&w.project), quality).history.is_empty());
    std::fs::remove_file(&hold).unwrap();
    drop(app);
    let _ = w.serve.kill();
    let _ = w.serve.wait();
}
