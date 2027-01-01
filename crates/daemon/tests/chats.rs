//! Conversations kept with their project: one carried to another machine
//! on the project's folder shows in its history there, and its agent goes
//! on with it, or starts afresh with the chat to read. The machines are two
//! state folders and two homes; no agent runs.

use crate::common;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use proptest::prelude::*;
use sandhill_daemon::chats::{self, Homes};
use sandhill_daemon::terminal::{Adopted, Terminals};
use sandhill_daemon::{Daemon, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{
    AgentOptions, Call, ChatHistory, ProjectInfo, ProjectSettings, ProjectSetup, TerminalInfo,
};
use serde_json::json;
use tokio::net::UnixListener;

const ID: &str = "0a1b2c3d4e5f";

struct Machine {
    name: &'static str,
    terminals: Terminals,
    homes: Homes,
}

impl Machine {
    fn new(dir: &Path, name: &'static str) -> Machine {
        let home = dir.join(name);
        Machine {
            name,
            terminals: Terminals::new(
                home.join("terminals"),
                env!("CARGO_BIN_EXE_sandhilld").into(),
            ),
            homes: Homes {
                claude: home.join(".claude"),
                codex: home.join(".codex"),
            },
        }
    }

    fn sync(&self) {
        chats::sync(&self.terminals, &self.homes, self.name);
    }

    /// What the agent goes on with when the conversation is opened again.
    fn reopen(&self) -> chats::Resume {
        self.prepare().unwrap()
    }

    fn prepare(&self) -> anyhow::Result<chats::Resume> {
        chats::prepare(
            &self.terminals,
            &self.conversation(),
            &self.homes,
            self.name,
        )
    }

    fn conversation(&self) -> TerminalInfo {
        self.terminals.info(ID).unwrap()
    }

    fn chat(&self) -> String {
        std::fs::read_to_string(self.terminals.dir(ID).unwrap().join("chat.jsonl")).unwrap()
    }

    /// Claude Code's own copy of the conversation, for its folder here.
    fn transcript(&self, project: &Path) -> PathBuf {
        chats::claude_transcript(&self.homes, project, "s1")
    }
}

fn line(seq: u64, kind: &str, text: &str) -> String {
    format!(
        "{}\n",
        json!({"seq": seq, "event": {"kind": kind, "message": "m", "index": 0, "text": text}})
    )
}

/// Copies a folder, as a drive or a sync service would.
fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Machine A had a conversation with Claude Code in `project`.
fn conversation_on(a: &Machine, project: &Path, dir: &Path) {
    let chat = line(0, "prompt", "Which genes?") + &line(1, "text", "ACTB.");
    conversation_with(a, project, dir, "claude", ("session_id", "s1"), &chat);
    let transcript = a.transcript(project);
    std::fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    std::fs::write(&transcript, "{\"turn\":1}\n").unwrap();
}

/// Machine A had a conversation with an agent, which finds its own again by
/// what it reported.
fn conversation_with(
    a: &Machine,
    project: &Path,
    dir: &Path,
    kind: &str,
    (key, id): (&str, &str),
    said: &str,
) {
    let chat = dir.join("chat.jsonl");
    std::fs::write(&chat, said).unwrap();
    let mut report = serde_json::Map::new();
    report.insert(key.into(), json!(id));
    a.terminals
        .adopt(
            Adopted {
                id: ID.into(),
                kind: kind.into(),
                title: "An agent".into(),
                name: Some("Marker genes".into()),
                project: project.to_string_lossy().into_owned(),
                options: AgentOptions::default(),
                created_ms: 1,
                ended_ms: 2,
                report,
                version: None,
            },
            &chat,
        )
        .unwrap();
}

#[test]
fn a_conversation_goes_on_on_another_machine() {
    let dir = common::tempdir().unwrap();
    let a = Machine::new(dir.path(), "mac-a");
    let b = Machine::new(dir.path(), "mac-b");
    let on_a = dir.path().join("Users/juanjose/rnaseq");
    let on_b = dir.path().join("Volumes/Lab Drive/rnaseq");
    std::fs::create_dir_all(&on_a).unwrap();
    conversation_on(&a, &on_a, dir.path());

    // A project keeps its chats by default, out of git.
    a.sync();
    let kept = on_a.join(chats::DIR).join(ID);
    for file in ["chat.jsonl", "conversation.json", "session.jsonl"] {
        assert!(kept.join(file).is_file(), "no {file}");
    }
    let ignore = std::fs::read_to_string(on_a.join(".sandhill/.gitignore")).unwrap();
    assert!(ignore.lines().any(|l| l == "agents/"), "{ignore}");

    // On machine B, at another path, it shows in the history and Claude
    // Code finds its own copy where it looks for this path.
    copy(&on_a, &on_b);
    chats::adopt(&b.terminals, &on_b);
    let there = b.conversation();
    assert_eq!(there.project.as_deref(), Some(on_b.to_str().unwrap()));
    assert_eq!(there.cwd, on_b.to_str().unwrap());
    assert_eq!(there.name.as_deref(), Some("Marker genes"));
    assert!(!there.running);
    assert_eq!(b.chat(), a.chat());
    let resume = b.reopen();
    assert_eq!(resume.id.as_deref(), Some("s1"));
    assert_eq!(resume.afresh, None);
    assert_eq!(
        std::fs::read_to_string(b.transcript(&on_b)).unwrap(),
        "{\"turn\":1}\n"
    );

    // It goes on there, and the news comes back with the folder.
    let local = b.terminals.dir(ID).unwrap().join("chat.jsonl");
    let more = line(2, "prompt", "And in B cells?") + &line(3, "text", "CD19.");
    std::fs::write(&local, b.chat() + &more).unwrap();
    std::fs::write(b.transcript(&on_b), "{\"turn\":1}\n{\"turn\":2}\n").unwrap();
    b.sync();
    std::fs::remove_dir_all(on_a.join(chats::DIR)).unwrap();
    copy(&on_b.join(chats::DIR), &on_a.join(chats::DIR));
    a.sync();
    assert_eq!(a.chat(), b.chat());
    let kept: serde_json::Value =
        serde_json::from_slice(&std::fs::read(kept.join("conversation.json")).unwrap()).unwrap();
    assert_eq!(kept["machine"], "mac-b");
    assert_eq!(
        std::fs::read_to_string(on_a.join(chats::DIR).join(ID).join("session.jsonl")).unwrap(),
        "{\"turn\":1}\n{\"turn\":2}\n"
    );
    // A's Claude Code gets the newer copy before going on.
    a.reopen();
    assert_eq!(
        std::fs::read_to_string(a.transcript(&on_a)).unwrap(),
        "{\"turn\":1}\n{\"turn\":2}\n"
    );

    // What Claude Code wrote itself is never written over, also where it is
    // shorter than the project's copy and says something else.
    std::fs::write(a.transcript(&on_a), "{\"turn\":9}\n").unwrap();
    assert_eq!(a.reopen().id.as_deref(), Some("s1"));
    let own = std::fs::read_to_string(a.transcript(&on_a)).unwrap();
    assert_eq!(own, "{\"turn\":9}\n");
}

#[test]
fn a_conversation_from_an_unavailable_agent_keeps_its_saved_chat() {
    let dir = common::tempdir().unwrap();
    let machine = Machine::new(dir.path(), "mac-b");
    let project = dir.path().join("project");
    let kept = project.join(chats::DIR).join(ID);
    std::fs::create_dir_all(&kept).unwrap();
    let manifest = json!({"id": ID, "kind": "retired-agent", "title": "Old conversation",
        "machine": "mac-a", "created_ms": 1, "updated_ms": 2, "resume": "old-thread",
        "options": {"model": "old-model", "account": "retired-agent:old"}})
    .to_string();
    let saved = line(0, "prompt", "What did we find?") + &line(1, "text", "The saved reply.");
    std::fs::write(kept.join("conversation.json"), &manifest).unwrap();
    std::fs::write(kept.join("chat.jsonl"), &saved).unwrap();

    chats::adopt(&machine.terminals, &project);
    let info = machine.conversation();
    assert_eq!(info.kind, "retired-agent");
    assert!(!info.running);
    assert_eq!(machine.chat(), saved);

    machine.sync();
    assert_eq!(
        std::fs::read_to_string(kept.join("conversation.json")).unwrap(),
        manifest
    );
    assert_eq!(
        std::fs::read_to_string(kept.join("chat.jsonl")).unwrap(),
        saved
    );
}

#[test]
fn an_agent_without_its_copy_starts_afresh_with_the_chat() {
    let dir = common::tempdir().unwrap();
    let a = Machine::new(dir.path(), "mac-a");
    let c = Machine::new(dir.path(), "mac-c");
    let project = dir.path().join("rnaseq");
    std::fs::create_dir_all(&project).unwrap();
    conversation_on(&a, &project, dir.path());
    a.sync();
    let kept = project.join(chats::DIR).join(ID);
    std::fs::remove_file(kept.join("session.jsonl")).unwrap();

    std::fs::remove_dir_all(a.terminals.dir(ID).unwrap()).unwrap();
    chats::adopt(&c.terminals, &project);
    let resume = c.reopen();
    assert_eq!(resume.id, None);
    let chats::Afresh { note, said } = resume.afresh.unwrap();
    assert!(
        said.starts_with("An agent's own record of this conversation isn't on this computer"),
        "{said}"
    );
    assert!(
        note.contains(&kept.join("earlier.md").display().to_string()),
        "{note}"
    );
    let earlier = std::fs::read_to_string(kept.join("earlier.md")).unwrap();
    assert!(
        earlier.contains("Which genes?") && earlier.contains("ACTB."),
        "{earlier}"
    );

    // Not while it runs on another machine.
    let path = kept.join("conversation.json");
    let mut conversation: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    conversation["machine"] = json!("mac-z");
    conversation["running_ms"] = json!(sandhill_daemon::journal::now_ms());
    std::fs::write(&path, conversation.to_string()).unwrap();
    let err = c.prepare().unwrap_err();
    assert!(err.to_string().contains("running on mac-z"), "{err}");
}

#[test]
fn a_conversation_removed_on_one_machine_goes_from_the_others() {
    let dir = common::tempdir().unwrap();
    let a = Machine::new(dir.path(), "mac-a");
    let b = Machine::new(dir.path(), "mac-b");
    let project = dir.path().join("Dropbox/rnaseq");
    std::fs::create_dir_all(&project).unwrap();
    conversation_on(&a, &project, dir.path());
    a.sync();
    chats::adopt(&b.terminals, &project);
    assert!(!b.conversation().running);

    // Removed on A: only a note that it was removed stays in the folder,
    // and no record of the agent's, also of those set aside.
    std::fs::remove_dir_all(a.terminals.dir(ID).unwrap()).unwrap();
    let kept = project.join(chats::DIR).join(ID);
    std::fs::write(kept.join("session-1.jsonl"), "{\"turn\":1}\n").unwrap();
    chats::forget(&project, ID, a.name).unwrap();
    let names: Vec<_> = std::fs::read_dir(&kept)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["conversation.json"]);
    let note = std::fs::read_to_string(kept.join("conversation.json")).unwrap();
    assert!(
        note.contains("removed_ms") && !note.contains("Marker genes"),
        "{note}"
    );

    // B removes its copy instead of putting the chat back, and a machine
    // opening the project later doesn't bring it back either.
    b.sync();
    assert!(b.terminals.info(ID).is_err());
    assert!(!kept.join("chat.jsonl").exists());
    let c = Machine::new(dir.path(), "mac-c");
    chats::adopt(&c.terminals, &project);
    assert!(c.terminals.list().is_empty());
}

