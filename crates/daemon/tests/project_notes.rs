//! The project notes (`docs/design/rho-ideas-plan.md`, Q1436–Q1440)
//! through a real daemon and the real `sandhilld mcp` an agent is given:
//! the agent's two tools write nothing, Add to Notes writes the section,
//! Dismiss leaves the project folder alone, a new conversation is told to
//! read the notes once there are some, and a changed file marks its
//! section. With General's switch off, the agent can only read. The notes need no kernel, so none is started. The section is
//! GEO's GSE52778: airway smooth muscle cells from four human donors,
//! treated with dexamethasone.

use crate::common;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use sandhill_daemon::{Daemon, DaemonOptions, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{Call, NotesDecision, NotesSection, NotesSummary};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;

const TIMEOUT: Duration = Duration::from_secs(90);

struct TestDaemon {
    _daemon: Arc<Daemon>,
    socket: PathBuf,
}

impl TestDaemon {
    async fn start(state: &Path) -> TestDaemon {
        std::fs::create_dir_all(state).unwrap();
        let socket = state.join("test.sock");
        let options = DaemonOptions {
            executable: env!("CARGO_BIN_EXE_sandhilld").into(),
            socket: socket.clone(),
            started_by: String::new(),
        };
        let daemon = Daemon::open_with(StateDir::new(state), options)
            .await
            .unwrap();
        let listener = UnixListener::bind(&socket).unwrap();
        tokio::spawn({
            let daemon = daemon.clone();
            async move {
                let _ = daemon.serve(listener).await;
            }
        });
        TestDaemon {
            _daemon: daemon,
            socket,
        }
    }
}

/// One `sandhilld mcp` for `project`, as a conversation's agent gets it.
struct Agent {
    child: tokio::process::Child,
    stdin: tokio::process::ChildStdin,
    lines: tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    next: u64,
}

impl Agent {
    async fn start(socket: &Path, project: &Path) -> (Agent, Value) {
        Agent::start_with(socket, project, &[]).await
    }

    async fn start_with(socket: &Path, project: &Path, more: &[&str]) -> (Agent, Value) {
        let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_sandhilld"))
            .arg("--socket")
            .arg(socket)
            .arg("mcp")
            .arg("--project")
            .arg(project)
            .args(more)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut agent = Agent {
            child,
            stdin,
            lines,
            next: 0,
        };
        let init = agent
            .ask(
                "initialize",
                json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}),
            )
            .await;
        (agent, init["result"].clone())
    }

    async fn ask(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let message =
            json!({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params});
        self.stdin
            .write_all(format!("{message}\n").as_bytes())
            .await
            .unwrap();
        let line = tokio::time::timeout(TIMEOUT, self.lines.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], self.next);
        reply
    }

    /// A tool's text, and whether it was an error.
    async fn tool(&mut self, name: &str, arguments: Value) -> (String, bool) {
        let reply = self
            .ask("tools/call", json!({"name": name, "arguments": arguments}))
            .await;
        (
            reply["result"]["content"][0]["text"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            reply["result"]["isError"] == true,
        )
    }
}

fn dex() -> Value {
    json!({
        "title": "Dexamethasone against untreated",
        "found": ["1,163 genes changed (adjusted p below 0.05) with ~ cell_line + dex, in results/deseq2_dex.csv"],
        "decided": ["Compare within each donor's cells (~ cell_line + dex)"],
        "files": ["analysis.qmd", "results/deseq2_dex.csv"],
        "still_open": ["Check pathways for the genes that go up"],
    })
}

