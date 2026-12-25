//! A Claude Code turn stopped by the user ends when Claude Code's own
//! record says so (`docs/design/agent-stop-edit-plan.md`, section 16), on
//! real terminal hosts with a stand-in Claude Code that, like 2.1.351, runs
//! no hook on Escape and only writes its interrupt line. The hooks' reports
//! are sent by the test, as `sandhilld terminal-event hook` sends them.

use crate::common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use sandhill_daemon::terminal::{Launch, Terminals, ToHost};
use sandhill_proto::{AgentOptions, TerminalInfo, skips};
use serde_json::{Value, json};

const DAEMON: &str = env!("CARGO_BIN_EXE_sandhilld");
const TIMEOUT: Duration = Duration::from_secs(20);
/// The watch's length for this test (`SANDHILL_TEST_INTERRUPT_WATCH_MS`).
const WATCH: Duration = Duration::from_millis(1500);

/// Claude Code's interrupt line for `turn`, as 2.1.351 writes it.
fn interrupt_line(turn: &str) -> String {
    json!({"type": "user", "promptId": turn, "rowSource": "harness",
        "message": {"role": "user", "content": [{"type": "text",
            "text": "[Request interrupted by user for tool use]"}]}})
    .to_string()
}

fn prompt_line(turn: &str) -> String {
    json!({"type": "user", "promptId": turn,
        "message": {"role": "user", "content": "Wait 60 seconds in the shell."}})
    .to_string()
}

/// A stand-in that waits for one key: on Escape it appends `line` to its
/// record when `writes`, as Claude Code does, and sends no hook.
async fn stand_in(terminals: &Terminals, cwd: &Path, record: &Path, writes: bool) -> TerminalInfo {
    let script = r#"stty raw -echo
c=$(dd bs=1 count=1 2>/dev/null | od -An -c | tr -d ' ')
if [ "$c" = '033' ] && [ "$2" = yes ]; then printf '%s\n' "$3" >> "$1"; fi
exec cat > /dev/null"#;
    terminals
        .start(Launch {
            kind: "claude".into(),
            title: "Interrupt test".into(),
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                script.into(),
                "sh".into(),
                record.display().to_string(),
                if writes { "yes" } else { "no" }.into(),
                interrupt_line("t1"),
            ],
            env: vec![],
            cwd: cwd.into(),
            project: None,
            options: AgentOptions::default(),
            size: None,
            job: None,
        })
        .await
        .unwrap()
}

/// What the prompt hook and a step hook report for turn `turn`.
async fn begin(terminals: &Terminals, id: &str, record: &Path, turn: &str, state: &str) {
    terminals
        .send(id, ToHost::Chat { event: json!({"kind": "prompt", "turn": turn, "text": "Wait 60 seconds in the shell."}) })
        .await
        .unwrap();
    terminals
        .send(
            id,
            ToHost::Agent {
                value: json!({"state": state, "turn": turn,
            "session_id": "interrupt-test", "transcript": record}),
            },
        )
        .await
        .unwrap();
    wait_for(terminals, id, state).await;
}

fn state(terminals: &Terminals, id: &str) -> Value {
    terminals.info(id).unwrap().agent.unwrap_or(Value::Null)["state"].clone()
}

