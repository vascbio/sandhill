//! Versions of a conversation (`docs/design/ai-branches-plan.md`): a
//! version starts with the chat before the message it changes and notes
//! where it came from; Codex forks its thread through the turn before that
//! message, and Claude Code resumes a copy of its session. With the app's
//! stand-ins for both agents, through a real daemon; the source is left as
//! it was. GEO's GSE52778 (airway smooth muscle cells from four human
//! donors) is what the messages are about.
use crate::common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sandhill_proto::client::Client;
use sandhill_proto::{AgentOptions, Call, TerminalInfo, VersionOf};
use serde_json::{Value, json};

const TIMEOUT: Duration = Duration::from_secs(30);
const FIRST: &str = "How many samples and donors are in samples.csv?";
const SECOND: &str = "Which DESeq2 design would you use?";
const EDITED: &str = "Which DESeq2 design, with each donor as its own baseline?";
const NEW_FIRST: &str = "Read samples.csv and list the donors.";

struct Setup {
    _root: common::TempDir,
    bin: PathBuf,
    state: PathBuf,
    project: PathBuf,
    client: Client,
    _daemon: tokio::process::Child,
}

/// A daemon whose PATH has the stand-ins for both agents and no other.
async fn setup() -> Option<Setup> {
    let python = common::python()?;
    let root = common::tempdir().unwrap();
    let bin = root.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let state = root.path().join("state");
    common::write_python_script(
        &bin.join("codex"),
        &python,
        include_str!("../../../app/tests/fixtures/fake-codex.py"),
    );
    common::write_python_script(
        &bin.join("claude"),
        &python,
        include_str!("../../../app/tests/fixtures/fake-claude-rewind.py"),
    );
    fs::write(
        bin.join("claude.json"),
        serde_json::to_vec(&json!({
            "daemon": env!("CARGO_BIN_EXE_sandhilld"),
            "socket": state.join("sandhilld.sock"),
        }))
        .unwrap(),
    )
    .unwrap();
    let path = std::env::join_paths([bin.clone(), "/usr/bin".into(), "/bin".into()]).unwrap();
    let daemon =
        common::subprocess::isolated_daemon(env!("CARGO_BIN_EXE_sandhilld"), &state, root.path())
            .envs(common::daemon_env(root.path(), false))
            .env("PATH", path)
            .kill_on_drop(true)
            .spawn()
            .unwrap();
    let client = common::subprocess::connect_when_ready(
        &state.join("sandhilld.sock"),
        Duration::from_millis(100),
    )
    .await
    .unwrap();
    let project = root.path().join("airway");
    fs::create_dir_all(&project).unwrap();
    fs::write(
        project.join("samples.csv"),
        "run,cell,dex\nSRR1039508,N61311,untrt\nSRR1039509,N61311,trt\n",
    )
    .unwrap();
    client
        .trust_folder(project.to_str().unwrap())
        .await
        .unwrap();
    Some(Setup {
        _root: root,
        bin,
        state,
        project,
        client,
        _daemon: daemon,
    })
}

impl Setup {
    async fn start(
        &self,
        kind: &str,
        options: AgentOptions,
        prompt: Option<&str>,
    ) -> Result<TerminalInfo, sandhill_proto::client::ClientError> {
        self.client
            .call(Call::StartTerminal {
                kind: kind.into(),
                cwd: None,
                project: Some(self.project.display().to_string()),
                cols: Some(100),
                rows: Some(30),
                options,
                prompt: prompt.map(str::to_string),
            })
            .await
    }

