//! Agent conversations kept with their project, so they travel with its
//! folder (a portable drive, a synced copy) and go on on another machine.
//!
//! Each conversation runs in a terminal, whose folder is on this machine, as
//! before. When the project keeps its chat history (the default; see
//! `[agents] history` in `project.toml`), what another machine needs is
//! copied to `.sandhill/agents/<id>/`, which git ignores:
//!
//! ```text
//! conversation.json  its title, agent and settings, what finds the agent's
//!                    own conversation again, and the machine it ran on
//! chat.jsonl         the chat, as the Agents pane shows it
//! session.jsonl      the agent's own record of the conversation (Claude
//!                    Code's transcript, Codex's newest rollout), to go on
//!                    with
//! session-<ms>.jsonl an earlier one that isn't on this machine
//! earlier.md         the chat as text, for an agent that can't go on
//! ```
//!
//! Both copies only grow, so the longer one is the newer: [`sync`] copies
//! what one side has beyond the other. A conversation from another machine
//! becomes an ended terminal here ([`adopt`]) when its project is opened.
//! One removed on a machine leaves only its `conversation.json`, saying
//! so, and the others remove theirs ([`forget`]).
//! Before one goes on, [`prepare`] puts the agent's record back where the
//! agent looks for it, if it isn't there, or adds what it lacks at its end.
//! What an agent wrote is never changed (Juanjose, 2027-01-01: Sandhill had put
//! one of Codex's files over another, and the conversation no longer
//! opened). When the agent can't go on, it starts afresh and is given the chat
//! first.
//!
//! Logins never move: each machine signs in to the agents on its own.

mod codex_files;

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Result, bail};
use sandhill_proto::{AgentOptions, ChatEntry, ChatHistory, TerminalInfo};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::agents::{self, CLAUDE, CODEX};
use crate::journal::now_ms;
use crate::projects::settings;
use crate::terminal::{Adopted, Terminals, chat};
use codex_files::{CodexFiles, Whole};

/// Where a project keeps its conversations.
pub const DIR: &str = ".sandhill/agents";
const CONVERSATION: &str = "conversation.json";
const CHAT: &str = "chat.jsonl";
const SESSION: &str = "session.jsonl";
const EARLIER: &str = "earlier.md";
/// In the terminal's folder: what an agent that started afresh is told with
/// the next message ([`Note`]).
const NOTE: &str = "earlier-note.json";

/// How often a machine running a conversation says so, and how long the
/// others take its word for it (a machine can go to sleep or away).
const HEARTBEAT_MS: i64 = 60_000;
const RUNNING_FOR_MS: i64 = 3 * HEARTBEAT_MS;

/// One copy at a time, between the daemon's sync and a window's requests.
static LOCK: Mutex<()> = Mutex::new(());

/// A conversation's `conversation.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Conversation {
    pub id: String,
    pub kind: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub options: AgentOptions,
    pub created_ms: i64,
    /// When its chat last changed.
    pub updated_ms: i64,
    /// What finds the agent's own conversation again: Claude Code's
    /// session or Codex's thread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    /// The name of the agent's own file that `session.jsonl` copies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_file: Option<String>,
    /// The machine it last ran on.
    #[serde(default)]
    pub machine: String,
    /// While it runs there, when that machine last said so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running_ms: Option<i64>,
    /// When it was removed on `machine`, so the others remove it too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed_ms: Option<i64>,
    /// A version of a conversation: where it came from, so it joins its
    /// conversation on every machine (`docs/design/ai-branches-plan.md`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<sandhill_proto::VersionOf>,
}

/// Where the agents keep their own conversations on this machine.
#[derive(Debug, Clone)]
pub struct Homes {
    pub claude: PathBuf,
    pub codex: PathBuf,
}

impl Homes {
    pub fn from_env() -> Homes {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
        let var = |name: &str| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        Homes {
            claude: var("CLAUDE_CONFIG_DIR").unwrap_or_else(|| home.join(".claude")),
            codex: var("CODEX_HOME").unwrap_or_else(|| home.join(".codex")),
        }
    }
}

/// Whether a project keeps its conversations in its folder.
pub fn kept_with(root: &Path) -> bool {
    let history = settings::read(root)
        .ok()
        .flatten()
        .map(|s| s.chat_history)
        .unwrap_or_default();
    history == ChatHistory::Project
}

