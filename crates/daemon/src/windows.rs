//! What project windows tell the daemon about the user, and what the daemon
//! asks them. Each window says where the user is (the file, cell and
//! selection) and which files it has open. Agents read the place with
//! `get_focus`; their edits to a file a window has open go through that
//! window, so they land in the editor (and its undo history) rather than
//! under it.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Result, anyhow};
use sandhill_proto::{
    AppRequest, Focus, GUIDE_CARD_ROWS, GuideChangeRow, GuideRunCard, ServerMessage,
};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};

use crate::journal::now_ms;

/// How long a window may take to make an edit before the agent hears it
/// didn't answer. Running the cell comes after the answer.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(20);

type Answer = std::result::Result<Value, String>;

/// Why a window gave no answer.
#[derive(Debug)]
pub enum Unanswered {
    /// It closed first.
    Closed,
    /// It took too long.
    Late,
    /// It answered with this error.
    Said(String),
}

pub struct Windows {
    /// The latest place per project, kept after its window goes.
    focus: Mutex<HashMap<String, Focus>>,
    /// Per connection: where to send it messages, and the files each of its
    /// project windows has open.
    connections: Mutex<HashMap<u64, Connection>>,
    /// The connections that follow the device's runs. They have no project
    /// open by it.
    followers: Mutex<HashMap<u64, mpsc::UnboundedSender<ServerMessage>>>,
    /// The connections that have spoken for an agent. None of them is ever
    /// the analyst's.
    agents: Mutex<HashSet<u64>>,
    pending: Mutex<HashMap<u64, Waiting>>,
    next_request: AtomicU64,
}

impl Default for Windows {
    fn default() -> Self {
        // From the time, so that no number of an earlier daemon, which a
        // window or an approved card may still name, comes again.
        let first = u64::try_from(now_ms()).unwrap_or_default() * 1000;
        Self {
            focus: Mutex::default(),
            connections: Mutex::default(),
            followers: Mutex::default(),
            agents: Mutex::default(),
            pending: Mutex::default(),
            next_request: AtomicU64::new(first),
        }
    }
}

/// Who waits for an answer.
struct Waiting {
    answer: oneshot::Sender<Answer>,
    /// The agent that asked for a Guide run, which the daemon answers. Any
    /// other answer is a window's.
    caller: Option<Caller>,
}

/// The agent waiting for a Guide run, which can stop waiting long before
/// the analyst answers or the step ends.
#[derive(Clone, Debug)]
pub struct Caller {
    /// Its own connection: once that closes, nobody waits.
    pub connection: u64,
    pub conversation: String,
    /// The `seq` the conversation's next entry had when it asked
    /// (`terminal::late::turn_over`).
    pub asked: u64,
}

const LATE: &str = "The wait ended. If the analyst answers the Run card later, Sandhill will send the result with their next message.";

struct Connection {
    out: mpsc::UnboundedSender<ServerMessage>,
    projects: HashMap<String, WindowFocus>,
    /// Those its window has closed: what it still asked for them came late.
    closed: HashSet<String>,
    /// The number of the analysis that each project had as its window
    /// opened it (`crate::quick::number`).
    numbers: HashMap<String, String>,
}

impl Connection {
    fn new(out: &mpsc::UnboundedSender<ServerMessage>) -> Self {
        Self {
            out: out.clone(),
            projects: HashMap::new(),
            closed: HashSet::new(),
            numbers: HashMap::new(),
        }
    }
}

#[derive(Default)]
struct WindowFocus {
    open: Vec<PathBuf>,
    /// Quarto documents in tabs behind the one in front.
    behind: Vec<PathBuf>,
    /// The document in front is a Quarto page (`Focus::page`).
    page: bool,
    explore: bool,
}

/// How the windows have a document.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// In front, in this many of them.
    pub open: usize,
    /// In a tab behind another, in this many.
    pub behind: usize,
    /// In front as a Quarto page, which answers for itself.
    pub page: bool,
}

