//! The R or Python that a Guide or an explored table starts for itself
//! (Juanjose, 2026-12-23, Q1802 B, `docs/design/done/guide-background-plan.md`,
//! section 6). It is marked in the journal, and only a marked one ever ends
//! by itself: once no window has its project open, when nobody but Sandhill
//! ran anything in it and nothing runs. A notebook's, a script's, and one
//! that an older Sandhill started have no mark.

use anyhow::ensure;
use sandhill_proto::{SessionInfo, SessionStatus};

use super::*;
use crate::journal;
use crate::quick::number;

#[derive(Default)]
pub(super) struct GuideSessions {
    /// One start or closing at a time in each project, so that two starts
    /// make one session, and closing waits for a start and ends its session.
    turns: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Sessions being ended, which a project opened again doesn't take.
    ending: Mutex<HashSet<String>>,
}

impl GuideSessions {
    pub(super) fn turn(&self, project: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut turns = self.turns.lock().unwrap();
        turns.entry(project.to_owned()).or_default().clone()
    }
}

/// Which of `sessions` end now that a window has closed `project`. `open`:
/// another window still has it. `scratch`: an explored table that isn't
/// kept, whose folder goes too.
fn ending<'a>(
    sessions: &'a [SessionInfo],
    project: &str,
    open: bool,
    scratch: bool,
    busy: impl Fn(&SessionInfo) -> bool,
) -> Vec<&'a SessionInfo> {
    sessions
        .iter()
        .filter(|s| !open && s.status != SessionStatus::Ended)
        .filter(|s| s.project.as_deref() == Some(project))
        .filter(|s| scratch || s.guide && !s.used && !busy(s))
        .collect()
}

impl Daemon {
    fn project_sessions(&self, project: &str) -> Result<Vec<SessionInfo>> {
        let records = self.journal.sessions()?;
        let infos = records
            .iter()
            .filter(|r| r.status != SessionStatus::Ended && r.project.as_deref() == Some(project))
            .map(|r| self.journal.session_info(r));
        Ok(infos.collect::<journal::Result<_>>()?)
    }

    pub(super) async fn guide_session(
        &self,
        project: String,
        kernel: String,
        connection: u64,
        out: &mpsc::UnboundedSender<ServerMessage>,
    ) -> Result<Value> {
        const CLOSED: &str = "The project was closed.";
        let project = projects::normalize(&project)?;
        let turn = self.guide_sessions.turn(&project);
        let _turn = turn.lock().await;
        ensure!(self.windows.opened(connection, out, &project), CLOSED);
        self.settle_place(&project).await;
        self.guides_own(&project, kernel).await
    }

    /// The Guide's own session in `kernel` for the analysis at `project`,
    /// started if it isn't there. Its caller has the project's turn.
    pub(super) async fn guides_own(&self, project: &str, kernel: String) -> Result<Value> {
        let root = PathBuf::from(project);
        let number = blocking(move || Ok(number::of(&root))).await?;
        let sessions = self.project_sessions(project)?;
        // Those of an analysis that was deleted, whose folder this one has.
        let (guides, left): (Vec<_>, Vec<_>) = sessions
            .into_iter()
            .filter(|s| s.guide)
            .partition(|s| self.of_this_analysis(&s.id, project));
        for session in left {
            self.end_left_over(&session.id);
        }
        let own = guides
            .into_iter()
            .rev()
            .filter(|s| s.kernel == kernel)
            .find(|s| {
                self.live(&s.id).is_ok()
                    && !self.guide_sessions.ending.lock().unwrap().contains(&s.id)
            });
        if let Some(own) = own {
            return Ok(serde_json::to_value(own)?);
        }
        let at = || Some(project.to_owned());
        let started = self.start_session(kernel, at(), at(), true).await?;
        if let (Some(number), Some(id)) = (number, started["id"].as_str()) {
            self.journal.number_guide_session(id, &number)?;
        }
        Ok(started)
    }