/// Copies what changed in each conversation of a project that keeps its
/// chats: this machine's news to the project, or another machine's here.
pub fn sync(terminals: &Terminals, homes: &Homes, machine: &str) {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut keeps = HashMap::new();
    for info in terminals.list() {
        let Some(project) = info.project.clone() else {
            continue;
        };
        if !agents::is_agent(&info.kind) {
            continue;
        }
        let root = PathBuf::from(&project);
        // A drive that isn't plugged in, or a project that moved.
        if !root.is_dir() || !*keeps.entry(project).or_insert_with(|| kept_with(&root)) {
            continue;
        }
        if let Err(err) = sync_one(terminals, &info, &root, homes, machine) {
            tracing::debug!("conversation {}: {err:#}", info.id);
        }
    }
}

/// Saves only this Explore session's conversations into the folder the
/// user chose. The live agent keeps working in the scratch folder until close.
pub(crate) fn save_explore(
    terminals: &Terminals,
    homes: &Homes,
    machine: &str,
    project: &str,
    kept: &Path,
) -> Result<()> {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if kept_with(kept) {
        for info in terminals
            .list()
            .into_iter()
            .filter(|info| info.project.as_deref() == Some(project) && agents::is_agent(&info.kind))
        {
            sync_one(terminals, &info, kept, homes, machine)?;
        }
    }
    Ok(())
}

fn sync_one(
    terminals: &Terminals,
    info: &TerminalInfo,
    root: &Path,
    homes: &Homes,
    machine: &str,
) -> Result<()> {
    let now = now_ms();
    let dir = root.join(DIR).join(&info.id);
    let local = chat::path(&terminals.dir(&info.id)?);
    let shared = dir.join(CHAT);
    let mut theirs: Option<Conversation> = read_json(&dir.join(CONVERSATION));
    if theirs.as_ref().is_some_and(|t| t.removed_ms.is_some()) {
        // Removed on another machine. One still running here stays, and
        // goes back to the project.
        if !info.running {
            return terminals.remove(&info.id);
        }
        theirs = None;
    }
    let (ours_len, theirs_len) = (len(&local), len(&shared));
    if theirs_len > ours_len {
        // It went on elsewhere: take what it said, unless it runs here too.
        if !info.running {
            append(&shared, &local, ours_len)?;
            if let Some(theirs) = &theirs {
                if let (Some(key), Some(id)) = (agents::resume_key(&info.kind), &theirs.resume) {
                    terminals.set_report(&info.id, key, json!(id))?;
                }
                if theirs.name != info.name {
                    terminals.rename(&info.id, theirs.name.as_deref())?;
                }
            }
        }
        return Ok(());
    }
    // Only one machine writes at a time: the one with news, else the one
    // that wrote last. Two machines on one synced folder don't take turns.
    let news = match &theirs {
        None => ours_len > 0,
        Some(theirs) => ours_len > theirs_len || theirs.machine == machine,
    };
    if !news {
        return Ok(());
    }
    if !dir.exists() {
        let agents = root.join(DIR);
        if !agents.exists() {
            std::fs::create_dir_all(&agents)?;
            settings::ignore(root, "agents/")?;
        }
        std::fs::create_dir_all(&dir)?;
    }
    if ours_len > theirs_len {
        append(&local, &shared, theirs_len)?;
    }

    let resume = agents::resume_id(&info.kind, info.agent.as_ref());
    let mut session_file = theirs.as_ref().and_then(|t| t.session_file.clone());
    if let Some(source) = transcript(info, homes).filter(|p| p.is_file()) {
        let name = file_name(&source);
        keep_record(&source, &dir, session_file.as_ref() == Some(&name), || {
            record_here(info, homes, session_file.as_deref()?)
        })?;
        session_file = Some(name);
    }

    let mut ours = Conversation {
        id: info.id.clone(),
        kind: info.kind.clone(),
        title: info.title.clone(),
        name: info.name.clone(),
        options: info.options.clone(),
        created_ms: info.created_ms,
        updated_ms: modified_ms(&local).unwrap_or(now),
        resume,
        session_file,
        machine: machine.to_string(),
        running_ms: info.running.then_some(now),
        removed_ms: None,
        version: info.version.clone(),
    };
    // While it runs, say so once a heartbeat, not every time.
    if let Some(theirs) = &theirs
        && info.running
        && theirs.machine == machine
        && theirs.running_ms.is_some_and(|ms| now - ms < HEARTBEAT_MS)
    {
        ours.running_ms = theirs.running_ms;
    }
    if theirs.as_ref() != Some(&ours) {
        crate::files::write_atomic(&dir.join(CONVERSATION), &serde_json::to_vec_pretty(&ours)?)?;
    }
    Ok(())
}