impl Windows {
    pub fn set_focus(
        &self,
        connection: u64,
        out: &mpsc::UnboundedSender<ServerMessage>,
        project: String,
        mut focus: Focus,
    ) {
        focus.ts_ms = now_ms();
        let paths = |all: &[String]| all.iter().map(|p| normalize(Path::new(p))).collect();
        let said = WindowFocus {
            open: paths(&focus.open),
            behind: paths(&focus.behind),
            page: focus.page,
            explore: focus.explore,
        };
        let mut connections = self.connections.lock().unwrap();
        let window = connections
            .entry(connection)
            .or_insert_with(|| Connection::new(out));
        if !window.closed.contains(&project) && !self.is_agents(connection) {
            window.projects.insert(project.clone(), said);
        }
        drop(connections);
        self.focus.lock().unwrap().insert(project, focus);
    }

    /// The window on `connection` has `project` open, which it may not have
    /// said with its focus yet; `false` when it has closed it since, and for
    /// an agent, which is no window.
    pub fn opened(
        &self,
        connection: u64,
        out: &mpsc::UnboundedSender<ServerMessage>,
        project: &str,
    ) -> bool {
        let mut connections = self.connections.lock().unwrap();
        let window = connections
            .entry(connection)
            .or_insert_with(|| Connection::new(out));
        if window.closed.contains(project) || self.is_agents(connection) {
            return false;
        }
        window.projects.entry(project.to_owned()).or_default();
        true
    }

    /// The window on `connection` reads the analysis `number` in `project`
    /// as it opens it.
    pub fn reads(&self, connection: u64, project: &str, number: Option<String>) {
        let mut connections = self.connections.lock().unwrap();
        if let (Some(window), Some(number)) = (connections.get_mut(&connection), number) {
            window.numbers.insert(project.to_owned(), number);
        }
    }

    /// The analysis that the window on `connection` has open there.
    pub fn number(&self, connection: u64, project: &str) -> Option<String> {
        let connections = self.connections.lock().unwrap();
        connections.get(&connection)?.numbers.get(project).cloned()
    }

    /// The window on `connection` has closed `project`.
    pub fn closed(
        &self,
        connection: u64,
        out: &mpsc::UnboundedSender<ServerMessage>,
        project: &str,
    ) {
        let mut connections = self.connections.lock().unwrap();
        let window = connections
            .entry(connection)
            .or_insert_with(|| Connection::new(out));
        window.projects.remove(project);
        window.numbers.remove(project);
        window.closed.insert(project.to_owned());
    }

    pub fn has_closed(&self, connection: u64, project: &str) -> bool {
        let connections = self.connections.lock().unwrap();
        connections
            .get(&connection)
            .is_some_and(|c| c.closed.contains(project))
    }

    /// Whether any window has `project` open, on this Mac or another.
    pub fn open(&self, project: &str) -> bool {
        let connections = self.connections.lock().unwrap();
        connections
            .values()
            .any(|c| c.projects.contains_key(project))
    }

    pub fn focus(&self, project: &str) -> Option<Focus> {
        self.focus.lock().unwrap().get(project).cloned()
    }

    /// After an agent added a cell to `file`: the user's place there moves
    /// to it, as the window's cursor does, so the agent's next cell goes
    /// below this one rather than above it.
    pub fn moved_to(&self, file: &Path, cell: &str) {
        let file = normalize(file);
        for focus in self.focus.lock().unwrap().values_mut() {
            if focus.file.as_deref().map(|f| normalize(Path::new(f))) == Some(file.clone()) {
                focus.cell = (!cell.is_empty()).then(|| cell.to_string());
                focus.line = None;
                focus.selection = None;
            }
        }
    }

    /// Forgets a connection's windows, whose place is kept, and what an
    /// agent on it waited for.
    pub fn disconnected(&self, connection: u64) {
        self.connections.lock().unwrap().remove(&connection);
        self.followers.lock().unwrap().remove(&connection);
        self.agents.lock().unwrap().remove(&connection);
        let mut pending = self.pending.lock().unwrap();
        pending.retain(|_, waiting| {
            let caller = waiting.caller.as_ref();
            caller.is_none_or(|caller| caller.connection != connection)
        });
    }

    /// An agent's tools speak on `connection`, so no window is there,
    /// whatever else it has asked for.
    pub fn speaks_for_agent(&self, connection: u64) {
        let mut connections = self.connections.lock().unwrap();
        self.agents.lock().unwrap().insert(connection);
        if let Some(window) = connections.get_mut(&connection) {
            window.projects.clear();
        }
    }