    /// The events of a conversation's chat, oldest first.
    fn chat(&self, id: &str) -> Vec<Value> {
        let path = self.state.join("terminals").join(id).join("chat.jsonl");
        fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap()["event"].clone())
            .collect()
    }

    /// Waits until `ready` holds for the conversation's chat.
    async fn until(&self, id: &str, ready: impl Fn(&[Value]) -> bool) -> Vec<Value> {
        tokio::time::timeout(TIMEOUT, async {
            loop {
                let chat = self.chat(id);
                if ready(&chat) {
                    break chat;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("timed out: {:#?}", self.chat(id)))
    }

    fn lines(&self, name: &str) -> Vec<Value> {
        fs::read_to_string(self.bin.join(name))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }
}

fn of(kind: &str, chat: &[Value]) -> usize {
    chat.iter().filter(|e| e["kind"] == kind).count()
}

/// `n` turns asked and ended: a turn's stop can be written before its
/// message.
fn done(n: usize) -> impl Fn(&[Value]) -> bool {
    move |c| of("stop", c) == n && of("prompt", c) == n
}

/// The turns of the user's messages, in order.
fn turns(chat: &[Value]) -> Vec<String> {
    chat.iter()
        .filter(|e| e["kind"] == "prompt")
        .map(|e| e["turn"].as_str().unwrap().to_string())
        .collect()
}

/// The source's chat before the message of `turn`: each entry of an
/// earlier turn, wherever it was written, and those of no turn before it.
fn before(chat: &[Value], turn: &str) -> Vec<Value> {
    let at = chat
        .iter()
        .position(|e| e["kind"] == "prompt" && e["turn"] == turn)
        .unwrap();
    let earlier: Vec<&str> = turns_in(&chat[..at]);
    chat.iter()
        .enumerate()
        .filter(|(i, e)| match e["turn"].as_str() {
            Some(t) => earlier.contains(&t),
            None => *i < at,
        })
        .map(|(_, e)| e.clone())
        .collect()
}

fn turns_in(chat: &[Value]) -> Vec<&str> {
    chat.iter()
        .filter(|e| e["kind"] == "prompt")
        .filter_map(|e| e["turn"].as_str())
        .collect()
}

fn version(source: &str, turn: &str) -> AgentOptions {
    AgentOptions {
        fork: Some(source.into()),
        fork_before: Some(turn.into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn a_codex_version_forks_through_the_turn_before_the_message_it_changes() {
    let Some(s) = setup().await else {
        return;
    };
    let source = s
        .start("codex", AgentOptions::default(), Some(FIRST))
        .await
        .unwrap();
    s.until(&source.id, done(1)).await;
    let _: Value = s
        .client
        .call(Call::TellTerminal {
            terminal: source.id.clone(),
            command: json!({"kind": "say", "text": SECOND}),
        })
        .await
        .unwrap();
    let was = s.until(&source.id, done(2)).await;
    let asked = turns(&was);
    assert_eq!(asked.len(), 2);
    // Codex had started afresh, and was told of the earlier chat with the
    // first message (`chats`).
    let note = |id: &str| (s.state.join("terminals").join(id)).join("earlier-note.json");
    let told =
        |id: &str| -> Value { serde_json::from_slice(&fs::read(note(id)).unwrap()).unwrap() };
    let noted = json!({"note": "What was said before.", "told": asked[0]});
    fs::write(note(&source.id), noted.to_string()).unwrap();

    // The second message, edited: a version from the turn before it,
    // with the name the conversation was given.
    let _: Value = s
        .client
        .call(Call::RenameTerminal {
            terminal: source.id.clone(),
            name: Some("Airway design".into()),
        })
        .await
        .unwrap();
    let v = s
        .start("codex", version(&source.id, &asked[1]), Some(EDITED))
        .await
        .unwrap();
    assert_eq!(v.name.as_deref(), Some("Airway design"));
    assert_eq!(
        v.version,
        Some(VersionOf {
            group: source.id.clone(),
            source: source.id.clone(),
            turn: asked[1].clone(),
        })
    );
    // Used as it starts: a restart resumes the version's own thread.
    assert_eq!(v.options.fork, None);
    assert_eq!(v.options.fork_before, None);
    let chat = s.until(&v.id, done(2)).await;
    let copied = before(&was, &asked[1]);
    assert_eq!(chat[..copied.len()], copied[..]);
    let own = turns(&chat);
    assert_eq!(own.len(), 2);
    assert_eq!(own[0], asked[0]);
    assert!(!asked.contains(&own[1]));
    let edited = chat
        .iter()
        .find(|e| e["kind"] == "prompt" && e["turn"] == own[1].as_str())
        .unwrap();
    assert_eq!(edited["text"], EDITED);
    assert!(
        chat[copied.len()..]
            .iter()
            .any(|e| e["kind"] == "session" && e["source"] == "fork")
    );
    // Codex copied its thread through the first turn, leaving the source's.
    let forks = s.lines("forks.jsonl");
    assert_eq!(forks.len(), 1);
    assert_eq!(forks[0]["lastTurnId"], asked[0].as_str());
    assert_eq!(s.chat(&source.id), was);
    assert_eq!(told(&v.id), noted, "Codex's copy has the message with it");

    // The first message, edited: a new thread, nothing copied.
    let w = s
        .start("codex", version(&source.id, &asked[0]), Some(NEW_FIRST))
        .await
        .unwrap();
    assert_eq!(w.version.as_ref().unwrap().group, source.id);
    let chat = s.until(&w.id, done(1)).await;
    assert_eq!(turns(&chat).len(), 1);
    assert_eq!(
        chat.iter().find(|e| e["kind"] == "prompt").unwrap()["text"],
        NEW_FIRST
    );
    assert_eq!(s.lines("forks.jsonl").len(), 1);
    assert_eq!(told(&w.id)["told"], turns(&chat)[0], "told anew");

    // A version of a version belongs with the first conversation. Started
    // without a message, as the app does: its message goes once Codex has
    // copied the thread.
    let x = s
        .start("codex", version(&v.id, &own[1]), None)
        .await
        .unwrap();
    let noted = x.version.clone().unwrap();
    assert_eq!(
        (noted.group.as_str(), noted.source.as_str()),
        (source.id.as_str(), v.id.as_str())
    );
    let copied = before(&s.chat(&v.id), &own[1]).len();
    s.until(&x.id, |c| {
        c.len() > copied && c[copied..].iter().any(|e| e["kind"] == "session")
    })
    .await;
    let _: Value = s
        .client
        .call(Call::TellTerminal {
            terminal: x.id.clone(),
            command: json!({"kind": "say", "text": SECOND}),
        })
        .await
        .unwrap();
    s.until(&x.id, done(2)).await;
    assert_eq!(s.lines("forks.jsonl")[1]["lastTurnId"], asked[0].as_str());

    // The project's copy says where each version came from, for the
    // conversation's other Macs.
    let listed: Vec<TerminalInfo> = s.client.call(Call::ListTerminals).await.unwrap();
    let noted = listed.iter().find(|t| t.id == v.id).unwrap();
    assert_eq!(noted.version.as_ref().unwrap().turn, asked[1]);

    // A message the source doesn't have, or another agent, makes nothing.
    let count = listed.len();
    let error = s
        .start("codex", version(&source.id, "no-such-turn"), Some(EDITED))
        .await
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("no longer in the conversation"),
        "{error:#}"
    );
    let error = s
        .start("claude", version(&source.id, &asked[1]), None)
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("own agent"), "{error:#}");
    let listed: Vec<TerminalInfo> = s.client.call(Call::ListTerminals).await.unwrap();
    assert_eq!(listed.len(), count);
    wait_for_project_copy(&s.project, &v.id, &asked[1]).await;
}

/// Removing a version of a Codex conversation, then the conversation,
/// archives each one's own thread in Codex too, so neither stays in Codex's
/// lists (Juanjose, 2026-12-19, Q1526).
#[tokio::test]
async fn removing_a_codex_conversation_or_version_archives_its_thread() {
    let Some(s) = setup().await else {
        return;
    };
    let source = s
        .start("codex", AgentOptions::default(), Some(FIRST))
        .await
        .unwrap();
    let asked = turns(&s.until(&source.id, done(1)).await);
    let v = s
        .start("codex", version(&source.id, &asked[0]), Some(NEW_FIRST))
        .await
        .unwrap();
    s.until(&v.id, done(1)).await;
    let thread = |id: &str| -> String {
        let path = s.state.join("terminals").join(id).join("agent.json");
        let report: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        report["thread"].as_str().unwrap().to_string()
    };
    let (mine, first) = (thread(&v.id), thread(&source.id));
    assert_ne!(mine, first);
    let archived = |want: usize| {
        let s = &s;
        async move {
            tokio::time::timeout(TIMEOUT, async {
                loop {
                    let lines = s.lines("archives.jsonl");
                    if lines.len() >= want {
                        break lines;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            })
            .await
            .unwrap_or_else(|_| panic!("not archived: {:?}", s.lines("archives.jsonl")))
        }
    };
    for (id, want) in [(&v.id, 1), (&source.id, 2)] {
        let _: Value = s
            .client
            .call(Call::CloseTerminal {
                terminal: id.clone(),
            })
            .await
            .unwrap();
        archived(want).await;
    }
    let threads: Vec<String> = s
        .lines("archives.jsonl")
        .iter()
        .map(|line| line["threadId"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(threads, [mine, first]);
}

/// Sandhill keeps a copy of each conversation in the project, within a
/// few seconds, with where a version came from.
async fn wait_for_project_copy(project: &Path, id: &str, turn: &str) {
    let path = project
        .join(".sandhill/agents")
        .join(id)
        .join("conversation.json");
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if let Ok(text) = fs::read_to_string(&path)
                && let Ok(copy) = serde_json::from_str::<Value>(&text)
                && copy["version"]["turn"] == turn
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no version in {}", path.display()));
}

#[tokio::test]
async fn a_claude_code_version_resumes_a_copy_of_the_session() {
    let Some(s) = setup().await else {
        return;
    };
    let source = s
        .start("claude", AgentOptions::default(), Some(FIRST))
        .await
        .unwrap();
    s.until(&source.id, done(1)).await;
    for input in [format!("\x1b[200~{SECOND}\x1b[201~"), "\r".to_string()] {
        let _: Value = s
            .client
            .call(Call::TerminalInput {
                terminal: source.id.clone(),
                data: input,
            })
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let was = s.until(&source.id, done(2)).await;
    let asked = turns(&was);
    let memory = fs::read_to_string(s.bin.join("memory.json")).unwrap();

    let v = s
        .start("claude", version(&source.id, &asked[1]), None)
        .await
        .unwrap();
    assert_eq!(v.version.as_ref().unwrap().turn, asked[1]);
    // Claude Code resumes the source's session as a copy, which reports
    // its own session after what was copied.
    let copied = before(&was, &asked[1]);
    let chat = s
        .until(&v.id, |c| {
            c.iter().skip(copied.len()).any(|e| e["kind"] == "session")
        })
        .await;
    assert_eq!(chat[..copied.len()], copied[..]);
    let started = s.lines("starts.jsonl");
    let args: Vec<&str> = started
        .last()
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let at = args.iter().position(|a| *a == "--resume").unwrap();
    assert_eq!(args[at + 1], "rewind-test");
    assert!(args.contains(&"--fork-session"), "{args:?}");
    tokio::time::timeout(TIMEOUT, async {
        loop {
            let info: TerminalInfo = s
                .client
                .call(Call::ListTerminals)
                .await
                .map(|all: Vec<TerminalInfo>| all.into_iter().find(|t| t.id == v.id).unwrap())
                .unwrap();
            if info
                .agent
                .as_ref()
                .is_some_and(|a| a["session_id"] == "fork-1")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the version's own session");
    // The source's conversation is as it was.
    assert_eq!(
        fs::read_to_string(s.bin.join("memory.json")).unwrap(),
        memory
    );
    assert_eq!(s.chat(&source.id), was);
}