const THREAD: &str = "01a289d4-0000-7000-8000-000000000000";

/// What Codex keeps of a thread, as Codex 0.180.0 writes it (looked at with
/// the real one, 2027-01-01): one file, and after each turn taken out a new
/// one that goes on from a place in the one before it.
struct Codex {
    sessions: PathBuf,
    /// Each file and what Codex wrote in it, oldest first.
    files: Vec<(PathBuf, String)>,
}

impl Codex {
    fn start(machine: &Machine) -> Codex {
        let mut codex = Codex {
            sessions: machine.homes.codex.join("sessions"),
            files: Vec::new(),
        };
        codex.file(THREAD, serde_json::Value::Null);
        codex
    }

    /// The id a file goes by: its own, or the thread's for the first.
    fn id(at: usize) -> String {
        match at {
            0 => THREAD.into(),
            at => format!("01a289d4-{at:04}-7000-8000-000000000000"),
        }
    }

    fn file(&mut self, name: &str, base: serde_json::Value) {
        let at = self.files.len();
        let day = self.sessions.join(format!("2027/01/{:02}", at % 28 + 1));
        std::fs::create_dir_all(&day).unwrap();
        let path = day.join(format!("rollout-2027-01-01T10-00-00-{name}.jsonl"));
        let meta = json!({"type": "session_meta", "payload": {"id": THREAD, "history_base": base}});
        self.files.push((path, format!("{meta}\n")));
        self.write();
    }