/// Makes a terminal here for each of a project's conversations that ran on
/// another machine, so they show in its history. One whose project moved
/// on this machine follows it.
pub fn adopt(terminals: &Terminals, root: &Path) {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(entries) = std::fs::read_dir(root.join(DIR)) else {
        return;
    };
    let project = root.to_string_lossy().into_owned();
    for entry in entries.flatten() {
        let dir = entry.path();
        let id = entry.file_name().to_string_lossy().into_owned();
        let Some(conversation) = read_json::<Conversation>(&dir.join(CONVERSATION)) else {
            continue;
        };
        if conversation.id != id || !sandhill_proto::is_conversation_kind(&conversation.kind) {
            continue;
        }
        if conversation.removed_ms.is_some() {
            if terminals.info(&id).is_ok_and(|info| !info.running) {
                let _ = terminals.remove(&id);
            }
            continue;
        }
        if let Ok(info) = terminals.info(&id) {
            let moved = info
                .project
                .as_ref()
                .is_some_and(|p| p != &project && !Path::new(p).exists());
            if moved && !info.running {
                let _ = terminals.move_to(&id, &project);
            }
            continue;
        }
        let chat = dir.join(CHAT);
        if !chat.is_file() {
            continue;
        }
        let mut report = serde_json::Map::new();
        if let (Some(key), Some(resume)) =
            (agents::resume_key(&conversation.kind), &conversation.resume)
        {
            report.insert(key.into(), json!(resume));
        }
        let adopted = Adopted {
            id,
            kind: conversation.kind,
            title: conversation.title,
            name: conversation.name,
            project: project.clone(),
            options: conversation.options,
            created_ms: conversation.created_ms,
            ended_ms: conversation.updated_ms,
            report,
            version: conversation.version,
        };
        if let Err(err) = terminals.adopt(adopted, &chat) {
            tracing::warn!("conversation in {}: {err:#}", dir.display());
        }
    }
}

/// Moves a project's conversations out of its folder, when it stops
/// keeping them there: each becomes a terminal here first.
pub fn move_out(terminals: &Terminals, root: &Path) -> Result<()> {
    adopt(terminals, root);
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = root.join(DIR);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    Ok(())
}