#[tokio::test]
async fn the_agents_suggest_and_read_and_only_add_writes() {
    let dir = common::tempdir().unwrap();
    let daemon = TestDaemon::start(&dir.path().join("state")).await;
    let project = dir.path().join("airway");
    std::fs::create_dir_all(project.join("results")).unwrap();
    std::fs::write(
        project.join("analysis.qmd"),
        "# Dexamethasone against untreated\n",
    )
    .unwrap();
    std::fs::write(
        project.join("results/deseq2_dex.csv"),
        "gene,log2FoldChange,padj\nFKBP5,4.1,1e-80\nTSC22D3,3.2,1e-60\n",
    )
    .unwrap();
    let project = project.canonicalize().unwrap();
    let path = project.to_string_lossy().into_owned();

    // A project without notes: told when to suggest, not to read first.
    let (mut agent, init) = Agent::start(&daemon.socket, &project).await;
    let told = init["instructions"].as_str().unwrap();
    assert!(told.contains("call notes_suggest once"));
    assert!(!told.contains("call notes_read before your first answer"));
    let listed = agent.ask("tools/list", json!({})).await;
    for name in ["notes_read", "notes_suggest"] {
        let tool = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == name)
            .unwrap_or_else(|| panic!("{name} is offered"));
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }
    let (read, failed) = agent.tool("notes_read", json!({})).await;
    assert!(!failed && read.starts_with("This project has no notes yet."));
    let (suggested, failed) = agent.tool("notes_suggest", dex()).await;
    assert!(!failed, "{suggested}");
    assert!(suggested.contains("Nothing is written unless the user presses Add to Notes"));
    let (refused, failed) = agent
        .tool("notes_suggest", json!({"title": "Nothing in it"}))
        .await;
    assert!(failed && refused.contains("something found, decided or still open"));

    // "Suggest adding to the project notes" off: no such tool, not a word
    // about it, and the notes can still be read.
    let (mut quiet, init) =
        Agent::start_with(&daemon.socket, &project, &["--no-notes-suggestions"]).await;
    let told = init["instructions"].as_str().unwrap();
    assert!(!told.contains("notes"), "{told}");
    assert!(!told.ends_with(' '));
    let listed = quiet.ask("tools/list", json!({})).await;
    let offered: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .filter(|name| name.starts_with("notes_"))
        .collect();
    assert_eq!(offered, ["notes_read"]);
    let (read, failed) = quiet.tool("notes_read", json!({})).await;
    assert!(
        !failed && read == "This project has no notes yet.",
        "{read}"
    );
    let (refused, failed) = quiet.tool("notes_suggest", dex()).await;
    assert!(
        failed && refused.contains("turned off suggestions"),
        "{refused}"
    );

    // The app's calls: the page reads, Dismiss is the daemon's own record.
    let client = Client::connect_unix(&daemon.socket).await.unwrap();
    let summary: NotesSummary = client
        .call(Call::NotesSummary {
            project: path.clone(),
        })
        .await
        .unwrap();
    assert!(summary.titles.is_empty());
    let summary: NotesSummary = client
        .call(Call::NotesDismiss {
            project: path.clone(),
            key: "conversation-1/notes-1".into(),
        })
        .await
        .unwrap();
    assert_eq!(
        summary.decided.get("conversation-1/notes-1"),
        Some(&NotesDecision::Dismissed)
    );
    assert!(
        !project.join(".sandhill").exists(),
        "reading, suggesting and dismissing leave the folder as it was"
    );

    // Add to Notes writes the section, and git ignores it.
    let section: NotesSection = serde_json::from_value(dex()).unwrap();
    let summary: NotesSummary = client
        .call(Call::NotesAdd {
            project: path.clone(),
            key: "conversation-1/notes-2".into(),
            section,
            agent: Some("Codex".into()),
            conversation: Some("Compare dex and untreated".into()),
        })
        .await
        .unwrap();
    assert_eq!(summary.titles, ["Dexamethasone against untreated"]);
    assert_eq!(summary.open, ["Check pathways for the genes that go up"]);
    assert_eq!(summary.latest.unwrap().agent, "Codex");
    let written = std::fs::read_to_string(project.join(".sandhill/notes.md")).unwrap();
    assert!(written.contains("## Dexamethasone against untreated\n\nCodex · "));
    let ignored = std::fs::read_to_string(project.join(".sandhill/.gitignore")).unwrap();
    assert!(ignored.contains("notes.md\n") && ignored.contains("notes.json\n"));

    // The same agent reads them now; a new one is told to read them first.
    let (read, _) = agent.tool("notes_read", json!({})).await;
    assert!(read.contains("1,163 genes changed") && !read.contains("May be out of date"));
    drop(agent);
    let (mut agent, init) = Agent::start(&daemon.socket, &project).await;
    assert!(
        init["instructions"]
            .as_str()
            .unwrap()
            .contains("call notes_read before your first answer")
    );

    // A file the section names changes: it may be out of date.
    std::fs::write(
        project.join("results/deseq2_dex.csv"),
        "gene,log2FoldChange,padj\nFKBP5,4.0,1e-79\n",
    )
    .unwrap();
    let (read, _) = agent.tool("notes_read", json!({})).await;
    assert!(read.contains("- “Dexamethasone against untreated”: results/deseq2_dex.csv"));
    let summary: NotesSummary = client
        .call(Call::NotesSummary { project: path })
        .await
        .unwrap();
    assert_eq!(summary.stale[0].files, ["results/deseq2_dex.csv"]);
    let _ = agent.child.kill().await;
}
