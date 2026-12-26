use super::*;
use crate::quick::approved::Chosen;

impl Daemon {
    /// Serves one client until it disconnects.
    pub async fn serve_connection<R, W>(self: Arc<Self>, reader: R, writer: W)
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        self.serve_client(reader, writer, false).await;
    }

    /// The same, for an agent's own program when `agents` (`crate::peers`).
    pub(super) async fn serve_client<R, W>(self: Arc<Self>, reader: R, writer: W, agents: bool)
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let (out, out_rx) = mpsc::unbounded_channel::<ServerMessage>();
        let stop_reply = Arc::new(Mutex::new(None));
        let writer_task = tokio::spawn(write_loop(
            writer,
            out_rx,
            stop_reply.clone(),
            self.stop.clone(),
        ));
        let subscriptions: Subscriptions = Default::default();
        let tunnels = Tunnels::new(out.clone());
        let map_transfers = Arc::new(cellmap_calls::MapTransfers::open());
        let connection = self.next_connection.fetch_add(1, Ordering::Relaxed);
        if agents {
            self.windows.speaks_for_agent(connection);
        }
        let starts = step_runs::Starts::default();
        let mut lines = BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if line.trim().is_empty() {
                continue;
            }
            let request = match serde_json::from_str::<Request>(&line) {
                Ok(request) => request,
                Err(err) => {
                    let id = serde_json::from_str::<Value>(&line)
                        .ok()
                        .and_then(|v| v.get("id").and_then(Value::as_u64))
                        .unwrap_or(0);
                    let _ = out.send(response(id, Err(anyhow!("bad request: {err}"))));
                    continue;
                }
            };
            // A tunnel's bytes are handled here, not in a task of their own,
            // so they keep their order.
            let request = match request.call {
                call @ (Call::LspStart { .. }
                | Call::LspSend { .. }
                | Call::LspStop { .. }
                | Call::Subscribe { .. }
                | Call::Unsubscribe { .. }) => {
                    // Preserve document synchronization and subscription
                    // changes in wire order, including at disconnect.
                    self.clone()
                        .handle(
                            Request {
                                id: request.id,
                                project: request.project,
                                call,
                            },
                            connection,
                            out.clone(),
                            subscriptions.clone(),
                            stop_reply.clone(),
                            map_transfers.clone(),
                        )
                        .await;
                    continue;
                }
                Call::OpenTunnel { tunnel, port } => {
                    tunnels.open(request.id, tunnel, port);
                    continue;
                }
                Call::TunnelWrite { tunnel, data } => {
                    tunnels.write(tunnel, &data);
                    continue;
                }
                Call::CloseTunnel { tunnel } => {
                    tunnels.close(tunnel);
                    continue;
                }
                call => Request {
                    id: request.id,
                    project: request.project,
                    call,
                },
            };
            let large = line.len() > memory::LARGE;
            drop(line);
            let daemon = self.clone();
            let out = out.clone();
            let subscriptions = subscriptions.clone();
            let stop_reply = stop_reply.clone();
            let map_transfers = map_transfers.clone();
            let id = request.id;
            let order = starts.order(&request.call);
            let handler = tokio::spawn(async move {
                let _start = order.turn().await;
                daemon
                    .handle(
                        request,
                        connection,
                        out,
                        subscriptions,
                        stop_reply,
                        map_transfers,
                    )
                    .await;
                if large {
                    memory::release_free_memory();
                }
            });
            if cfg!(debug_assertions) {
                // A handler that panics never answers, and nothing tells
                // its caller, who waits for good.
                tokio::spawn(async move {
                    if let Err(ended) = handler.await {
                        sandhill_proto::rule!(
                            "every request gets exactly one reply with its id",
                            !ended.is_panic(),
                            "the handler of request {id} panicked"
                        );
                    }
                });
            }
        }
        for (_, task) in subscriptions.lock().unwrap().drain() {
            task.abort();
        }
        drop(tunnels);
        map_transfers.disconnect();
        starts.made().await;
        self.windows.disconnected(connection);
        self.approvals_released(connection, None).await;
        self.language_servers.disconnected(connection).await;
        drop(out);
        let _ = writer_task.await;
    }

    async fn handle(
        self: Arc<Self>,
        request: Request,
        connection: u64,
        out: mpsc::UnboundedSender<ServerMessage>,
        subscriptions: Subscriptions,
        stop_reply: Arc<Mutex<Option<u64>>>,
        map_transfers: Arc<cellmap_calls::MapTransfers>,
    ) {
        let id = request.id;
        let shutdown_request = matches!(
            request.call,
            Call::StopDaemon | Call::PrepareAttach { .. } | Call::RunUninstall { .. }
        );
        let exclusive = matches!(
            request.call,
            Call::StopResources { .. }
                | Call::CleanStorage { .. }
                | Call::RunUninstall { .. }
                | Call::StopDaemon
                | Call::PrepareAttach { .. }
        );
        // Discovery does not start or stop a managed resource. In particular,
        // a blocked kernel scan must not hold up StopResources or StopDaemon.
        // Console draft checks also avoid this gate so Enter stays bounded
        // even while another client stops or cleans up resources.
        let without_lifecycle_gate = matches!(
            request.call,
            Call::QuickReadiness
                | Call::ListKernelspecs
                | Call::ListProjectKernelspecs { .. }
                | Call::ListRWithoutIrkernel { .. }
                | Call::ListRLibraries { .. }
                | Call::ListAgents
                | Call::IsComplete { .. }
                // Stop is heard also while another client waits to stop or
                // clean up everything, which waits for the step to end.
                | Call::Interrupt { .. }
                | Call::StopStepRun { .. }
                // Read as every device's connection opens; nothing waits
                // on it, and it waits for nothing.
                | Call::FollowStepRuns
                | Call::WaitingGuideCards
                // The meters answer whatever else is waiting.
                | Call::Timings { .. }
        );
        let (_read, _write) = if let Call::PrepareAttach { build } = &request.call {
            // Every connection starts with this. It needs to be alone only
            // when it replaces the daemon; asking to be alone each time made
            // a new window wait for a ten-minute Guide step, and every
            // other request queue behind that wait (296.6 s measured;
            // docs/design/performance-plan.md, Juanjose, 2026-12-12). The
            // shared side still waits for a cleanup or an uninstall, which
            // hold the gate alone.
            let read = self.lifecycle_gate.read().await;
            if self.attach_replaces(build) {
                drop(read);
                // Decided again in `prepare_attach`, alone.
                (None, Some(self.lifecycle_gate.write().await))
            } else {
                (Some(read), None)
            }
        } else if let Call::StopResources { .. } | Call::RunUninstall { .. } = request.call {
            // Stopping everything stops the steps first, also those of
            // another Mac's window: it waits for their requests to end.
            let write = tokio::select! {
                write = self.lifecycle_gate.write() => write,
                () = self.step_stops.end_all() => unreachable!("stops until it is dropped"),
            };
            // The steps that the daemon carries don't hold the gate.
            self.step_stops.end_these().await;
            (None, Some(write))
        } else if exclusive {
            (None, Some(self.lifecycle_gate.write().await))
        } else if without_lifecycle_gate {
            (None, None)
        } else {
            (Some(self.lifecycle_gate.read().await), None)
        };
        if self.stopping.load(Ordering::Acquire) && !matches!(request.call, Call::Ping) {
            let _ = out.send(response(
                id,
                Err(anyhow!(
                    "daemon shutdown is in progress; reconnect after it exits"
                )),
            ));
            return;
        }
        if self.maintenance.load(Ordering::Acquire)
            && !crate::lifecycle::allowed_during_maintenance(&request.call)
        {
            let _ = out.send(response(id, Err(anyhow!("resources are stopped for maintenance; reconnect after an explicit daemon restart"))));
            return;
        }
        let allowed = match self.check_trust(&request.call).await {
            Ok(()) => self.same_analysis(&request.call, connection).await,
            refused => refused,
        };
        let allowed = allowed.and_then(|()| self.not_an_agents(&request.call, connection));
        if let Err(err) = allowed {
            let _ = out.send(response(id, Err(err)));
            return;
        }
        let result = match request.call {
            Call::LspStart {
                project,
                language,
                document_kind: _,
                session,
            } => {
                self.start_lsp(project, language, session, connection, out.clone())
                    .await
            }
            Call::LspSend { lsp, message } => self
                .language_servers
                .send(&lsp, connection, message)
                .await
                .map(|()| Value::Null),
            Call::LspStop { lsp } => self
                .language_servers
                .stop(&lsp, connection)
                .await
                .map(|()| Value::Null),
            Call::SetFocus { project, focus } => projects::normalize(&project).map(|project| {
                self.windows.set_focus(connection, &out, project, focus);
                Value::Null
            }),
            Call::QuickAgent {
                project,
                tool,
                params,
            } => {
                // The window can make its own daemon calls before answering.
                drop(_read);
                self.windows.speaks_for_agent(connection);
                self.quick_agent(project, tool, params).await
            }
            Call::GuideSession { project, kernel } => {
                self.guide_session(project, kernel, connection, &out).await
            }
            Call::CloseProject { project } => self.close_project(project, connection, &out).await,
            Call::StartStepRun { project, run } => {
                self.start_step_run(project, *run, connection, &out).await
            }
            Call::CurrentStepRun { project } => {
                self.current_step_run(project, connection, &out).await
            }
            Call::FollowStepRuns => self.follow_step_runs(connection, &out),
            Call::WaitingGuideCards => self.waiting_guide_cards().await,
            Call::ApproveGuideRun {
                project,
                asked,
                rows,
                plans,
                forms,
            } => {
                let chosen = Chosen { plans, forms };
                self.approve_guide_run(project, &asked, rows, chosen, connection)
                    .await
            }
            Call::ApprovedChoices {
                project,
                approved,
                holds,
                plans,
                forms,
            } => {
                let chosen = (Chosen { plans, forms }, holds);
                self.approved_choices(&project, &approved, chosen, connection)
                    .await
            }
            Call::DeclineGuideRun { project, asked } => {
                self.decline_guide_run(project, &asked, connection).await
            }
            Call::NotBegunChanged { project, approved } => {
                self.choices_since(&project, &approved, connection)
            }
            Call::TakeApprovedStep {
                project,
                approved,
                step,
            } => {
                self.take_approved_step(&project, &approved, step, connection)
                    .await
            }
            Call::ApprovedStepEnded {
                project,
                approved,
                step,
                why,
            } => {
                self.approved_step_over(&project, &approved, step, why, connection)
                    .await
            }
            Call::QuickRun {
                session,
                project,
                request,
                guided_step,
            } => {
                self.quick_run(session, project, request, guided_step, connection)
                    .await
            }
            Call::Subscribe { session, since_seq } => {
                // Answers and starts streaming itself, so the response always
                // precedes the replayed events.
                if let Err(err) = self
                    .subscribe(id, session, since_seq, &out, &subscriptions)
                    .await
                {
                    let _ = out.send(response(id, Err(err)));
                }
                return;
            }
            Call::Unsubscribe { session } => {
                cancel_subscription(&subscriptions, &session).await;
                Ok(Value::Null)
            }
            Call::SubscribeTerminal {
                terminal,
                from,
                chat_from,
            } => {
                match self.terminals.open(&terminal, from, chat_from).await {
                    Ok(stream) => {
                        let _ = out.send(response(
                            id,
                            Ok(serde_json::to_value(stream.subscribed()).unwrap_or_default()),
                        ));
                        let task = tokio::spawn(stream.forward(out.clone()));
                        if let Some(old) = subscriptions
                            .lock()
                            .unwrap()
                            .insert(terminal_key(&terminal), task)
                        {
                            old.abort();
                        }
                    }
                    Err(err) => {
                        let _ = out.send(response(id, Err(err)));
                    }
                }
                return;
            }
            Call::UnsubscribeTerminal { terminal } => {
                if let Some(task) = subscriptions
                    .lock()
                    .unwrap()
                    .remove(&terminal_key(&terminal))
                {
                    task.abort();
                }
                Ok(Value::Null)
            }
            Call::GitRun { path, action } => self.git_run(path, action, &out).await,
            Call::GuideAgent {
                project,
                tool,
                params,
                agent,
                conversation,
            } => {
                if tool == sandhill_proto::GuideAgentTool::Run {
                    // The agent waits for minutes here, and the window's own
                    // calls and its answer have to come through meanwhile.
                    drop(_read);
                }
                self.windows.speaks_for_agent(connection);
                self.guide_agent(project, tool, params, agent, conversation, connection)
                    .await
            }
            call @ (Call::CheckImages { .. }
            | Call::FindImageCells { .. }
            | Call::CompareImageGroups { .. }) => self.image_step(call, connection).await,
            call => self.call(call, request.project, map_transfers).await,
        };
        let stopping = shutdown_request && result.is_ok() && self.stopping.load(Ordering::Acquire);
        if stopping {
            *stop_reply.lock().unwrap() = Some(id);
        }
        if out.send(response(id, result)).is_err() && stopping {
            // Even a vanished client must not cancel an accepted shutdown.
            self.stop.notify_one();
        }
    }
    async fn subscribe(
        &self,
        id: u64,
        session: String,
        since_seq: Option<i64>,
        out: &mpsc::UnboundedSender<ServerMessage>,
        subscriptions: &Subscriptions,
    ) -> Result<()> {
        let known = self.journal.sessions()?.iter().any(|r| r.id == session);
        if !known {
            anyhow::bail!("no session {session}");
        }
        cancel_subscription(subscriptions, &session).await;
        // Subscribe to live events before reading the journal so nothing
        // published in between is missed; duplicates are filtered by seq.
        let live = self
            .sessions
            .lock()
            .unwrap()
            .get(&session)
            .filter(|s| s.is_running())
            .map(|s| s.subscribe());
        let from_seq = match since_seq {
            Some(seq) => seq,
            None => self.journal.last_seq(&session)?,
        };
        // Positions come from one counter for the whole journal: a client
        // asks from the last one it saw for this session, never one from
        // another device's journal or one this journal never gave out.
        sandhill_proto::rule!(
            "a subscription starts from a position this journal gave out",
            self.journal
                .highest_given()
                .is_ok_and(|highest| (0..=highest).contains(&from_seq)),
            "{session} from {from_seq}"
        );
        let _ = out.send(response(
            id,
            Ok(serde_json::to_value(Subscribed {
                session: session.clone(),
                from_seq,
            })?),
        ));
        let task = tokio::spawn(forward_events(
            self.journal.clone(),
            session.clone(),
            from_seq,
            live,
            out.clone(),
        ));
        subscriptions.lock().unwrap().insert(session, task);
        Ok(())
    }

    /// Has the window with `path` open make an edit, if there is one.
    pub(super) async fn ask_window(
        &self,
        path: &std::path::Path,
        project: Option<String>,
        method: &str,
        params: Value,
    ) -> Result<Option<CellEdited>> {
        let project = project.map(|p| projects::normalize(&p)).transpose()?;
        let Some(answer) = self
            .windows
            .ask(path, project.as_deref(), method, params)
            .await
        else {
            return Ok(None);
        };
        let mut answer = answer?;
        answer["file"] = json!(path.to_string_lossy());
        answer["in_window"] = json!(true);
        let edited = serde_json::from_value(answer).context("the window's answer made no sense")?;
        Ok(Some(edited))
    }
}
/// A connection's subscriptions: sessions by id, terminals by [`terminal_key`].
type Subscriptions = Arc<Mutex<HashMap<String, JoinHandle<()>>>>;