    /// Whether an agent has spoken on `connection`.
    pub fn is_agents(&self, connection: u64) -> bool {
        self.agents.lock().unwrap().contains(&connection)
    }

    /// Whether Run and Don't Run on a card in `project` are taken from
    /// `connection`: a window has the project open there, and it never spoke
    /// for an agent.
    pub fn decides(&self, connection: u64, project: &str) -> bool {
        let connections = self.connections.lock().unwrap();
        let open = connections.get(&connection);
        open.is_some_and(|window| window.projects.contains_key(project))
            && !self.is_agents(connection)
    }

    /// Asks the window that has `file` open (preferring `project`'s window)
    /// to run `method`. `None` when no window has it open.
    pub async fn ask(
        &self,
        file: &Path,
        project: Option<&str>,
        method: &str,
        params: Value,
    ) -> Option<Result<Value>> {
        let (window, out) = self.window_with(file, project)?;
        let answer = self
            .ask_on(&out, window, method, params, ANSWER_TIMEOUT)
            .await?;
        Some(answer.map_err(|err| said_by(err, file)))
    }

    /// The step open in the Guide of a window that has `project` open now.
    pub fn guide_step(&self, project: &str) -> Option<sandhill_proto::GuidedStepId> {
        self.open(project)
            .then(|| self.focus(project)?.guide_step)
            .flatten()
    }

    /// Tells every window that has `project` open, without waiting for an
    /// answer: a suggestion was kept, so its Guide reads them again.
    pub fn tell(&self, project: &str, method: &str, params: Value) {
        let outs: Vec<_> = self
            .connections
            .lock()
            .unwrap()
            .values()
            .filter(|c| c.projects.contains_key(project))
            .map(|c| c.out.clone())
            .collect();
        self.say(outs, project, method, params);
    }

    /// From now on `connection` is told of every project's runs
    /// ([`Self::tell_followers`]).
    pub fn follow(&self, connection: u64, out: &mpsc::UnboundedSender<ServerMessage>) {
        let mut followers = self.followers.lock().unwrap();
        followers.insert(connection, out.clone());
    }

    pub fn tell_followers(&self, project: &str, method: &str, params: Value) {
        let outs = self.followers.lock().unwrap().values().cloned().collect();
        self.say(outs, project, method, params);
    }

    fn say(
        &self,
        outs: Vec<mpsc::UnboundedSender<ServerMessage>>,
        project: &str,
        method: &str,
        params: Value,
    ) {
        for out in outs {
            let id = self.next_request.fetch_add(1, Ordering::Relaxed) + 1;
            let _ = out.send(ServerMessage::Request {
                request: AppRequest {
                    id,
                    project: project.to_string(),
                    method: method.into(),
                    params: params.clone(),
                },
            });
        }
    }

    /// Only the Explore window for this session can read or change its card.
    pub async fn ask_explore(
        &self,
        project: String,
        method: &str,
        params: Value,
        wait: Duration,
    ) -> Result<Value> {
        let out = self.connections.lock().unwrap().values().find_map(|c| {
            c.projects
                .get(&project)
                .filter(|focus| focus.explore)
                .map(|_| c.out.clone())
        });
        let Some(out) = out else {
            return Err(anyhow!("Open this session in Explore a Table first."));
        };
        match self.ask_on(&out, project, method, params, wait).await {
            Some(Ok(value)) => Ok(value),
            Some(Err(Unanswered::Said(message))) => Err(anyhow!("{message}")),
            Some(Err(Unanswered::Late)) => Err(anyhow!("The Explore window didn't answer.")),
            Some(Err(Unanswered::Closed)) | None => {
                Err(anyhow!("Open this session in Explore a Table first."))
            }
        }
    }