/// Removes the project's copy of a conversation that was removed here. Its
/// `conversation.json` stays, with nothing of the chat but `removed_ms`, so
/// the other machines remove theirs instead of bringing it back.
pub fn forget(root: &Path, id: &str, machine: &str) -> Result<()> {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(());
    }
    let dir = root.join(DIR).join(id);
    let Some(conversation) = read_json::<Conversation>(&dir.join(CONVERSATION)) else {
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        return Ok(());
    };
    let now = now_ms();
    let removed = Conversation {
        id: conversation.id,
        kind: conversation.kind,
        created_ms: conversation.created_ms,
        updated_ms: now,
        machine: machine.to_string(),
        removed_ms: Some(now),
        ..Conversation::default()
    };
    crate::files::write_atomic(
        &dir.join(CONVERSATION),
        &serde_json::to_vec_pretty(&removed)?,
    )?;
    for entry in std::fs::read_dir(&dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let record = name.starts_with("session") && name.ends_with(".jsonl");
        if record || name == CHAT || name == EARLIER {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// How an agent goes on with its conversation.
#[derive(Debug, PartialEq)]
pub struct Resume {
    /// What the agent resumes ([`agents::resume_id`]), if it can.
    pub id: Option<String>,
    pub afresh: Option<Afresh>,
}

/// An agent that can't go on with its own record starts a new one, in the
/// same chat.
#[derive(Debug, PartialEq)]
pub struct Afresh {
    /// What the agent is told with the next message: the chat (Codex), or
    /// where it is, to read first.
    pub note: String,
    /// What the chat tells the user.
    pub said: String,
}

/// Why an agent can't go on with its own record.
#[derive(Clone, Copy, PartialEq)]
enum Lost {
    /// It is on another machine.
    NotHere,
    /// Codex can't read it, or not all of it.
    Damaged,
}

/// A chat longer than this is read from its end: so many bytes, 50,000 tokens
/// or so, and more only when the agent needs it.
const READ_AT_ONCE: usize = 200_000;

/// Gets an agent ready to go on with its conversation, which may have run
/// on another machine: puts the agent's own record where it looks for it,
/// without changing what is there. An agent without one starts afresh with
/// the chat to read.
pub fn prepare(
    terminals: &Terminals,
    info: &TerminalInfo,
    homes: &Homes,
    machine: &str,
) -> Result<Resume> {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let report = info.agent.as_ref();
    let id = agents::resume_id(&info.kind, report);
    let kept = info.project.as_ref().and_then(|project| {
        let dir = Path::new(project).join(DIR).join(&info.id);
        Some((read_json::<Conversation>(&dir.join(CONVERSATION))?, dir))
    });
    if let Some((conversation, _)) = &kept {
        if conversation.removed_ms.is_some() {
            bail!("This conversation was removed on {}.", conversation.machine);
        }
        if runs_elsewhere(conversation, machine, now_ms()) {
            bail!(
                "This conversation is running on {}. End it there first, or wait a few minutes if that machine is off.",
                conversation.machine
            );
        }
    }
    let lost = id.as_deref().and_then(|id| {
        // The record the project keeps, and the name of the agent's file it
        // copies, which says whose it is.
        let record = kept.as_ref().and_then(|(conversation, dir)| {
            Some((dir.join(SESSION), conversation.session_file.as_deref()?))
        });
        match info.kind.as_str() {
            CLAUDE if kept.is_some() => {
                let file = claude_transcript(homes, Path::new(&info.cwd), id);
                if let Some((copy, _)) = record.filter(|(_, name)| *name == file_name(&file)) {
                    put_back(&copy, &file);
                }
                (!file.is_file()).then_some(Lost::NotHere)
            }
            CODEX if report.is_some_and(|r| r["refused"].as_str() == Some(id)) => {
                Some(Lost::Damaged)
            }
            CODEX => {
                let created = info.created_ms;
                let record = record.as_ref().map(|(copy, name)| (copy.as_path(), *name));
                codex_lost(&homes.codex, id, record, created).filter(|lost| {
                    // Codex may know where it is when nothing else does.
                    kept.is_some() || *lost == Lost::Damaged
                })
            }
            _ => None,
        }
    });
    let Some(lost) = lost else {
        return Ok(Resume { id, afresh: None });
    };
    // The project's copy of the chat can be a few seconds behind.
    let own = terminals.dir(&info.id)?;
    let dir = kept.map_or(own.clone(), |(_, dir)| dir);
    let chats = [chat::path(&own), dir.join(CHAT)];
    let chat = chats.iter().max_by_key(|path| len(path));
    let said = earlier_text(chat.map_or(Path::new(""), |path| path.as_path()));
    let afresh = match said {
        Some(said) => {
            let earlier = dir.join(EARLIER);
            std::fs::write(&earlier, &said)?;
            Some(afresh(info, lost, &earlier, &said))
        }
        // Nothing was said, so there is nothing to miss.
        None => None,
    };
    Ok(Resume { id: None, afresh })
}

/// What an agent that starts afresh is told, and the user. `text` is the
/// chat's, which `earlier` holds too. Codex gets it with the note: it cuts
/// the middle out of what a command prints beyond some 10,000 tokens, and
/// may not notice. Claude Code reads the file, in parts when it is long, as
/// it cuts what goes with a message.
fn afresh(info: &TerminalInfo, lost: Lost, earlier: &Path, text: &str) -> Afresh {
    let agent = &info.title;
    let (why, which) = match lost {
        Lost::NotHere => ("is not on this computer", "isn't on this computer"),
        Lost::Damaged => ("could not be opened", "couldn't be opened"),
    };
    let (length, file) = (text.len(), earlier.display());
    let long = length > READ_AT_ONCE;
    let last = &text[text.ceil_char_boundary(length.saturating_sub(READ_AT_ONCE))..];
    let (read, text) = match (info.kind == CODEX, long) {
        (true, false) => (
            format!("is at the end of this note, and in {file} if you need it again."),
            format!("\n\n<earlier_conversation>\n{last}</earlier_conversation>"),
        ),
        (true, true) => (
            format!(
                "is long: its last part is at the end of this note, and all of it in {file} ({length} bytes), to search when you need something from it."
            ),
            format!("\n\n<earlier_conversation>\n[…]{last}</earlier_conversation>"),
        ),
        (false, false) => (
            format!(
                "is in {file} ({length} bytes). Before anything else read all of it, in parts if one read cuts it short."
            ),
            String::new(),
        ),
        (false, true) => (
            format!(
                "is in {file} ({length} bytes). It is long: before anything else read its last {READ_AT_ONCE} bytes, in parts, and search the rest when you need something from it."
            ),
            String::new(),
        ),
    };
    let what = if long {
        "the last part of what you both said above"
    } else {
        "what you both said above"
    };
    Afresh {
        note: format!(
            "Sandhill: your own record of this conversation {why}, so you start without your memory of it. What the user and you said {read} It leaves out the commands and code you ran, the files you read and the results you saw: look at those again when you need them, never guess them. Begin your answer with a sentence or two for the user, in plain words and in their language: what you know again, and what you no longer have. Then do what the message asks.{text}"
        ),
        said: format!(
            "{agent}'s own record of this conversation {which}, so {agent} starts anew here. Before it answers, it reads {what}. It no longer has the files, code and results it saw then, and looks at them again when it needs them."
        ),
    }
}

/// What an agent that started afresh is told, and the turn of the message it
/// was told with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Note {
    note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    told: Option<String>,
}

impl Note {
    pub(crate) fn keep(&self, terminal: &Path) -> Result<()> {
        crate::files::write_atomic(&terminal.join(NOTE), &serde_json::to_vec(self)?)
    }
}

/// Keeps what an agent that starts afresh is told with the next message, in
/// its terminal's folder. Whether the user is still to be told: not when
/// the last such start got no message.
pub(crate) fn keep_note(terminal: &Path, note: &str) -> Result<bool> {
    let before: Option<Note> = read_json(&terminal.join(NOTE));
    let note = note.to_string();
    Note { note, told: None }.keep(terminal)?;
    Ok(before.is_none_or(|before| before.told.is_some()))
}

/// What the agent is still to be told: it wasn't yet, or the message it was
/// told with has been taken out, and with it all that the agent knew.
pub(crate) fn note_kept(terminal: &Path) -> Option<String> {
    let Note { note, told } = read_json(&terminal.join(NOTE))?;
    let still = told.is_none_or(|turn| chat::taken_out(&chat::read(terminal, 0)).contains(&turn));
    still.then_some(note)
}

/// The message of `turn` told it.
pub(crate) fn note_told(terminal: &Path, turn: &str) -> Result<()> {
    let Some(mut note) = read_json::<Note>(&terminal.join(NOTE)) else {
        return Ok(());
    };
    note.told = Some(turn.to_string());
    note.keep(terminal)
}

/// The note for a version of the conversation in `terminal`, whose `chat` is
/// what came before the message it changes: to be told again when that was the
/// message that told it.
pub(crate) fn note_for_version(terminal: &Path, chat: &[Value]) -> Option<Note> {
    let mut note: Note = read_json(&terminal.join(NOTE))?;
    let has = |turn: &String| {
        (chat.iter()).any(|event| event["kind"] == "prompt" && event["turn"] == turn.as_str())
    };
    note.told = note.told.filter(has);
    Some(note)
}

/// Gets Codex's files ready for `thread`, with the `record` of it that the
/// project keeps and the name of Codex's file it copies. `None` when Codex
/// can go on.
fn codex_lost(
    codex: &Path,
    thread: &str,
    record: Option<(&Path, &str)>,
    created_ms: i64,
) -> Option<Lost> {
    let part = |name: &str| codex_files::part(name, thread);
    let record = record
        .filter(|(copy, _)| copy.is_file())
        .and_then(|(copy, name)| Some((copy, name, part(name)?)));
    let files = CodexFiles::of(codex);
    let Some(newest) = files.newest(thread) else {
        // Nothing of it is here: the record goes here if Codex can open it
        // with what is.
        let Some((copy, name, _)) =
            record.filter(|(copy, ..)| files.whole(copy, thread) == Whole::Yes)
        else {
            return Some(Lost::NotHere);
        };
        let day = day_of(name, created_ms);
        let file = codex.join("sessions").join(day).join(name);
        put_back(copy, &file);
        return (!file.is_file()).then_some(Lost::NotHere);
    };
    if let Some((copy, _, kept)) = record {
        match Some(kept).cmp(&part(&file_name(newest))) {
            // It went on elsewhere in a newer file. Codex knows this thread
            // here by its older one and doesn't look for another.
            Ordering::Greater => return Some(Lost::NotHere),
            Ordering::Equal if !codex_files::is_packed(newest) => put_back(copy, newest),
            _ => {}
        }
    }
    (files.whole(newest, thread) == Whole::No).then_some(Lost::Damaged)
}

fn runs_elsewhere(conversation: &Conversation, machine: &str, now: i64) -> bool {
    conversation.machine != machine
        && conversation
            .running_ms
            .is_some_and(|ms| now - ms < RUNNING_FOR_MS)
}

/// The agent's own copy of the conversation on this machine.
fn transcript(info: &TerminalInfo, homes: &Homes) -> Option<PathBuf> {
    let report = info.agent.as_ref();
    if let Some(path) = report.and_then(|r| r["transcript"].as_str()) {
        return Some(PathBuf::from(path));
    }
    let id = agents::resume_id(&info.kind, report)?;
    match info.kind.as_str() {
        CLAUDE => Some(claude_transcript(homes, Path::new(&info.cwd), &id)),
        CODEX => (CodexFiles::of(&homes.codex).newest(&id))
            .filter(|file| !codex_files::is_packed(file))
            .map(Path::to_path_buf),
        _ => None,
    }
}

/// The agent's file called `name`, if this machine has it.
fn record_here(info: &TerminalInfo, homes: &Homes, name: &str) -> Option<PathBuf> {
    let file = match info.kind.as_str() {
        CLAUDE => {
            let session = name.strip_suffix(".jsonl")?;
            claude_transcript(homes, Path::new(&info.cwd), session)
        }
        CODEX => CodexFiles::of(&homes.codex).named(name)?.to_path_buf(),
        _ => return None,
    };
    file.is_file().then_some(file)
}

/// Where Claude Code keeps a session started in `cwd`: in a folder named
/// after `cwd`, every character but letters and digits made a dash.
pub fn claude_transcript(homes: &Homes, cwd: &Path, session: &str) -> PathBuf {
    let folder: String = cwd
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    homes
        .claude
        .join("projects")
        .join(folder)
        .join(format!("{session}.jsonl"))
}

/// The `<year>/<month>/<day>` folder for a Codex file: from its name
/// (`rollout-2026-10-28T...`), else from `ms`.
fn day_of(name: &str, ms: i64) -> PathBuf {
    let date = name
        .strip_prefix("rollout-")
        .and_then(|rest| rest.get(..10));
    if let Some(date) = date
        && let [y, m, d] = date.split('-').collect::<Vec<_>>()[..]
        && [y, m, d]
            .iter()
            .all(|p| p.bytes().all(|b| b.is_ascii_digit()))
    {
        return PathBuf::from(y).join(m).join(d);
    }
    let (y, m, d) = crate::dates::utc_date(ms.div_euclid(crate::dates::DAY_MS));
    PathBuf::from(format!("{y:04}"))
        .join(format!("{m:02}"))
        .join(format!("{d:02}"))
}

/// Gives the agent's `file` what the project's `copy` of it has and it
/// doesn't: all of it when there is no such file, else what comes after its
/// end. What is there stays, also when it is something else.
fn put_back(copy: &Path, file: &Path) {
    let (have, kept) = (len(file), len(copy));
    let put = || -> Result<()> {
        if !file.exists() {
            if let Some(folder) = file.parent() {
                std::fs::create_dir_all(folder)?;
            }
            copy_atomic(copy, file)?;
        } else if agree(copy, file, 0, have)? {
            append(copy, file, have)?;
        }
        Ok(())
    };
    if have < kept
        && let Err(err) = put()
    {
        tracing::warn!("cannot put {} back: {err:#}", file.display());
    }
}

/// Copies the agent's file `source` to the project's folder for the
/// conversation. `same` is whether the copy there is of this very file, and
/// `old` the file it is of, if it is on this machine. A copy of something
/// that isn't here is set aside, not written over.
fn keep_record(
    source: &Path,
    dir: &Path,
    same: bool,
    old: impl FnOnce() -> Option<PathBuf>,
) -> Result<()> {
    /// Files only grow, so this much before the shorter one's end tells
    /// whether the other goes on from it.
    const END: u64 = 64 * 1024;
    let copy = dir.join(SESSION);
    if copy.is_file() {
        let (have, kept) = (len(source), len(&copy));
        let end = have.min(kept);
        if same && (have == kept || agree(source, &copy, end.saturating_sub(END), end)?) {
            // The fuller one stays.
            if have > kept {
                append(source, &copy, kept)?;
            }
            return Ok(());
        }
        let here = match old() {
            Some(old) => len(&old) >= kept && agree(&old, &copy, 0, kept)?,
            None => false,
        };
        if !here {
            let mut ms = modified_ms(&copy).unwrap_or_else(now_ms);
            let aside = |ms: i64| dir.join(format!("session-{ms}.jsonl"));
            while aside(ms).exists() {
                ms += 1;
            }
            std::fs::rename(&copy, aside(ms))?;
        }
    }
    copy_atomic(source, &copy)
}

/// Whether two files say the same in their bytes `from..to`.
fn agree(a: &Path, b: &Path, from: u64, to: u64) -> Result<bool> {
    let open = |path: &Path| -> Result<_> {
        let mut file = std::fs::File::open(path)?;
        file.seek(SeekFrom::Start(from))?;
        Ok(BufReader::new(file.take(to - from)))
    };
    let (mut a, mut b) = (open(a)?, open(b)?);
    loop {
        let (x, y) = (a.fill_buf()?, b.fill_buf()?);
        let length = x.len().min(y.len());
        if length == 0 || x[..length] != y[..length] {
            return Ok(x.is_empty() && y.is_empty());
        }
        a.consume(length);
        b.consume(length);
    }
}

/// The chat as text: what the user said and the agent's replies, without
/// its steps and the turns taken out. `None` when nothing was said.
fn earlier_text(chat: &Path) -> Option<String> {
    enum Said {
        User(String),
        Agent(BTreeMap<u64, String>),
    }
    let mut said: Vec<Said> = Vec::new();
    let mut replies: HashMap<String, usize> = HashMap::new();
    let text = std::fs::read_to_string(chat).unwrap_or_default();
    let entries: Vec<ChatEntry> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let gone = chat::taken_out(&entries);
    for entry in &entries {
        let event = &entry.event;
        if event["turn"].as_str().is_some_and(|t| gone.contains(t)) {
            continue;
        }
        match event["kind"].as_str() {
            Some("prompt") => said.push(Said::User(event["text"].as_str().unwrap_or("").into())),
            Some("text") => {
                let id = event["message"]
                    .as_str()
                    .map_or_else(|| format!("m{}", entry.seq), String::from);
                let at = *replies.entry(id).or_insert_with(|| {
                    said.push(Said::Agent(BTreeMap::new()));
                    said.len() - 1
                });
                if let Said::Agent(parts) = &mut said[at] {
                    let index = event["index"].as_u64().unwrap_or(parts.len() as u64);
                    parts.insert(index, event["text"].as_str().unwrap_or("").into());
                }
            }
            _ => {}
        }
    }
    if said.is_empty() {
        return None;
    }
    let mut out = String::from("# Earlier in this conversation\n");
    for item in said {
        let (who, text) = match item {
            Said::User(text) => ("The user", text),
            Said::Agent(parts) => ("You", parts.into_values().collect()),
        };
        out.push_str(&format!("\n## {who}\n\n{}\n", text.trim()));
    }
    Some(out)
}

fn len(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |m| m.len())
}