    pub(super) async fn close_project(
        &self,
        project: String,
        connection: u64,
        out: &mpsc::UnboundedSender<ServerMessage>,
    ) -> Result<Value> {
        let project = projects::normalize(&project)?;
        // From here on this window starts nothing more in it.
        self.windows.closed(connection, out, &project);
        let stopped = self.step_stops.end_window(connection).await;
        {
            // One that is just starting is there after this.
            let turn = self.guide_sessions.turn(&project);
            let _turn = turn.lock().await;
            if !self.windows.open(&project) {
                self.step_run_closed(&project);
            }
        }
        self.approvals_released(connection, Some(&project)).await;
        Ok(serde_json::to_value(
            self.end_unused(&project, &stopped).await?,
        )?)
    }

    /// Ends the Guide's own R or Python `id`, whatever runs in it: its result
    /// has nowhere to go. One that the analyst or an agent used stays.
    pub(super) fn end_left_over(&self, id: &str) {
        let own = self.session_info(id).is_ok_and(|s| s.guide && !s.used);
        if let Some(handle) = self.live(id).ok().filter(|_| own) {
            tokio::spawn(async move {
                let _ = handle.interrupt().await;
                let ended = match handle.shutdown().await {
                    // Nothing in it is anybody's.
                    Err(_) => handle.force_stop().await,
                    ended => ended,
                };
                if let Err(err) = ended {
                    tracing::warn!("{} outlived its run: {err:#}", handle.id);
                }
            });
        }
    }