    /// What `card` changes in the choices that a window of `project` shows,
    /// or why its Guide takes no request now. `None` with no window there.
    pub async fn card_rows(
        &self,
        project: &str,
        card: &GuideRunCard,
    ) -> Result<Option<Vec<GuideChangeRow>>> {
        let out = self.connections.lock().unwrap().values().find_map(|c| {
            let shows = c.projects.get(project).filter(|focus| focus.explore);
            shows.map(|_| c.out.clone())
        });
        let Some(out) = out else {
            return Ok(None);
        };
        let params = serde_json::to_value(card)?;
        let asked = self.ask_on(
            &out,
            project.to_owned(),
            GUIDE_CARD_ROWS,
            params,
            ANSWER_TIMEOUT,
        );
        match asked.await {
            Some(Ok(rows)) => Ok(Some(serde_json::from_value(rows)?)),
            Some(Err(Unanswered::Said(why))) => Err(anyhow!("{why}")),
            Some(Err(Unanswered::Late)) => Err(anyhow!("The Sandhill window didn't answer.")),
            Some(Err(Unanswered::Closed)) | None => Ok(None),
        }
    }

    /// From here on `caller` waits for what comes of its Guide run: the
    /// number that its answer names, and where that comes.
    pub fn waits(&self, caller: Caller) -> (u64, oneshot::Receiver<Answer>) {
        let id = self.next_request.fetch_add(1, Ordering::Relaxed) + 1;
        let (answer, comes) = oneshot::channel();
        let caller = Some(caller);
        let waiting = Waiting { answer, caller };
        self.pending.lock().unwrap().insert(id, waiting);
        (id, comes)
    }

    /// The answer to the Guide run `id`, for as long as its agent may wait.
    pub async fn waited(
        &self,
        id: u64,
        comes: oneshot::Receiver<Answer>,
        wait: Duration,
    ) -> Result<Value> {
        let answer = tokio::time::timeout(wait, comes).await;
        self.pending.lock().unwrap().remove(&id);
        match answer {
            Ok(Ok(answer)) => answer.map_err(|why| anyhow!("{why}")),
            _ => Err(anyhow!(LATE)),
        }
    }

    /// Asks the `project` window of the connection that `out` sends to;
    /// `None` when it has gone.
    pub(crate) async fn ask_on(
        &self,
        out: &mpsc::UnboundedSender<ServerMessage>,
        project: String,
        method: &str,
        params: Value,
        wait: Duration,
    ) -> Option<std::result::Result<Value, Unanswered>> {
        let id = self.next_request.fetch_add(1, Ordering::Relaxed) + 1;
        let (answer, rx) = oneshot::channel();
        let waiting = Waiting {
            answer,
            caller: None,
        };
        self.pending.lock().unwrap().insert(id, waiting);
        let request = AppRequest {
            id,
            project,
            method: method.into(),
            params,
        };
        if out.send(ServerMessage::Request { request }).is_err() {
            self.pending.lock().unwrap().remove(&id);
            return None;
        }
        let answer = tokio::select! {
            reply = tokio::time::timeout(wait, rx) => match reply {
                Ok(Ok(Ok(value))) => Ok(value),
                Ok(Ok(Err(message))) => Err(Unanswered::Said(message)),
                Ok(Err(_)) => Err(Unanswered::Closed),
                Err(_) => Err(Unanswered::Late),
            },
            _ = out.closed() => Err(Unanswered::Closed),
        };
        self.pending.lock().unwrap().remove(&id);
        Some(answer)
    }

    /// A window's answer to what it was asked. An agent's Guide run isn't:
    /// the daemon alone answers that.
    pub fn answer(&self, id: u64, answer: Answer) -> bool {
        self.gives(id, answer, false)
    }

    fn gives(&self, id: u64, answer: Answer, to_agent: bool) -> bool {
        let mut pending = self.pending.lock().unwrap();
        let there = pending.get(&id);
        if there.is_none_or(|waiting| waiting.caller.is_some() != to_agent) {
            return false;
        }
        let waiting = pending.remove(&id);
        waiting.is_some_and(|waiting| waiting.answer.send(answer).is_ok())
    }

    /// When `conversation` asked for the Guide run `id`, while its agent
    /// waits for it (`Caller::asked`).
    pub fn asked(&self, id: u64, conversation: &str) -> Option<u64> {
        let pending = self.pending.lock().unwrap();
        let caller = pending.get(&id)?.caller.as_ref()?;
        (caller.conversation == conversation).then_some(caller.asked)
    }

    /// Answers a Guide run, or lets its call go when nobody waits for it
    /// any more (not `waits`). Whether the agent got the result.
    pub fn answer_run(&self, id: u64, waits: bool, result: Value) -> bool {
        let answer = if waits { Ok(result) } else { Err(LATE.into()) };
        self.gives(id, answer, true) && waits
    }