fn terminal_key(terminal: &str) -> String {
    format!("terminal:{terminal}")
}

async fn cancel_subscription(subscriptions: &Subscriptions, session: &str) {
    let task = subscriptions.lock().unwrap().remove(session);
    if let Some(task) = task {
        task.abort();
        // Finish the current poll before acknowledging the unsubscribe.
        let _ = task.await;
    }
}

/// The runtime check on a subscription: what follows a snapshot taken at a
/// position comes after it, each event once and in order.
const AFTER_THE_SNAPSHOT: &str = "a snapshot taken at position N, plus the events after N, gives every output exactly once, in order";

/// Replays journaled events after `from_seq`, then forwards live ones.
async fn forward_events(
    journal: Arc<Journal>,
    session: String,
    mut last_seq: i64,
    live: Option<broadcast::Receiver<Event>>,
    out: mpsc::UnboundedSender<ServerMessage>,
) {
    if !replay_events(&journal, &session, &mut last_seq, &out).await {
        return;
    }
    // How far the journal was replayed: a live event skipped as already
    // sent must be one of those, or it is lost.
    let mut replayed = last_seq;
    let Some(mut live) = live else { return };
    loop {
        match live.recv().await {
            Ok(event) if event.seq > last_seq => {
                last_seq = event.seq;
                if out.send(ServerMessage::Event { event }).is_err() {
                    return;
                }
            }
            Ok(event) => {
                sandhill_proto::rule!(
                    AFTER_THE_SNAPSHOT,
                    event.seq <= replayed,
                    "live event {} skipped after {last_seq}, but replayed only to {replayed}",
                    event.seq
                );
            }
            // A slow client fell behind: catch up from the journal.
            Err(broadcast::error::RecvError::Lagged(_)) => {
                if !replay_events(&journal, &session, &mut last_seq, &out).await {
                    return;
                }
                replayed = last_seq;
            }
            Err(broadcast::error::RecvError::Closed) => {
                replay_events(&journal, &session, &mut last_seq, &out).await;
                return;
            }
        }
    }
}