async fn wait_for(terminals: &Terminals, id: &str, want: &str) {
    tokio::time::timeout(TIMEOUT, async {
        while state(terminals, id) != want {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("terminal {id} did not become {want}"));
}

fn stops(dir: &Path) -> Vec<Value> {
    sandhill_daemon::terminal::chat::read(dir, 0)
        .into_iter()
        .map(|entry| entry.event)
        .filter(|event| event["kind"] == "stop")
        .collect()
}

/// The end of the turn, which is written once the agent is idle: whoever
/// sees the end also sees it idle, and not the other way round.
async fn ended(dir: &Path) -> Vec<Value> {
    tokio::time::timeout(TIMEOUT, async {
        loop {
            let ended = stops(dir);
            if !ended.is_empty() {
                return ended;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the turn's end was never written")
}

async fn key(terminals: &Terminals, id: &str, data: &str) {
    terminals
        .send(id, ToHost::Input { data: data.into() })
        .await
        .unwrap();
}

fn record(dir: &Path, name: &str, lines: &[String]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(
        &path,
        lines.iter().map(|l| format!("{l}\n")).collect::<String>(),
    )
    .unwrap();
    path
}

#[tokio::test]
async fn a_stopped_claude_code_turn_ends_when_its_record_says_so() {
    if common::ran_apart() {
        return;
    }
    if ["/bin/sh", "/bin/dd", "/usr/bin/od", "/bin/cat", "/bin/stty"]
        .iter()
        .any(|tool| !Path::new(tool).exists())
    {
        skips::test(skips::program("/bin/sh, dd, od, cat or stty"));
        return;
    }
    // SAFETY: set before any host starts, in this test's own process.
    unsafe {
        std::env::set_var(
            "SANDHILL_TEST_INTERRUPT_WATCH_MS",
            WATCH.as_millis().to_string(),
        )
    };
    let dir = common::tempdir().unwrap();
    let terminals = Terminals::new(dir.path().join("state").join("terminals"), DAEMON.into());

    // Stop during a step: the line comes, the turn ends as interrupted.
    let path = record(dir.path(), "stopped.jsonl", &[prompt_line("t1")]);
    let stopped = stand_in(&terminals, dir.path(), &path, true).await;
    let stopped_dir = terminals.dir(&stopped.id).unwrap();
    begin(&terminals, &stopped.id, &path, "t1", "busy").await;
    key(&terminals, &stopped.id, "\x1b").await;
    wait_for(&terminals, &stopped.id, "idle").await;
    let end = ended(&stopped_dir).await;
    assert_eq!(end.len(), 1, "{end:?}");
    assert_eq!(end[0]["turn"], "t1");
    assert_eq!(end[0]["status"], "interrupted");
    assert!(end[0]["at_ms"].is_i64());
    // A late step report and a late Stop of that turn change nothing.
    terminals
        .send(
            &stopped.id,
            ToHost::Agent {
                value: json!({"state": "busy", "turn": "t1", "mode": "acceptEdits"}),
            },
        )
        .await
        .unwrap();
    terminals
        .send(
            &stopped.id,
            ToHost::Chat {
                event: json!({"kind": "stop", "turn": "t1"}),
            },
        )
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(state(&terminals, &stopped.id), "idle");
    assert_eq!(
        terminals.info(&stopped.id).unwrap().agent.unwrap()["mode"],
        "acceptEdits"
    );
    assert_eq!(stops(&stopped_dir).len(), 1);
    // The next message is a turn of its own again.
    begin(&terminals, &stopped.id, &path, "t2", "busy").await;
    assert_eq!(state(&terminals, &stopped.id), "busy");

    // Escape with no interrupt line (Claude Code didn't stop): still busy
    // after the watch.
    let path = record(dir.path(), "ignored.jsonl", &[prompt_line("t1")]);
    let ignored = stand_in(&terminals, dir.path(), &path, false).await;
    begin(&terminals, &ignored.id, &path, "t1", "busy").await;
    key(&terminals, &ignored.id, "\x1b").await;
    tokio::time::sleep(WATCH + Duration::from_millis(800)).await;
    assert_eq!(state(&terminals, &ignored.id), "busy");
    assert!(stops(&terminals.dir(&ignored.id).unwrap()).is_empty());

    // Stuck from before (the line already in the record): an arrow key
    // starts nothing, the next Escape ends it at once.
    let path = record(
        dir.path(),
        "stuck.jsonl",
        &[prompt_line("t1"), interrupt_line("t1")],
    );
    let stuck = stand_in(&terminals, dir.path(), &path, false).await;
    begin(&terminals, &stuck.id, &path, "t1", "busy").await;
    key(&terminals, &stuck.id, "\x1b[A").await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(state(&terminals, &stuck.id), "busy");
    key(&terminals, &stuck.id, "\x1b").await;
    wait_for(&terminals, &stuck.id, "idle").await;
    assert_eq!(
        ended(&terminals.dir(&stuck.id).unwrap()).await[0]["status"],
        "interrupted"
    );

    // Another turn's interrupt line isn't this turn's end.
    let path = record(
        dir.path(),
        "older.jsonl",
        &[prompt_line("t0"), interrupt_line("t0")],
    );
    let older = stand_in(&terminals, dir.path(), &path, false).await;
    begin(&terminals, &older.id, &path, "t1", "busy").await;
    key(&terminals, &older.id, "\x1b").await;
    tokio::time::sleep(WATCH + Duration::from_millis(800)).await;
    assert_eq!(state(&terminals, &older.id), "busy");

    // Escape while Claude Code asks: the turn ends the same way.
    let path = record(dir.path(), "asking.jsonl", &[prompt_line("t1")]);
    let asking = stand_in(&terminals, dir.path(), &path, true).await;
    begin(&terminals, &asking.id, &path, "t1", "waiting").await;
    key(&terminals, &asking.id, "\x1b").await;
    wait_for(&terminals, &asking.id, "idle").await;

    // An idle Claude Code (Stop just as the turn ended): nothing happens.
    let path = record(dir.path(), "idle.jsonl", &[prompt_line("t1")]);
    let idle = stand_in(&terminals, dir.path(), &path, true).await;
    begin(&terminals, &idle.id, &path, "t1", "idle").await;
    key(&terminals, &idle.id, "\x1b").await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(stops(&terminals.dir(&idle.id).unwrap()).is_empty());

    for info in [stopped, ignored, stuck, older, asking, idle] {
        let _ = terminals.close(&info.id).await;
    }
}