    /// Ends the sessions of `project` that nothing needs any more, unless a
    /// window has it open. `stopped`: those whose requests were just
    /// stopped, though their code may still run.
    pub(super) async fn end_unused(
        &self,
        project: &str,
        stopped: &HashSet<String>,
    ) -> Result<Vec<String>> {
        // A newer Sandhill's step may be at work in them, and the next step
        // of an approved card goes on in what the one before it left.
        if self.no_newer_run(project).is_err() || self.goes_alone(project).await {
            return Ok(Vec::new());
        }
        let turn = self.guide_sessions.turn(project);
        let turn = turn.lock().await;
        // Those of an explored table in Sandhill's own storage go with its
        // folder, unless it was kept.
        let explore = std::fs::canonicalize(self.explore_dir()).ok();
        let scratch = explore.is_some() && Path::new(project).parent() == explore.as_deref();
        let sessions = self.project_sessions(project)?;
        let open = self.windows.open(project);
        let handles: Vec<_> = ending(&sessions, project, open, scratch, |s| {
            // Code that this window's request was given up in may still run.
            !stopped.contains(&s.id) && (s.pending_runs > 0 || self.step_stops.going(&s.id))
        })
        .into_iter()
        .filter_map(|s| self.live(&s.id).ok())
        .collect();
        let ids: Vec<String> = handles.iter().map(|handle| handle.id.clone()).collect();
        let leaving = |leaving: bool| {
            let mut ending = self.guide_sessions.ending.lock().unwrap();
            for id in &ids {
                if leaving {
                    ending.insert(id.clone());
                } else {
                    ending.remove(id);
                }
            }
        };
        leaving(true);
        drop(turn);
        let mut stops = tokio::task::JoinSet::new();
        for handle in handles {
            stops.spawn(async move { (handle.id.clone(), handle.shutdown().await) });
        }
        let mut ended = Vec::new();
        while let Some(stopped) = stops.join_next().await {
            // Asked to end, never forced: one that doesn't stays listed
            // with the project's kernels, and ends once it hears this.
            match stopped {
                Ok((id, Ok(()))) => {
                    self.sessions.lock().unwrap().remove(&id);
                    ended.push(id);
                }
                Ok((id, Err(err))) => tracing::warn!("{id} outlived its project: {err:#}"),
                Err(err) => tracing::warn!("ending a session: {err}"),
            }
        }
        leaving(false);
        Ok(ended)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sandhill_proto::Focus;

    use super::*;
    use crate::blobs::BlobStore;
    use crate::journal::{NewRun, SessionRecord};

    const PROJECTS: [&str; 2] = ["/w/pbmc", "/w/airway"];

    /// What can happen to the sessions of two projects, by three windows.
    #[derive(Clone, Copy, Debug)]
    enum Happens {
        Starts {
            project: usize,
            guide: bool,
        },
        /// A run in the nth session, still going when `ends` is false.
        Runs {
            session: usize,
            by: Option<&'static str>,
            quiet: bool,
            ends: bool,
        },
        /// The runs that were going in it end.
        Ends(usize),
        Opens {
            window: u64,
            project: usize,
        },
        Closes {
            window: u64,
            project: usize,
        },
        /// Its app crashed, or its connection was lost.
        Lost(u64),
        /// The daemon starts again, and reads what it knows from the disk.
        Restarts,
    }

    fn happens() -> impl Strategy<Value = Happens> {
        let by = prop_oneof![
            Just(None),
            Just(Some(journal::SANDHILL)),
            Just(Some("Claude"))
        ];
        prop_oneof![
            3 => (0..2usize, any::<bool>())
                .prop_map(|(project, guide)| Happens::Starts { project, guide }),
            4 => (0..6usize, by, any::<bool>(), any::<bool>())
                .prop_map(|(session, by, quiet, ends)| Happens::Runs { session, by, quiet, ends }),
            1 => (0..6usize).prop_map(Happens::Ends),
            2 => (0..3u64, 0..2usize)
                .prop_map(|(window, project)| Happens::Opens { window, project }),
            4 => (0..3u64, 0..2usize)
                .prop_map(|(window, project)| Happens::Closes { window, project }),
            1 => (0..3u64).prop_map(Happens::Lost),
            1 => Just(Happens::Restarts),
        ]
    }

    /// A session as the test knows it, without the journal.
    #[derive(Debug)]
    struct Known {
        project: usize,
        guide: bool,
        used: bool,
        going: Vec<String>,
        ended: bool,
    }

    proptest! {
        /// Whatever happened before, closing a project never ends a session
        /// without the mark (a notebook's, a script's, one from an older
        /// Sandhill), nor a marked one that the user or an agent used, that
        /// still runs something, or whose project another window has open;
        /// and it ends every other (Q1802 B).
        #[test]
        fn only_an_idle_unused_session_of_a_guide_ends(
            events in proptest::collection::vec(happens(), 1..24),
        ) {
            let dir = tempfile::tempdir().unwrap();
            let journal = || {
                let blobs = BlobStore::new(dir.path().join("blobs"));
                Journal::open(&dir.path().join("j.sqlite"), blobs).unwrap()
            };
            let mut kept = journal();
            let mut windows = Windows::default();
            let (out, _messages) = mpsc::unbounded_channel();
            let mut known: Vec<Known> = Vec::new();
            // Each opening is a connection of its own, as in the app.
            let mut open: HashMap<(u64, usize), u64> = HashMap::new();
            let mut connections = 0;
            for (n, event) in events.into_iter().enumerate() {
                match event {
                    Happens::Starts { project, guide } => {
                        let id = known.len().to_string();
                        kept.insert_session(&SessionRecord {
                            id: id.clone(),
                            kernel: "ir".into(),
                            language: "R".into(),
                            cwd: PROJECTS[project].into(),
                            connection_file: "/k.json".into(),
                            client_session: "c".into(),
                            pid: None,
                            interrupt_mode: "signal".into(),
                            status: SessionStatus::Running,
                            created_ms: n as i64,
                            ended_ms: None,
                            project: Some(PROJECTS[project].into()),
                            language_version: None,
                        }).unwrap();
                        if guide {
                            kept.mark_guide_session(&id).unwrap();
                        }
                        known.push(Known { project, guide, used: false, going: vec![], ended: false });
                    }
                    Happens::Runs { session, by, quiet, ends } => {
                        let Some(it) = known.get_mut(session).filter(|it| !it.ended) else {
                            continue;
                        };
                        let run = format!("run{n}");
                        let new = NewRun { by, quiet, ..NewRun::default() };
                        kept.insert_run(&run, &session.to_string(), &run, "1", new).unwrap();
                        it.used |= !quiet && by != Some("Sandhill");
                        if ends {
                            kept.finish_run(&run, "ok", None).unwrap();
                        } else if !quiet {
                            it.going.push(run);
                        }
                    }
                    Happens::Ends(session) => {
                        for run in known.get_mut(session).into_iter().flat_map(|it| it.going.drain(..)) {
                            kept.finish_run(&run, "ok", None).unwrap();
                        }
                    }
                    Happens::Opens { window, project } => {
                        open.entry((window, project)).or_insert_with(|| {
                            connections += 1;
                            windows.set_focus(connections, &out, PROJECTS[project].into(), Focus::default());
                            connections
                        });
                    }
                    Happens::Closes { window, project } => {
                        let Some(connection) = open.remove(&(window, project)) else {
                            continue;
                        };
                        windows.closed(connection, &out, PROJECTS[project]);
                        // Its last focus, on its way as it closed.
                        windows.set_focus(connection, &out, PROJECTS[project].into(), Focus::default());
                        prop_assert!(!windows.opened(connection, &out, PROJECTS[project]));
                        let elsewhere = open.keys().any(|(_, other)| *other == project);
                        prop_assert_eq!(windows.open(PROJECTS[project]), elsewhere);
                        let sessions: Vec<_> = kept
                            .sessions()
                            .unwrap()
                            .iter()
                            .map(|record| kept.session_info(record).unwrap())
                            .collect();
                        let ends: Vec<usize> = ending(
                            &sessions,
                            PROJECTS[project],
                            windows.open(PROJECTS[project]),
                            false,
                            |s| s.pending_runs > 0,
                        )
                        .iter()
                        .map(|s| s.id.parse().unwrap())
                        .collect();
                        for (n, it) in known.iter_mut().enumerate() {
                            let should = it.guide && !it.used && it.going.is_empty()
                                && it.project == project && !elsewhere && !it.ended;
                            prop_assert_eq!(ends.contains(&n), should, "{}: {:?}", n, it);
                            if should {
                                it.ended = true;
                                kept.set_session_status(&n.to_string(), SessionStatus::Ended).unwrap();
                            }
                        }
                    }
                    Happens::Lost(window) => {
                        open.retain(|(of, _), connection| {
                            if *of == window {
                                windows.disconnected(*connection);
                            }
                            *of != window
                        });
                    }
                    Happens::Restarts => {
                        kept = journal();
                        windows = Windows::default();
                        open.clear();
                    }
                }
            }
        }
    }

    /// An explored table's folder in Sandhill's own storage goes when it
    /// isn't kept, so everything that ran in it ends; nothing of another
    /// project does.
    #[test]
    fn a_table_that_is_not_kept_ends_with_all_its_sessions() {
        let session = |id: &str, project: &str, status| SessionInfo {
            id: id.into(),
            kernel: "ir".into(),
            language: "R".into(),
            cwd: project.into(),
            pid: None,
            status,
            created_ms: 0,
            ended_ms: None,
            last_seq: 0,
            project: Some(project.into()),
            pending_runs: 1,
            language_version: None,
            guide: false,
            used: true,
        };
        let sessions = [
            session("mine", "/s/explore/1", SessionStatus::Running),
            session("over", "/s/explore/1", SessionStatus::Ended),
            session("other", "/w/pbmc", SessionStatus::Running),
        ];
        let ends = |open, scratch| {
            let busy = |s: &SessionInfo| s.pending_runs > 0;
            let found = ending(&sessions, "/s/explore/1", open, scratch, busy);
            found.iter().map(|s| s.id.clone()).collect::<Vec<_>>()
        };
        assert_eq!(ends(false, true), ["mine"]);
        assert!(ends(true, true).is_empty() && ends(false, false).is_empty());
    }
}