async fn replay_events(
    journal: &Journal,
    session: &str,
    last_seq: &mut i64,
    out: &mpsc::UnboundedSender<ServerMessage>,
) -> bool {
    loop {
        let page = match journal.events_since(session, *last_seq, REPLAY_PAGE) {
            Ok(page) => page,
            Err(err) => {
                tracing::error!("replay of {session} failed: {err}");
                return false;
            }
        };
        let done = page.len() < REPLAY_PAGE as usize;
        for event in page {
            sandhill_proto::rule!(
                AFTER_THE_SNAPSHOT,
                event.seq > *last_seq && event.session == session,
                "{} replayed after {}",
                event.seq,
                *last_seq
            );
            *last_seq = event.seq;
            if out.send(ServerMessage::Event { event }).is_err() {
                return false;
            }
        }
        if done {
            return true;
        }
        tokio::task::yield_now().await;
    }
}

async fn write_loop<W: AsyncWrite + Unpin>(
    mut writer: W,
    mut messages: mpsc::UnboundedReceiver<ServerMessage>,
    stop_reply: Arc<Mutex<Option<u64>>>,
    stop: Arc<Notify>,
) {
    while let Some(message) = messages.recv().await {
        let shutdown = matches!(&message, ServerMessage::Response { id, .. }
            if Some(*id) == *stop_reply.lock().unwrap());
        let Ok(mut line) = serde_json::to_vec(&message) else {
            continue;
        };
        drop(message);
        sandhill_proto::rule!(
            "every line is valid UTF-8: one bad byte closes the whole connection",
            std::str::from_utf8(&line).is_ok()
        );
        line.push(b'\n');
        let failed = writer.write_all(&line).await.is_err() || writer.flush().await.is_err();
        if shutdown || (failed && stop_reply.lock().unwrap().is_some()) {
            // A response is an acknowledgement, not proof of exit. Notify only
            // after attempting its flush; attach verifies the process exit.
            stop.notify_one();
        }
        if failed {
            return;
        }
        if line.len() > memory::LARGE {
            drop(line);
            memory::release_free_memory();
        }
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use sandhill_proto::Request;
    use sandhill_proto::client::Client;
    use std::time::Duration;

    fn connect(daemon: Arc<Daemon>) -> Client {
        let (server, client) = tokio::io::duplex(8192);
        let (reader, writer) = tokio::io::split(server);
        tokio::spawn(daemon.serve_connection(reader, writer));
        let (reader, writer) = tokio::io::split(client);
        Client::new(reader, writer)
    }

    /// Requests that work and requests that fail, side by side, each get
    /// one reply under their own id, and every line both ways is valid
    /// UTF-8, gene notes in other scripts included: the runtime checks of
    /// the property tests plan. One bad byte still closes the whole
    /// connection, not just the request it was in.
    #[tokio::test]
    async fn every_request_gets_one_reply_and_a_bad_byte_closes_the_connection() {
        const ONE_REPLY: &str = "every request gets exactly one reply with its id";
        const UTF8: &str = "every line is valid UTF-8: one bad byte closes the whole connection";
        let (replies, lines) = (
            sandhill_proto::checks::checked(ONE_REPLY),
            sandhill_proto::checks::checked(UTF8),
        );
        let temp = tempfile::tempdir().unwrap();
        let state = StateDir::new(temp.path().join("state"));
        let daemon = Daemon::open(state.clone()).await.unwrap();
        let client = Arc::new(connect(daemon.clone()));
        let file = temp.path().join("ACTB β-actin, TP53 “p53”.tsv");
        let file = file.to_string_lossy().into_owned();
        let text = "gene\tnote\nACTB\tβ-actin\nTP53\tp53 — “guardian”\n";
        client.write_file(&file, text, None).await.unwrap();
        let calls: Vec<_> = (0..20)
            .map(|n| {
                let (client, file) = (client.clone(), file.clone());
                tokio::spawn(async move {
                    match n % 4 {
                        0 => client.ping().await.is_ok(),
                        1 => client.read_file(&file).await.unwrap().text == text,
                        2 => client.subscribe("no-such-session", None).await.is_err(),
                        _ => client.read_file("/no/such/GAPDH.tsv").await.is_err(),
                    }
                })
            })
            .collect();
        for call in calls {
            let answered = tokio::time::timeout(Duration::from_secs(20), call)
                .await
                .expect("a request was never answered");
            assert!(answered.unwrap());
        }
        assert!(sandhill_proto::checks::checked(ONE_REPLY) >= replies + 21);
        assert!(sandhill_proto::checks::checked(UTF8) > lines);

        let (server, peer) = tokio::io::duplex(8192);
        let (reader, writer) = tokio::io::split(server);
        tokio::spawn(daemon.serve_connection(reader, writer));
        let (peer_reader, mut peer_writer) = tokio::io::split(peer);
        let ping = |id| {
            let mut line = serde_json::to_vec(&Request {
                id,
                call: Call::Ping,
                project: None,
            })
            .unwrap();
            line.push(b'\n');
            line
        };
        peer_writer.write_all(&ping(1)).await.unwrap();
        peer_writer.write_all(b"TP53\xff\n").await.unwrap();
        peer_writer.write_all(&ping(3)).await.unwrap();
        let mut answers = BufReader::new(peer_reader).lines();
        let first: ServerMessage =
            serde_json::from_str(&answers.next_line().await.unwrap().unwrap()).unwrap();
        assert!(matches!(first, ServerMessage::Response { id: 1, .. }));
        let rest = tokio::time::timeout(Duration::from_secs(20), answers.next_line())
            .await
            .expect("the connection stayed open");
        assert!(matches!(rest, Ok(None)), "{rest:?}");
    }

    #[tokio::test]
    async fn cancelling_replay_after_the_first_page_prevents_later_pages() {
        let temp = tempfile::tempdir().unwrap();
        let state = StateDir::new(temp.path().join("state"));
        let daemon = Daemon::open(state.clone()).await.unwrap();
        let db = rusqlite::Connection::open(state.db_path()).unwrap();
        db.execute_batch(
            "INSERT INTO sessions (id, kernel, language, cwd, connection_file, client_session,
                                   interrupt_mode, status, created_ms)
             VALUES ('s', 'python3', 'python', '/', '/kernel.json', 'c', 'signal', 'ended', 0);
             WITH RECURSIVE numbers(n) AS (
                 SELECT 1 UNION ALL SELECT n + 1 FROM numbers WHERE n < 5001
             )
             INSERT INTO events (session_id, msg_type, ts_ms, content)
             SELECT 's', 'stream', 0, '{\"text\":\"TP53\"}' FROM numbers;",
        )
        .unwrap();
        let (out, mut messages) = mpsc::unbounded_channel();
        let replay = tokio::spawn(forward_events(
            daemon.journal.clone(),
            "s".into(),
            0,
            None,
            out,
        ));
        assert!(matches!(
            messages.recv().await,
            Some(ServerMessage::Event { .. })
        ));
        replay.abort();
        let _ = replay.await;
        let mut sent = 1;
        while messages.recv().await.is_some() {
            sent += 1;
        }
        assert!(
            sent <= REPLAY_PAGE as usize,
            "the cancelled replay sent {sent} events"
        );
    }

    #[tokio::test]
    async fn accepted_shutdown_rejects_later_destructive_requests() {
        let temp = tempfile::tempdir().unwrap();
        let state = StateDir::new(temp.path().join("state"));
        let daemon = Daemon::open(state.clone()).await.unwrap();
        let client = connect(daemon);
        std::fs::create_dir_all(state.root().join("pages/keep")).unwrap();
        std::fs::write(state.root().join("pages/keep/output"), b"preserve").unwrap();
        client.call::<()>(Call::StopDaemon).await.unwrap();
        let error = client
            .call::<Value>(Call::CleanStorage {
                categories: vec!["cache".into()],
            })
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("shutdown is in progress"), "{error}");
        assert!(state.root().join("pages/keep/output").exists());
        assert_eq!(client.ping().await.unwrap().lifecycle, "stopping");
    }

    #[tokio::test]
    async fn attach_cannot_interrupt_maintenance() {
        let temp = tempfile::tempdir().unwrap();
        let state = StateDir::new(temp.path().join("state"));
        let daemon = Daemon::open(state.clone()).await.unwrap();
        let client = connect(daemon.clone());
        // The same exclusive guard held by Clean Storage and Uninstall.
        let active = daemon.lifecycle_gate.write().await;
        let mut attach = tokio::spawn(async move {
            client
                .call::<Value>(Call::PrepareAttach {
                    build: "different".into(),
                })
                .await
        });
        assert!(
            tokio::time::timeout(Duration::from_millis(30), &mut attach)
                .await
                .is_err()
        );
        assert!(!daemon.stopping.load(Ordering::Acquire));
        drop(active);
        let reply = attach.await.unwrap().unwrap();
        assert_eq!(reply["restart"], true);
        assert!(daemon.stopping.load(Ordering::Acquire));
    }

    /// A connection that replaces nothing is answered while other work
    /// runs: asking to be alone made a new window wait for a Guide step,
    /// and every other request behind it (296.6 s measured, 2026-12-11).
    #[tokio::test]
    async fn attach_of_the_same_build_does_not_wait_for_running_work() {
        let temp = tempfile::tempdir().unwrap();
        let state = StateDir::new(temp.path().join("state"));
        let daemon = Daemon::open(state.clone()).await.unwrap();
        let client = connect(daemon.clone());
        // What a request in progress holds for as long as it runs.
        let running = daemon.lifecycle_gate.read().await;
        let reply = tokio::time::timeout(
            Duration::from_secs(5),
            client.call::<Value>(Call::PrepareAttach {
                build: crate::build_id().into(),
            }),
        )
        .await
        .expect("the same build's attach waited for running work")
        .unwrap();
        assert_eq!(reply["restart"], false);
        assert!(!daemon.stopping.load(Ordering::Acquire));
        // And nothing queued behind it: other requests are still answered.
        tokio::time::timeout(Duration::from_secs(5), client.ping())
            .await
            .expect("a ping waited behind the attach")
            .unwrap();
        // A different build still waits for the running work, then replaces.
        let other = connect(daemon.clone());
        let mut replace = tokio::spawn(async move {
            other
                .call::<Value>(Call::PrepareAttach {
                    build: "different".into(),
                })
                .await
        });
        assert!(
            tokio::time::timeout(Duration::from_millis(30), &mut replace)
                .await
                .is_err()
        );
        assert!(!daemon.stopping.load(Ordering::Acquire));
        drop(running);
        assert_eq!(replace.await.unwrap().unwrap()["restart"], true);
        assert!(daemon.stopping.load(Ordering::Acquire));
    }

    #[tokio::test]
    async fn shutdown_notification_waits_for_reply_flush() {
        let (writer, reader) = tokio::io::duplex(1);
        let (out, incoming) = mpsc::unbounded_channel();
        let stop = Arc::new(Notify::new());
        let task = tokio::spawn(write_loop(
            writer,
            incoming,
            Arc::new(Mutex::new(Some(0))),
            stop.clone(),
        ));
        out.send(response(0, Ok(Value::Null))).unwrap();
        // One byte of capacity keeps the acknowledgement from being flushed.
        assert!(
            tokio::time::timeout(Duration::from_millis(30), stop.notified())
                .await
                .is_err()
        );
        let mut line = String::new();
        BufReader::new(reader).read_line(&mut line).await.unwrap();
        assert!(
            line.contains("\"id\":0") && line.contains(":null"),
            "{line}"
        );
        tokio::time::timeout(Duration::from_secs(1), stop.notified())
            .await
            .unwrap();
        drop(out);
        task.await.unwrap();
    }
}