    /// The call `id` for a Guide run ends without an answer, for `why`.
    pub fn refuse_run(&self, id: u64, why: &str) {
        self.gives(id, Err(why.into()), true);
    }

    pub fn holding(&self, file: &Path) -> Held {
        let file = normalize(file);
        let connections = self.connections.lock().unwrap();
        let mut held = Held::default();
        for window in connections.values().flat_map(|c| c.projects.values()) {
            if window.open.contains(&file) {
                held.open += 1;
                held.page |= window.page;
            } else if window.behind.contains(&file) {
                held.behind += 1;
            }
        }
        held
    }

    /// Asks a window that has the Quarto document `file` open, as a page in
    /// front or in a tab behind, what its chunks are now. `None` when none
    /// has: the file is what there is.
    pub async fn read_chunks(&self, file: &Path) -> Option<Result<Value>> {
        let name = normalize(file);
        let (window, out) = {
            let connections = self.connections.lock().unwrap();
            let has = |window: &WindowFocus, front: bool| match front {
                true => window.page && window.open.contains(&name),
                false => window.behind.contains(&name),
            };
            let find = |front: bool| {
                connections.values().find_map(|connection| {
                    let mut all = connection.projects.iter();
                    let (project, _) = all.find(|(_, window)| has(window, front))?;
                    Some((project.clone(), connection.out.clone()))
                })
            };
            find(true).or_else(|| find(false))?
        };
        let params = serde_json::json!({"file": name.to_string_lossy()});
        let answer = self
            .ask_on(&out, window, "read_chunks", params, ANSWER_TIMEOUT)
            .await?;
        Some(answer.map_err(|err| said_by(err, file)))
    }

    fn window_with(
        &self,
        file: &Path,
        project: Option<&str>,
    ) -> Option<(String, mpsc::UnboundedSender<ServerMessage>)> {
        let file = normalize(file);
        let connections = self.connections.lock().unwrap();
        let mut found = None;
        for connection in connections.values() {
            for (window, focus) in &connection.projects {
                if !focus.open.contains(&file) {
                    continue;
                }
                if project == Some(window.as_str()) {
                    return Some((window.clone(), connection.out.clone()));
                }
                found.get_or_insert_with(|| (window.clone(), connection.out.clone()));
            }
        }
        found
    }
}

/// What an agent is told when the window with `file` gave no answer.
fn said_by(why: Unanswered, file: &Path) -> anyhow::Error {
    match why {
        Unanswered::Closed => anyhow!("the Sandhill window closed before it answered"),
        Unanswered::Late => anyhow!(
            "the Sandhill window with {} open didn't answer",
            file.display()
        ),
        Unanswered::Said(message) => anyhow!("{message}"),
    }
}