    fn write(&self) {
        let (path, text) = self.files.last().unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn says(&mut self, text: &str) {
        let line = json!({"type": "response_item", "payload": text});
        self.files.last_mut().unwrap().1 += &format!("{line}\n");
        self.write();
    }

    /// Takes out what came after the newest file's first `lines` lines.
    fn takes_out_after(&mut self, lines: usize) {
        let at = self.files.len();
        let text = &self.files[at - 1].1;
        let kept: usize = text
            .split_inclusive('\n')
            .take(lines.max(1))
            .map(str::len)
            .sum();
        // With the first message gone, the new file goes on from nothing.
        let base = match lines {
            0 => serde_json::Value::Null,
            _ => json!({"thread_id": Codex::id(at - 1), "end_ordinal_exclusive": lines,
                "end_byte_offset": kept}),
        };
        self.file(&format!("{THREAD}_{}", Codex::id(at)), base);
    }

    /// Codex says which file it writes as the conversation opens.
    fn opened(&self, machine: &Machine) {
        let path = self.files.last().unwrap().0.to_string_lossy();
        (machine.terminals)
            .set_report(ID, "transcript", json!(path))
            .unwrap();
    }

    /// Codex's files are as it wrote them, and there is no other.
    fn assert_untouched(&self) {
        for (path, text) in &self.files {
            let now = std::fs::read_to_string(path).unwrap_or_default();
            assert!(now == *text, "{} was changed", path.display());
        }
        assert_eq!(files_under(&self.sessions).len(), self.files.len());
    }
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match entry.path() {
            dir if dir.is_dir() => found.extend(files_under(&dir)),
            file => found.push(file),
        }
    }
    found
}

