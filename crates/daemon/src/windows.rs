//! What project windows tell the daemon about the user, and what the daemon
//! asks them. Each window says where the user is (the file, cell and
//! selection) and which files it has open. Agents read the place with
//! `get_focus`; their edits to a file a window has open go through that
//! window, so they land in the editor (and its undo history) rather than
//! under it.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Result, anyhow};
use sandhill_proto::{AppRequest, Focus, ServerMessage};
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

#[derive(Default)]
pub struct Windows {
    /// The latest place per project, kept after its window goes.
    focus: Mutex<HashMap<String, Focus>>,
    /// Per connection: where to send it messages, and the files each of its
    /// project windows has open.
    connections: Mutex<HashMap<u64, Connection>>,
    pending: Mutex<HashMap<u64, oneshot::Sender<Answer>>>,
    next_request: AtomicU64,
}

struct Connection {
    out: mpsc::UnboundedSender<ServerMessage>,
    projects: HashMap<String, WindowFocus>,
}

struct WindowFocus {
    open: Vec<PathBuf>,
    explore: bool,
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
        let open = focus.open.iter().map(|p| normalize(Path::new(p))).collect();
        let explore = focus.explore;
        self.connections
            .lock()
            .unwrap()
            .entry(connection)
            .or_insert_with(|| Connection {
                out: out.clone(),
                projects: HashMap::new(),
            })
            .projects
            .insert(project.clone(), WindowFocus { open, explore });
        self.focus.lock().unwrap().insert(project, focus);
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

    /// Forgets a connection's windows. Their place is kept.
    pub fn disconnected(&self, connection: u64) {
        self.connections.lock().unwrap().remove(&connection);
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
        Some(answer.map_err(|err| match err {
            Unanswered::Closed => anyhow!("the Sandhill window closed before it answered"),
            Unanswered::Late => anyhow!(
                "the Sandhill window with {} open didn't answer",
                file.display()
            ),
            Unanswered::Said(message) => anyhow!("{message}"),
        }))
    }

    /// The step open in the Guide of a window that has `project` open now.
    pub fn guide_step(&self, project: &str) -> Option<sandhill_proto::GuidedStepId> {
        let open = self
            .connections
            .lock()
            .unwrap()
            .values()
            .any(|c| c.projects.contains_key(project));
        open.then(|| self.focus(project)?.guide_step).flatten()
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

    pub async fn ask_guide(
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
        let closed = || anyhow!("Open this analysis in Sandhill first.");
        let out = out.ok_or_else(closed)?;
        match self.ask_on(&out, project, method, params, wait).await {
            Some(Ok(value)) => Ok(value),
            Some(Err(Unanswered::Said(reason))) => Err(anyhow!("{reason}")),
            Some(Err(Unanswered::Late)) => Err(anyhow!(
                "The wait ended. The Run card is still in the Guide. If the analyst runs it later, Sandhill will send the result with their next message."
            )),
            Some(Err(Unanswered::Closed)) | None => Err(closed()),
        }
    }

    /// Asks the `project` window of the connection that `out` sends to;
    /// `None` when it has gone.
    pub async fn ask_on(
        &self,
        out: &mpsc::UnboundedSender<ServerMessage>,
        project: String,
        method: &str,
        params: Value,
        wait: Duration,
    ) -> Option<std::result::Result<Value, Unanswered>> {
        let id = self.next_request.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, tx);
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

    pub fn answer(&self, id: u64, answer: Answer) -> bool {
        self.pending
            .lock()
            .unwrap()
            .remove(&id)
            .is_some_and(|tx| tx.send(answer).is_ok())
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
        /// The window closed on its card.
        Closed,
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig {
            cases: 48, ..Default::default()
        })]

        /// Of any number of run requests, each is answered at most once:
        /// a second answer, one after the wait and one after the window
        /// closed are refused, so the app keeps the result for the next
        /// message (`docs/design/ai-guide-plan.md`, B1).
        #[test]
        fn a_run_request_is_answered_at_most_once(
            fates in proptest::collection::vec(
                proptest::prop_oneof![
                    (1..4u8).prop_map(Fate::Answered),
                    proptest::strategy::Just(Fate::Late),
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
                        let (out, mut messages) = mpsc::unbounded_channel();
                        let focus = Focus { explore: true, ..Focus::default() };
                        windows.set_focus(1, &out, "/p".into(), focus);
                        drop(out);
                        let wait = match fate {
                            Fate::Late => Duration::from_millis(2),
                            _ => Duration::from_secs(60),
                        };
                        let asking = tokio::spawn({
                            let windows = windows.clone();
                            async move {
                                windows.ask_guide("/p".into(), "guide_run", json!({}), wait).await
                            }
                        });
                        let Some(ServerMessage::Request { request }) = messages.recv().await else {
                            panic!("no request");
                        };
                        let answer = |n: u8| windows.answer(request.id, Ok(json!({"answer": n})));
                        match fate {
                            Fate::Answered(times) => {
                                for n in 0..times {
                                    assert_eq!(answer(n), n == 0);
                                }
                                assert_eq!(asking.await.unwrap().unwrap()["answer"], 0);
                            }
                            Fate::Late => {
                                let said = asking.await.unwrap().unwrap_err().to_string();
                                assert!(said.contains("still in the Guide"), "{said}");
                                assert!(!answer(0));
                            }
                            Fate::Closed => {
                                drop(messages);
                                assert!(asking.await.unwrap().is_err());
                                assert!(!answer(0));
                            }
                        }
                    }
                });
        }
    }
}