fn modified_ms(path: &Path) -> Option<i64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Appends what `from` has past byte `at` to `to`, which has `at` bytes.
fn append(from: &Path, to: &Path, at: u64) -> Result<()> {
    let mut source = std::fs::File::open(from)?;
    source.seek(SeekFrom::Start(at))?;
    let mut rest = Vec::new();
    source.read_to_end(&mut rest)?;
    let mut target = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(to)?;
    target.write_all(&rest)?;
    Ok(())
}

fn copy_atomic(from: &Path, to: &Path) -> Result<()> {
    crate::files::write_atomic(to, &std::fs::read(from)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chat as `Terminals` keeps it, with these events.
    fn chat_of(dir: &Path, events: &[Value]) {
        let lines =
            (events.iter().enumerate()).map(|(seq, event)| json!({"seq": seq, "event": event}));
        let lines: String = lines.map(|entry| format!("{entry}\n")).collect();
        std::fs::write(chat::path(dir), lines).unwrap();
    }

    #[test]
    fn an_agent_is_told_of_the_earlier_chat_until_it_has_it() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let prompt = |turn: &str| json!({"kind": "prompt", "turn": turn, "text": "Go on"});
        let revert = |turn: &str| json!({"kind": "revert", "turn": turn, "op": "op"});
        assert_eq!(note_kept(dir), None);
        assert!(keep_note(dir, "what was said").unwrap());
        // Started again before a message: the chat already says so.
        assert!(!keep_note(dir, "what was said").unwrap());
        let told = Some("what was said".to_string());
        assert_eq!(note_kept(dir), told);

        let chat = [prompt("old"), prompt("a"), prompt("b")];
        chat_of(dir, &chat);
        note_told(dir, "a").unwrap();
        assert_eq!(note_kept(dir), None);
        // A version has the message that told it, or is told itself.
        let version = |chat: &[Value]| note_for_version(dir, chat).unwrap().told;
        assert_eq!(version(&chat[..2]).as_deref(), Some("a"));
        assert_eq!(version(&chat[..1]), None);

        // Another message taken out, then the one that told it, and back:
        // Claude Code had forgotten the take-out.
        for (more, still) in [
            (revert("b"), None),
            (revert("a"), told.clone()),
            (json!({"kind": "returned", "ops": ["op"]}), None),
        ] {
            let chat: Vec<Value> = (chat::read(dir, 0).into_iter().map(|e| e.event))
                .chain([more.clone()])
                .collect();
            chat_of(dir, &chat);
            assert_eq!(note_kept(dir), still, "after {more}");
        }
        // A start afresh after that is told, in the chat too.
        assert!(keep_note(dir, "more was said").unwrap());
        assert_eq!(note_kept(dir).as_deref(), Some("more was said"));
    }

    #[test]
    fn codex_gets_the_chat_itself_and_the_end_of_a_long_one() {
        let info = |kind: &str| -> TerminalInfo {
            serde_json::from_value(json!({
                "id": "0a1b2c3d4e5f", "kind": kind, "title": "Codex", "cwd": "/lab",
                "created_ms": 1, "running": false, "end": 0,
            }))
            .unwrap()
        };
        let file = Path::new("/lab/.sandhill/agents/0a1b2c3d4e5f/earlier.md");
        let note = |kind: &str, text: &str| afresh(&info(kind), Lost::Damaged, file, text);
        let short = "## The user\n\nWhich genes?\n\n## You\n\nACTB.\n";
        // Three bytes a character: the cut falls inside one.
        let long = format!(
            "The first words. {}The last words.\n",
            "人类基因".repeat(20_000)
        );
        for (kind, text, all) in [(CODEX, short, true), (CODEX, &long, false)] {
            let Afresh { note, said } = note(kind, text);
            assert!(note.contains(&file.display().to_string()), "{note}");
            assert!(note.ends_with(&format!(
                "{}</earlier_conversation>",
                &text[text.len() - 15..]
            )));
            assert_eq!(note.contains(&text[..15]), all);
            assert_eq!(said.contains("the last part of"), !all, "{said}");
            assert!(note.len() < READ_AT_ONCE + 2_000, "{}", note.len());
        }
        // Claude Code reads the file.
        for text in [short, &long] {
            let Afresh { note, .. } = note(CLAUDE, text);
            assert!(note.contains(&file.display().to_string()), "{note}");
            assert!(note.len() < 2_000 && !note.contains("earlier_conversation"));
        }
    }

    #[test]
    fn claude_names_a_session_folder_after_its_path() {
        let homes = Homes {
            claude: "/h/.claude".into(),
            codex: "/h/.codex".into(),
        };
        assert_eq!(
            claude_transcript(&homes, Path::new("/Volumes/Lab Drive/rna_seq.v2"), "5f3c"),
            Path::new("/h/.claude/projects/-Volumes-Lab-Drive-rna-seq-v2/5f3c.jsonl")
        );
    }

    #[test]
    fn utc_dates_for_codex_folders() {
        assert_eq!(
            day_of("rollout-2026-10-28T19-25-13-0199.jsonl", 0),
            Path::new("2026/10/28")
        );
        // 2026-10-28T12:00Z
        assert_eq!(
            day_of("thread.jsonl", 1_793_188_800_000),
            Path::new("2026/10/28")
        );
        for (ms, date) in [
            (i64::MIN, "-292275055/05/16"),
            (-62_167_305_600_000, "-001/12/31"),
            (-2_203_891_200_001, "1900/02/28"),
            (-2_203_891_200_000, "1900/03/01"),
            (-1, "1969/12/31"),
            (0, "1970/01/01"),
            (946_684_799_999, "1999/12/31"),
            (946_684_800_000, "2000/01/01"),
            (951_782_400_000, "2000/02/29"),
            (951_868_800_000, "2000/03/01"),
            (253_402_300_800_000, "10000/01/01"),
            (i64::MAX, "292278994/08/17"),
        ] {
            assert_eq!(day_of("thread.jsonl", ms), Path::new(date), "{ms}");
        }
    }

    #[test]
    fn the_earlier_chat_reads_as_text() {
        let dir = tempfile::tempdir().unwrap();
        let chat = dir.path().join(CHAT);
        let lines = [
            json!({"seq": 0, "event": {"kind": "prompt", "text": "Which genes?"}}),
            json!({"seq": 1, "event": {"kind": "step", "tool": "Bash"}}),
            json!({"seq": 2, "event": {"kind": "text", "message": "m", "index": 1, "text": "and GAPDH."}}),
            json!({"seq": 3, "event": {"kind": "text", "message": "m", "index": 0, "text": "ACTB "}}),
            // Taken out by the user: the agent isn't told of it again.
            json!({"seq": 4, "event": {"kind": "prompt", "turn": "t2", "text": "And in mouse?"}}),
            json!({"seq": 5, "event": {"kind": "text", "turn": "t2", "message": "n", "text": "Actb."}}),
            json!({"seq": 6, "event": {"kind": "revert", "turn": "t2"}}),
        ];
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(&chat, text).unwrap();
        assert_eq!(
            earlier_text(&chat).as_deref(),
            Some(
                "# Earlier in this conversation\n\n## The user\n\nWhich genes?\n\n## You\n\nACTB and GAPDH.\n"
            )
        );
        std::fs::write(&chat, format!("{}\n", lines[1])).unwrap();
        assert_eq!(earlier_text(&chat), None);
    }
}