/// A conversation with Codex on `machine`, with a few messages.
fn codex_on(machine: &Machine, project: &Path, dir: &Path) -> Codex {
    std::fs::create_dir_all(project).unwrap();
    let chat = line(0, "prompt", "Which genes?") + &line(1, "text", "ACTB.");
    conversation_with(machine, project, dir, "codex", ("thread", THREAD), &chat);
    let mut codex = Codex::start(machine);
    codex.opened(machine);
    codex.says("Which genes?");
    codex.says("ACTB.");
    codex
}

/// Juanjose's conversation that Codex couldn't open any more (2027-01-01):
/// with a turn taken out Codex goes on in a second file. The second time
/// the conversation was opened again, Sandhill put its copy of the second
/// over the first, which then said that it goes on from itself.
#[test]
fn a_conversation_with_a_turn_taken_out_opens_again_and_again() {
    let dir = common::tempdir().unwrap();
    let a = Machine::new(dir.path(), "mac-a");
    let project = dir.path().join("rnaseq");
    let mut codex = codex_on(&a, &project, dir.path());
    a.sync();
    codex.takes_out_after(2);
    codex.says("And in B cells?");
    a.sync();
    for time in 1..=3 {
        let resume = a.reopen();
        assert_eq!(resume.id.as_deref(), Some(THREAD), "opened {time} times");
        codex.assert_untouched();
        codex.opened(&a);
        a.sync();
        // The newer file outgrows the first.
        codex.says(&"CD19. ".repeat(200));
        a.sync();
    }
}