/// The protocol's rules that a property test can try
/// (`docs/design/property-tests-plan.md`, section 3.1). One daemon or
/// journal per test, each case in a session of its own, so the cases stay
/// cheap.
#[cfg(test)]
mod property_tests {
    use super::*;
    use crate::journal::SessionRecord;
    use proptest::prelude::*;
    use proptest::test_runner::TestRunner;
    use sandhill_proto::client::Client;
    use sandhill_proto::{Call, HistoryPage, Outcome, Request, ServerMessage, SessionStatus};
    use std::cell::Cell;
    use std::time::Duration;

    fn runner() -> TestRunner {
        TestRunner::new(ProptestConfig {
            source_file: Some(file!()),
            ..ProptestConfig::default()
        })
    }

    fn add_session(journal: &Journal, id: &str) {
        journal
            .insert_session(&SessionRecord {
                id: id.into(),
                kernel: "python3".into(),
                language: "python".into(),
                cwd: "/".into(),
                connection_file: "/kernel.json".into(),
                client_session: "c".into(),
                pid: None,
                interrupt_mode: "signal".into(),
                status: SessionStatus::Ended,
                created_ms: 0,
                ended_ms: Some(0),
                project: None,
                language_version: None,
            })
            .unwrap();
    }

    fn print(journal: &Journal, session: &str, gene: &str) -> Event {
        journal
            .append(
                session,
                None,
                "stream",
                json!({ "name": "stdout", "text": gene }),
            )
            .unwrap()
    }