/// `a/./b/../c` as `a/c`, without touching the file system.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::strategy::Strategy;
    use serde_json::json;

    #[tokio::test]
    async fn edits_go_to_the_window_with_the_file_open() {
        let windows = std::sync::Arc::new(Windows::default());
        let (out, mut messages) = mpsc::unbounded_channel();
        let focus = Focus {
            file: Some("/p/a.qmd".into()),
            cell: Some("qc".into()),
            open: vec!["/p/a.qmd".into()],
            ..Focus::default()
        };
        windows.set_focus(1, &out, "/p".into(), focus);
        assert_eq!(windows.focus("/p").unwrap().cell.as_deref(), Some("qc"));
        assert!(windows.focus("/p").unwrap().ts_ms > 0);

        // A file no window has open is left to the daemon.
        assert!(
            windows
                .ask(Path::new("/p/b.qmd"), None, "add_cell", json!({}))
                .await
                .is_none()
        );

        let asking = tokio::spawn({
            let windows = windows.clone();
            async move {
                windows
                    .ask(
                        Path::new("/p/./x/../a.qmd"),
                        Some("/p"),
                        "add_cell",
                        json!({"code": "1"}),
                    )
                    .await
            }
        });
        let Some(ServerMessage::Request { request }) = messages.recv().await else {
            panic!("no request");
        };
        assert_eq!(request.project, "/p");
        assert_eq!(request.method, "add_cell");
        windows.answer(request.id, Ok(json!({"cell_id": "chunk-2"})));
        let answer = asking.await.unwrap().unwrap().unwrap();
        assert_eq!(answer["cell_id"], "chunk-2");

        windows.moved_to(Path::new("/p/a.qmd"), "chunk-2");
        assert_eq!(
            windows.focus("/p").unwrap().cell.as_deref(),
            Some("chunk-2")
        );

        // Once the window's connection goes, the place stays but edits don't
        // go to it.
        windows.disconnected(1);
        assert!(windows.focus("/p").is_some());
        assert!(
            windows
                .ask(Path::new("/p/a.qmd"), None, "add_cell", json!({}))
                .await
                .is_none()
        );
    }

    /// What becomes of one run request in the window.
    #[derive(Clone, Copy, Debug)]
    enum Fate {
        /// Answered this many times over.
        Answered(u8),
        /// Answered only after the agent's wait ended.
        Late,
        /// The agent gave the call up, or quit: its connection closed.
        GaveUp,
        /// Its turn ended, but the call stayed open.
        TurnOver,
        /// The window closed on its card: the daemon answers all the same.
        Closed,
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig {
            cases: 48, ..Default::default()
        })]

        /// Of any number of run requests, each is answered at most once,
        /// and only to the conversation that asked: a second answer, one
        /// after the agent stopped waiting, however it did, and one that a
        /// window gives reach nobody, so the result is kept for the next
        /// message (`docs/design/ai-guide-plan.md`, B1).
        #[test]
        fn a_run_request_is_answered_at_most_once(
            fates in proptest::collection::vec(
                proptest::prop_oneof![
                    (1..4u8).prop_map(Fate::Answered),
                    proptest::strategy::Just(Fate::Late),
                    proptest::strategy::Just(Fate::GaveUp),
                    proptest::strategy::Just(Fate::TurnOver),
                    proptest::strategy::Just(Fate::Closed),
                ],
                1..5,
            ),
        ) {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    for fate in fates {
                        let windows = std::sync::Arc::new(Windows::default());
                        let (out, _messages) = mpsc::unbounded_channel();
                        let focus = Focus { explore: true, ..Focus::default() };
                        windows.set_focus(1, &out, "/p".into(), focus);
                        let wait = match fate {
                            Fate::Late => Duration::from_millis(2),
                            _ => Duration::from_secs(60),
                        };
                        let (id, comes) = windows.waits(Caller {
                            connection: 2,
                            conversation: "one".into(),
                            asked: 7,
                        });
                        let asking = tokio::spawn({
                            let windows = windows.clone();
                            async move { windows.waited(id, comes, wait).await }
                        });
                        assert!(!windows.answer(id, Ok(json!({"answer": "a window's"}))));
                        let give = |n: u8, waits| {
                            windows.asked(id, "one").is_some()
                                && windows.answer_run(id, waits, json!({"answer": n}))
                        };
                        let answer = |n| give(n, true);
                        assert_eq!(windows.asked(id, "another"), None);
                        // Another agent that goes changes nothing.
                        windows.disconnected(3);
                        match fate {
                            Fate::Answered(times) => {
                                for n in 0..times {
                                    assert_eq!(answer(n), n == 0);
                                }
                                assert_eq!(asking.await.unwrap().unwrap()["answer"], 0);
                            }
                            Fate::Late => {
                                let said = asking.await.unwrap().unwrap_err().to_string();
                                assert!(said.contains("with their next message"), "{said}");
                                assert!(!answer(0));
                            }
                            Fate::GaveUp => {
                                windows.disconnected(2);
                                assert!(!answer(0));
                                assert!(asking.await.unwrap().is_err());
                            }
                            Fate::TurnOver => {
                                assert!(!give(0, false));
                                let said = asking.await.unwrap().unwrap_err().to_string();
                                assert!(said.contains("with their next message"), "{said}");
                                assert!(!answer(1));
                            }
                            Fate::Closed => {
                                windows.disconnected(1);
                                tokio::task::yield_now().await;
                                assert!(answer(0));
                                assert!(!answer(1));
                                assert_eq!(asking.await.unwrap().unwrap()["answer"], 0);
                            }
                        }
                    }
                });
        }
    }
}