/// The conversation that Sandhill had damaged opens too: Codex starts a new
/// thread, and is told to read the chat first. Nothing of the old record is
/// touched (Juanjose, 2027-01-01, Q1750 A).
#[test]
fn a_conversation_whose_codex_record_is_damaged_starts_afresh_with_the_chat() {
    let dir = common::tempdir().unwrap();
    let a = Machine::new(dir.path(), "mac-a");
    let project = dir.path().join("rnaseq");
    let mut codex = codex_on(&a, &project, dir.path());
    codex.takes_out_after(2);
    codex.says("And in B cells?");
    codex.opened(&a);
    a.sync();
    // The second file put over the first, as the old Sandhill left it.
    codex.files[0].1 = codex.files[1].1.clone();
    std::fs::write(&codex.files[0].0, &codex.files[0].1).unwrap();
    let chat = a.terminals.dir(ID).unwrap().join("chat.jsonl");
    let gone = [
        json!({"kind": "prompt", "turn": "t2", "text": "And in mouse?"}),
        json!({"kind": "revert", "turn": "t2"}),
    ];
    let gone = (gone.iter().zip(2..)).map(|(e, seq)| json!({"seq": seq, "event": e}));
    let gone: String = gone.map(|entry| format!("{entry}\n")).collect();
    std::fs::write(&chat, a.chat() + &gone).unwrap();

    let resume = a.reopen();
    assert_eq!(resume.id, None);
    let chats::Afresh { note, said } = resume.afresh.unwrap();
    assert!(
        said.starts_with("An agent's own record of this conversation couldn't be opened"),
        "{said}"
    );
    let kept = project.join(chats::DIR).join(ID);
    let earlier = kept.join("earlier.md");
    assert!(note.contains(&earlier.display().to_string()), "{note}");
    // The chat as it is now, without the turn taken out.
    let earlier = std::fs::read_to_string(earlier).unwrap();
    assert!(earlier.contains("ACTB."), "{earlier}");
    assert!(!earlier.contains("mouse"), "{earlier}");
    codex.assert_untouched();

    // Codex's new thread is what the project keeps then. The old record is
    // on this machine, so no copy of it is set aside.
    let thread = "01a2d100-0000-7000-8000-000000000000";
    let new = codex.sessions.join(format!("rollout-1-{thread}.jsonl"));
    std::fs::write(&new, "{}\n").unwrap();
    for (key, value) in [("thread", thread), ("transcript", new.to_str().unwrap())] {
        a.terminals.set_report(ID, key, json!(value)).unwrap();
    }
    a.sync();
    let session = || std::fs::read_to_string(kept.join("session.jsonl")).unwrap();
    assert_eq!(session(), "{}\n");
    assert_eq!(files_under(&kept).len(), 4, "{:?}", files_under(&kept));
    // One that is nowhere else is.
    std::fs::write(kept.join("session.jsonl"), "{}\n{}\n[]\n").unwrap();
    std::fs::write(&new, "{}\n{\"more\":1}\n").unwrap();
    a.sync();
    assert_eq!(session(), "{}\n{\"more\":1}\n");
    let aside = (files_under(&kept).into_iter())
        .find(|f| f.to_string_lossy().contains("/session-"))
        .expect("the old copy is gone");
    assert_eq!(std::fs::read_to_string(aside).unwrap(), "{}\n{}\n[]\n");
}

/// On another machine Codex gets a file that stands alone. One that goes on
/// from another can't be opened there, so it isn't put there, and Codex reads
/// the chat.
#[test]
fn a_codex_conversation_goes_to_another_machine_whole_or_as_its_chat() {
    let dir = common::tempdir().unwrap();
    let a = Machine::new(dir.path(), "mac-a");
    let b = Machine::new(dir.path(), "mac-b");
    let project = dir.path().join("Volumes/rnaseq");
    let mut codex = codex_on(&a, &project, dir.path());
    a.sync();
    chats::adopt(&b.terminals, &project);
    assert_eq!(b.reopen().id.as_deref(), Some(THREAD));
    let there = files_under(&b.homes.codex);
    assert_eq!(there.len(), 1);
    let name = codex.files[0].0.file_name();
    assert_eq!(there[0].file_name(), name);
    assert_eq!(
        std::fs::read_to_string(&there[0]).unwrap(),
        codex.files[0].1
    );

    // It goes on here, and B's file gets what it lacks.
    codex.says("And in B cells?");
    a.sync();
    assert_eq!(b.reopen().id.as_deref(), Some(THREAD));
    assert_eq!(
        std::fs::read_to_string(&there[0]).unwrap(),
        codex.files[0].1
    );

    // With a turn taken out here, B's Codex has only the older file, and
    // C's none.
    let before = codex.files[0].1.clone();
    codex.takes_out_after(2);
    codex.says("And in T cells?");
    codex.opened(&a);
    a.sync();
    let c = Machine::new(dir.path(), "mac-c");
    chats::adopt(&c.terminals, &project);
    for machine in [&b, &c] {
        let resume = machine.reopen();
        assert_eq!(resume.id, None, "{}", machine.name);
        let said = resume.afresh.unwrap().said;
        assert!(said.contains("isn't on this computer"), "{said}");
    }
    assert_eq!(files_under(&b.homes.codex), there);
    assert_eq!(std::fs::read_to_string(&there[0]).unwrap(), before);
    assert!(files_under(&c.homes.codex).is_empty());
    assert_eq!(a.reopen().id.as_deref(), Some(THREAD));
    codex.assert_untouched();
}