    const GENES: [&str; 4] = ["TP53", "GAPDH", "ACTB", "BRCA1"];

    /// A request that can't be read, such as an unknown method from a
    /// newer app, gets an error under its own id (`serve_connection`), so
    /// the app's call ends instead of waiting for ever.
    #[test]
    fn an_unreadable_request_gets_an_error_under_its_own_id() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let (replies, requests) = rt.block_on(async {
            let daemon = Daemon::open(StateDir::new(temp.path().join("state")))
                .await
                .unwrap();
            let (server, client) = tokio::io::duplex(1 << 16);
            let (reader, writer) = tokio::io::split(server);
            tokio::spawn(daemon.serve_connection(reader, writer));
            let (reader, writer) = tokio::io::split(client);
            (BufReader::new(reader).lines(), writer)
        });
        let (replies, requests) = (
            tokio::sync::Mutex::new(replies),
            tokio::sync::Mutex::new(requests),
        );
        let unreadable = prop_oneof![
            // A method only a newer daemon knows.
            "[a-z][a-z_]{0,24}"
                .prop_map(|method| json!({ "method": method, "params": { "gene": "TP53" } })),
            // Known methods with params this daemon can't read.
            any::<i64>().prop_map(|n| json!({ "method": "interrupt", "params": { "session": n } })),
            Just(json!({ "method": "execute", "params": { "session": "s", "code": 53 } })),
            Just(json!({ "method": "history" })),
            Just(json!({ "params": { "session": "GAPDH" } })),
        ];
        runner()
            .run(&(any::<u64>(), unreadable), |(id, mut request)| {
                request["id"] = json!(id);
                let line = request.to_string();
                prop_assume!(serde_json::from_str::<Request>(&line).is_err());
                let reply = rt.block_on(async {
                    let mut requests = requests.lock().await;
                    requests.write_all(line.as_bytes()).await.unwrap();
                    requests.write_all(b"\n").await.unwrap();
                    let mut replies = replies.lock().await;
                    tokio::time::timeout(Duration::from_secs(10), replies.next_line())
                        .await
                        .expect("no reply came")
                        .unwrap()
                        .expect("the connection closed")
                });
                let reply: ServerMessage = serde_json::from_str(&reply).unwrap();
                prop_assert!(
                    matches!(
                        &reply,
                        ServerMessage::Response { id: got, outcome: Outcome::Error(_) } if *got == id
                    ),
                    "{line} got {reply:?}"
                );
                Ok(())
            })
            .unwrap();
    }

    /// Paging through history always moves forward (`Call::History`, read
    /// by the Console's `read_pending_prefix`): from any start, with any
    /// page size, each page's `next_seq` passes every event it holds, and
    /// the pages give each of the session's later events once, in order,
    /// whatever other sessions wrote in between.
    #[test]
    fn paging_through_history_always_moves_forward() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let (daemon, client) = rt.block_on(async {
            let daemon = Daemon::open(StateDir::new(temp.path().join("state")))
                .await
                .unwrap();
            let (server, client) = tokio::io::duplex(1 << 20);
            let (reader, writer) = tokio::io::split(server);
            tokio::spawn(daemon.clone().serve_connection(reader, writer));
            let (reader, writer) = tokio::io::split(client);
            (daemon, Client::new(reader, writer))
        });
        let case = Cell::new(0u32);
        let inputs = (
            // Which session writes each event: 0 is the one paged through.
            prop::collection::vec(0..3usize, 0..40),
            prop::option::of(1..9u32),
            any::<prop::sample::Index>(),
        );
        runner()
            .run(&inputs, |(writers, limit, start)| {
                case.set(case.get() + 1);
                let sessions: Vec<String> =
                    (0..3).map(|n| format!("case-{}-{n}", case.get())).collect();
                for session in &sessions {
                    add_session(&daemon.journal, session);
                }
                let mut written = Vec::new();
                for (i, writer) in writers.iter().enumerate() {
                    let event = print(&daemon.journal, &sessions[*writer], GENES[i % 4]);
                    if *writer == 0 {
                        written.push(event.seq);
                    }
                }
                // Start before the first event, or at any event of its own.
                let mut starts = vec![0];
                starts.extend(&written);
                let mut since = starts[start.index(starts.len())];
                let expected: Vec<i64> =
                    written.iter().copied().filter(|seq| *seq > since).collect();
                let mut read = Vec::new();
                loop {
                    let page: HistoryPage = rt
                        .block_on(client.call(Call::History {
                            session: sessions[0].clone(),
                            since_seq: since,
                            limit,
                        }))
                        .unwrap();
                    if page.events.is_empty() {
                        prop_assert_eq!(page.next_seq, since);
                        break;
                    }
                    prop_assert!(page.next_seq > since);
                    for event in &page.events {
                        prop_assert!(event.seq > since && event.seq <= page.next_seq);
                        prop_assert_eq!(&event.session, &sessions[0]);
                        read.push(event.seq);
                    }
                    since = page.next_seq;
                    prop_assert!(read.len() <= expected.len(), "paging went round again");
                }
                prop_assert_eq!(read, expected);
                Ok(())
            })
            .unwrap();
    }

    /// Replaying the journal and then following live events gives each
    /// event once, in order (`forward_events`): whatever was journaled
    /// before the subscription, whatever reached the live channel both
    /// before and after the replay, however small the channel (so a slow
    /// client falls behind and catches up from the journal), and wherever
    /// the session publishes while the subscription runs.
    #[test]
    fn replay_then_live_gives_each_event_once_in_order() {
        let temp = tempfile::tempdir().unwrap();
        let journal = Arc::new(
            Journal::open(
                &temp.path().join("journal.db"),
                BlobStore::new(temp.path().join("blobs")),
            )
            .unwrap(),
        );
        let case = Cell::new(0u32);
        let inputs = (
            0..6usize,
            0..6usize,
            // While the subscription runs: publish an event (true) or let
            // it forward what it has (false).
            prop::collection::vec(any::<bool>(), 0..24),
            1..6usize,
            any::<bool>(),
            prop::option::of(any::<prop::sample::Index>()),
        );
        runner()
            .run(
                &inputs,
                |(before, between, during, capacity, running, since)| {
                    case.set(case.get() + 1);
                    let session = format!("case-{}", case.get());
                    add_session(&journal, &session);
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap();
                    let (seqs, expected) = rt.block_on(async {
                        let mut all = Vec::new();
                        // Journaled before anyone subscribed.
                        for i in 0..before {
                            all.push(print(&journal, &session, GENES[i % 4]).seq);
                        }
                        // The subscription takes the live channel first, then
                        // reads the journal: events published in between are
                        // in both, as `publish` journals each before sending it.
                        let (live, receiver) = broadcast::channel(capacity);
                        for i in 0..between {
                            let event = print(&journal, &session, GENES[i % 4]);
                            all.push(event.seq);
                            let _ = live.send(event);
                        }
                        // From the last position the app saw, or from now.
                        let from_seq = match since {
                            Some(at) => {
                                let mut seen = vec![0];
                                seen.extend(&all);
                                seen[at.index(seen.len())]
                            }
                            None => journal.last_seq(&session).unwrap(),
                        };
                        let (out, mut messages) = mpsc::unbounded_channel();
                        let task = tokio::spawn(forward_events(
                            journal.clone(),
                            session.clone(),
                            from_seq,
                            running.then_some(receiver),
                            out,
                        ));
                        for (i, publish) in during.iter().enumerate() {
                            // Only a running session publishes.
                            if *publish && running {
                                let event = print(&journal, &session, GENES[i % 4]);
                                all.push(event.seq);
                                let _ = live.send(event);
                            } else {
                                tokio::task::yield_now().await;
                            }
                        }
                        // The session ends: the subscription catches up and stops.
                        drop(live);
                        task.await.unwrap();
                        let mut seqs = Vec::new();
                        while let Ok(message) = messages.try_recv() {
                            if let ServerMessage::Event { event } = message {
                                seqs.push(event.seq);
                            }
                        }
                        let expected: Vec<i64> =
                            all.into_iter().filter(|seq| *seq > from_seq).collect();
                        (seqs, expected)
                    });
                    prop_assert_eq!(seqs, expected);
                    Ok(())
                },
            )
            .unwrap();
    }
}