#[derive(Debug, Clone)]
enum Step {
    Says(usize),
    TakesOut { after: usize, told: bool },
    Syncs,
    Reopens,
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let step = prop_oneof![
        3 => (1usize..400).prop_map(Step::Says),
        2 => (0usize..6, any::<bool>()).prop_map(|(after, told)| Step::TakesOut { after, told }),
        3 => Just(Step::Syncs),
        3 => Just(Step::Reopens),
    ];
    proptest::collection::vec(step, 1..14)
}

/// Whatever the user does and in whatever order, Sandhill changes nothing in
/// Codex's own files, and Codex goes on with the conversation.
#[test]
fn codex_files_stay_as_codex_wrote_them() {
    let dir = common::tempdir().unwrap();
    let cases = Cell::new(0);
    // A case writes its files some twenty times over, so fewer of them.
    // `PROPTEST_CASES`, as the weekly checks set it, goes over this.
    let mut few = ProptestConfig::default();
    few.cases = few.cases.div_ceil(4);
    proptest!(few, |(steps in steps())| {
        cases.set(cases.get() + 1);
        let dir = dir.path().join(cases.get().to_string());
        let a = Machine::new(&dir, "mac-a");
        let project = dir.join("rnaseq");
        let mut codex = codex_on(&a, &project, &dir);
        for step in steps {
            match step {
                Step::Says(length) => codex.says(&"x".repeat(length)),
                Step::TakesOut { after, told } => {
                    codex.takes_out_after(after);
                    if told {
                        codex.opened(&a);
                    }
                }
                Step::Syncs => a.sync(),
                Step::Reopens => {
                    let resume = a.reopen();
                    prop_assert_eq!(resume.id.as_deref(), Some(THREAD));
                    codex.opened(&a);
                }
            }
            codex.assert_untouched();
        }
    });
}

/// Through the daemon: opening a project brings its conversations into
/// the history, and keeping them on the machine moves them out of the
/// folder.
#[tokio::test]
async fn opening_a_project_shows_its_conversations() {
    let dir = common::tempdir().unwrap();
    let a = Machine::new(dir.path(), "mac-a");
    let on_a = dir.path().join("a/rnaseq");
    let project = dir.path().join("b/rnaseq");
    std::fs::create_dir_all(&on_a).unwrap();
    conversation_on(&a, &on_a, dir.path());
    a.sync();
    copy(&on_a, &project);

    let state = dir.path().join("state");
    let daemon: Arc<Daemon> = Daemon::open(StateDir::new(&state)).await.unwrap();
    let socket = state.join("test.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    tokio::spawn({
        let daemon = daemon.clone();
        async move {
            let _ = daemon.serve(listener).await;
        }
    });
    let client = Client::connect_unix(&socket).await.unwrap();
    let path = project.to_string_lossy().into_owned();
    let opened: ProjectInfo = client
        .call(Call::OpenProject { path: path.clone() })
        .await
        .unwrap();
    assert_eq!(opened.path, path);
    let listed: Vec<TerminalInfo> = client.call(Call::ListTerminals).await.unwrap();
    let conversation = listed.iter().find(|t| t.id == ID).expect("not listed");
    assert_eq!(conversation.project.as_deref(), Some(path.as_str()));

    let settings = ProjectSettings {
        chat_history: ChatHistory::Machine,
        ..ProjectSettings::default()
    };
    let setup: ProjectSetup = client
        .call(Call::SaveProjectSettings {
            path: path.clone(),
            settings,
        })
        .await
        .unwrap();
    assert_eq!(setup.settings.chat_history, ChatHistory::Machine);
    assert!(!project.join(chats::DIR).exists());
    let listed: Vec<TerminalInfo> = client.call(Call::ListTerminals).await.unwrap();
    assert!(listed.iter().any(|t| t.id == ID));
    assert!(!chats::kept_with(&project));
}
