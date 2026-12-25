//! What Sandhill asks a session by itself (a table's page, Variables,
//! completion...) beside the user's own code, with real kernels. IRkernel
//! drops all that waits behind an error, Python the runs behind an error of
//! the user's code, and Ark nothing. An error in one of Sandhill's reads
//! drops nothing, and a read dropped by the user's error is asked again.
//! Each test skips (and says so) when its kernels aren't installed.

use crate::common;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::daemon::{TestDaemon, run};
use sandhill_daemon::blobs::BlobStore;
use sandhill_daemon::journal::Journal;
use sandhill_daemon::session::{SessionHandle, Start};
use sandhill_proto::client::Client;
use sandhill_proto::skips;
use sandhill_proto::{Call, EVENT_RUN_FINISHED, EVENT_RUN_STARTED, Event};

const TIMEOUT: Duration = Duration::from_secs(60);
const KERNELS: [&str; 3] = ["ir", "ark", "python3"];

/// The same small steps in R and in Python.
struct Code {
    table: &'static str,
    wait: &'static str,
    fails: &'static str,
    sleeps: &'static str,
    /// Counts itself, so that code run twice shows.
    count: fn(&str) -> String,
    completes: &'static str,
}

fn code(kernel: &str) -> Code {
    if kernel == "python3" {
        Code {
            table: "import time\nimport pandas as pd\ngenes = pd.DataFrame({'gene': ['TP53', 'MYC'], 'n': [1, 2]})",
            wait: "time.sleep(1)",
            fails: "time.sleep(1)\nraise ValueError('TP53 is gone')",
            sleeps: "time.sleep(60)",
            count: |name| {
                format!("{name} = globals().get('{name}', 0) + 1\nprint('{name}', {name})")
            },
            completes: "gen",
        }
    } else {
        Code {
            table: "genes <- data.frame(gene = c('TP53', 'MYC'), n = 1:2)",
            wait: "Sys.sleep(1)",
            fails: "Sys.sleep(1); stop('TP53 is gone')",
            sleeps: "Sys.sleep(60)",
            count: |name| {
                format!(
                    "{name} <- get0('{name}', ifnotfound = 0) + 1; cat('{name}', {name}, '\\n')"
                )
            },
            completes: "gen",
        }
    }
}

/// Only the table cases need pandas. Probe inside the same test kernel
/// and let unexpected errors (including a broken installation) fail.
async fn has_pandas(client: &mut Client, session: &str, count: usize) -> bool {
    client.subscribe(session, None).await.unwrap();
    let check = "import importlib.util\nprint(importlib.util.find_spec('pandas') is not None)";
    let id = client.execute(session, check, None).await.unwrap().run;
    let (status, result) = ends(client, &[id]).await.pop().unwrap();
    client.unsubscribe(session).await.unwrap();
    assert_eq!(status, "ok", "{result}");
    if result == "True" {
        return true;
    }
    assert_eq!(result, "False");
    let why = skips::python_packages("pandas");
    if count == 1 {
        skips::test(why);
    } else {
        skips::part("with Python", why);
    }
    false
}

/// How each of `runs` ended, with all it printed; each is said to start once
/// and to end once.
async fn ends(client: &mut Client, runs: &[String]) -> Vec<(String, String)> {
    let mut events: HashMap<String, Vec<Event>> = HashMap::new();
    let over = |events: &HashMap<String, Vec<Event>>, run: &String| {
        events
            .get(run)
            .is_some_and(|e| e.iter().any(|e| e.msg_type == EVENT_RUN_FINISHED))
    };
    while !runs.iter().all(|run| over(&events, run)) {
        let event = tokio::time::timeout(TIMEOUT, client.next_event())
            .await
            .unwrap_or_else(|_| panic!("a run never ended: {events:?}"))
            .unwrap();
        if let Some(run) = event.run.clone() {
            events.entry(run).or_default().push(event);
        }
    }
    let end = |run: &String| {
        let events = &events[run];
        let one = |kind: &str| {
            let found: Vec<_> = events.iter().filter(|e| e.msg_type == kind).collect();
            assert_eq!(found.len(), 1, "{kind}: {events:?}");
            found[0]
        };
        one(EVENT_RUN_STARTED);
        let status = one(EVENT_RUN_FINISHED).content["status"].as_str().unwrap();
        let printed: String = events
            .iter()
            .filter_map(|e| match e.msg_type.as_str() {
                "stream" => e.content["text"].as_str(),
                "error" => e.content["evalue"].as_str(),
                _ => None,
            })
            .collect();
        (status.to_owned(), printed.trim().to_owned())
    };
    runs.iter().map(end).collect()
}

/// A completion, asked again while the session is busy as the editor does.
async fn completion(client: &Client, session: &str, code: &str) -> Vec<String> {
    let asked = async {
        loop {
            let call = Call::Complete {
                session: session.into(),
                code: code.into(),
                cursor_pos: code.len(),
            };
            match client.call::<sandhill_proto::CompletionReply>(call).await {
                Ok(reply) => return reply.matches,
                Err(error) if format!("{error:#}").contains("kernel_busy") => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(error) => panic!("completion failed: {error:#}"),
            }
        }
    };
    tokio::time::timeout(TIMEOUT, asked)
        .await
        .expect("completion found the session busy to the end")
}

/// Whether a kernel's completion names the table. Ark's names none: they come
/// from its language server.
fn completes(kernel: &str, matches: &[String]) -> bool {
    kernel == "ark" || matches.iter().any(|m| m == "genes")
}

async fn after<T>(ms: u64, work: impl Future<Output = T>) -> T {
    tokio::time::sleep(Duration::from_millis(ms)).await;
    work.await
}

#[tokio::test]
async fn a_read_that_fails_takes_nothing_with_it() {
    let kernels = common::installed(&KERNELS).await;
    for &kernel in &kernels {
        let dir = common::tempdir().unwrap();
        let daemon = TestDaemon::start(dir.path()).await;
        let mut client = daemon.client().await;
        let session = client.start_session(kernel, None).await.unwrap().id;
        if kernel == "python3" && !has_pandas(&mut client, &session, kernels.len()).await {
            client.shutdown(&session).await.unwrap();
            continue;
        }
        let code = code(kernel);
        assert_eq!(
            run(&mut client, &session, code.table, None, None).await,
            "ok"
        );
        for queued in [false, true] {
            client.subscribe(&session, None).await.unwrap();
            let read = async |name: &str| {
                let path = [name.to_owned()];
                client
                    .table_rows(&session, &path, 0, None, &[], &[], "")
                    .await
            };
            // The kernel is held for a second, for all to wait in it.
            client.execute_quietly(&session, code.wait).await.unwrap();
            let own = async {
                let mut runs = Vec::new();
                for name in ["first", "second"].iter().filter(|_| queued) {
                    let own = client.execute(&session, &(code.count)(name), None).await;
                    runs.push(own.unwrap().run);
                }
                runs
            };
            let (gone, page, variables, runs, matches) = tokio::join!(
                read("gone"),
                after(200, read("genes")),
                after(300, client.list_variables(&session, &[])),
                after(500, own),
                after(600, completion(&client, &session, code.completes)),
            );
            let gone = format!("{:#}", gone.unwrap_err());
            assert!(
                gone.contains("could not read the table: "),
                "{kernel}: {gone}"
            );
            assert!(gone.contains("gone"), "{kernel}: {gone}");
            let page = page.unwrap_or_else(|e| panic!("{kernel}: the page failed: {e:#}"));
            assert_eq!(page.total, 2, "{kernel}: {page:?}");
            let listed = variables.unwrap_or_else(|e| panic!("{kernel}: Variables failed: {e:#}"));
            assert!(
                listed.variables.iter().any(|v| v.name == "genes"),
                "{kernel}: {listed:?}"
            );
            assert!(completes(kernel, &matches), "{kernel}: {matches:?}");
            if queued {
                let ended = ends(&mut client, &runs).await;
                let ran = ["first 1", "second 1"].map(|said| ("ok".to_owned(), said.to_owned()));
                assert_eq!(ended, ran, "{kernel}");
            }
            client.unsubscribe(&session).await.unwrap();
        }
        client.shutdown(&session).await.unwrap();
    }
}

#[tokio::test]
async fn a_read_dropped_by_the_users_error_is_asked_again() {
    let kernels = common::installed(&KERNELS).await;
    for &kernel in &kernels {
        let dir = common::tempdir().unwrap();
        let daemon = TestDaemon::start(dir.path()).await;
        let mut client = daemon.client().await;
        let session = client.start_session(kernel, None).await.unwrap().id;
        if kernel == "python3" && !has_pandas(&mut client, &session, kernels.len()).await {
            client.shutdown(&session).await.unwrap();
            continue;
        }
        let code = code(kernel);
        assert_eq!(
            run(&mut client, &session, code.table, None, None).await,
            "ok"
        );
        for (turn, stopped) in [(1, false), (2, true)] {
            client.subscribe(&session, None).await.unwrap();
            let fails = if stopped { code.sleeps } else { code.fails };
            let mut runs = vec![client.execute(&session, fails, None).await.unwrap().run];
            for (name, quiet) in [("read", true), ("own", false), ("other", true)] {
                let code = (code.count)(name);
                let sent = if quiet {
                    client.execute_quietly(&session, &code).await
                } else {
                    client.execute(&session, &code, None).await
                };
                runs.push(sent.unwrap().run);
            }
            if stopped {
                tokio::time::sleep(Duration::from_millis(500)).await;
                client.interrupt(&session).await.unwrap();
            }
            let ended = ends(&mut client, &runs).await;
            // Ark calls code that was interrupted "ok".
            let failed = if stopped && kernel == "ark" {
                "ok"
            } else {
                "error"
            };
            assert_eq!(ended[0].0, failed, "{kernel}: {ended:?}");
            let ok = |said: String| ("ok".to_owned(), said);
            assert_eq!(ended[1], ok(format!("read {turn}")), "{kernel}");
            assert_eq!(ended[3], ok(format!("other {turn}")), "{kernel}");
            // The user's own code is as each kernel has it.
            if kernel == "ark" {
                assert_eq!(ended[2], ok(format!("own {turn}")));
            } else {
                assert_eq!(ended[2], ("aborted".to_owned(), String::new()), "{kernel}");
            }
            client.unsubscribe(&session).await.unwrap();
        }
        client.shutdown(&session).await.unwrap();
    }
}

/// Every order of three among the user's code and Sandhill's reads, each
/// failing or not, all waiting at once: the first waits for a file that is
/// there once the others are sent.
#[tokio::test]
async fn every_order_of_reads_and_code_keeps_the_rule() {
    for kernel in common::installed(&KERNELS).await {
        let dir = common::tempdir().unwrap();
        let daemon = TestDaemon::start(dir.path()).await;
        let mut client = daemon.client().await;
        let session = client.start_session(kernel, None).await.unwrap().id;
        let python = kernel == "python3";
        client.subscribe(&session, None).await.unwrap();
        for order in 0..64usize {
            let kinds =
                [order / 16, order / 4 % 4, order % 4].map(|kind| (kind < 2, kind % 2 == 1));
            let sent = dir.path().join(format!("sent-{order}"));
            let there = serde_json::json!(sent);
            let wait = if python {
                format!("import os, time\nwhile not os.path.exists({there}): time.sleep(0.01)")
            } else {
                format!("while (!file.exists({there})) Sys.sleep(0.01)")
            };
            let mut runs = vec![client.execute_quietly(&session, &wait).await.unwrap().run];
            let mut said = Vec::new();
            for (at, (quiet, fails)) in kinds.into_iter().enumerate() {
                let name = format!("n{order}_{at}");
                let mut code = (code(kernel).count)(&name);
                if fails {
                    code += if python {
                        "\nraise ValueError('gone')"
                    } else {
                        "; stop('gone')"
                    };
                }
                let run = if quiet {
                    client.execute_quietly(&session, &code).await
                } else {
                    client.execute(&session, &code, None).await
                };
                runs.push(run.unwrap().run);
                said.push(format!("{name} 1"));
            }
            std::fs::write(&sent, "").unwrap();
            let ended = ends(&mut client, &runs).await;
            let mut dropping = false;
            for (at, (quiet, fails)) in kinds.into_iter().enumerate() {
                let (status, printed) = &ended[at + 1];
                let expected = match (quiet, fails) {
                    (false, _) if dropping && kernel != "ark" => "aborted",
                    (_, true) => "error",
                    _ => "ok",
                };
                assert_eq!(status, expected, "{kernel} {kinds:?}: {ended:?}");
                assert_eq!(
                    printed.contains(&said[at]),
                    expected != "aborted",
                    "{kernel} {kinds:?}: {ended:?}"
                );
                dropping |= !quiet && status == "error";
            }
        }
        client.shutdown(&session).await.unwrap();
    }
}

/// A daemon that comes back asks the kernel when the code left running is
/// over. IRkernel drops that question too when the code fails.
#[tokio::test]
async fn a_session_whose_code_failed_after_a_restart_is_not_busy_for_ever() {
    let kernels = common::installed(&KERNELS).await;
    for &kernel in &kernels {
        let dir = common::tempdir().unwrap();
        let daemon = TestDaemon::start(dir.path()).await;
        let mut client = daemon.client().await;
        let session = client.start_session(kernel, None).await.unwrap().id;
        if kernel == "python3" && !has_pandas(&mut client, &session, kernels.len()).await {
            client.shutdown(&session).await.unwrap();
            continue;
        }
        let code = code(kernel);
        assert_eq!(
            run(&mut client, &session, code.table, None, None).await,
            "ok"
        );
        let long = code.fails.replace("sleep(1)", "sleep(4)");
        client.execute(&session, &long, None).await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        drop(client);
        daemon.leave_kernels();

        let daemon = TestDaemon::start(dir.path()).await;
        let mut client = daemon.client().await;
        let info = client.list_sessions().await.unwrap();
        assert_eq!(
            info[0].pending_runs, 1,
            "{kernel}: the code was over too soon"
        );
        let matches = completion(&client, &session, code.completes).await;
        assert!(completes(kernel, &matches), "{kernel}: {matches:?}");
        let status = run(&mut client, &session, &(code.count)("own"), None, None).await;
        assert_eq!(status, "ok", "{kernel}");
        client.shutdown(&session).await.unwrap();
    }
}

/// A session of the test's own, to stop single runs in.
struct Own {
    session: SessionHandle,
    journal: Arc<Journal>,
    events: tokio::sync::broadcast::Receiver<Event>,
    ended: HashMap<String, String>,
}

impl Own {
    async fn start(kernel: &str, dir: &Path) -> Self {
        let blobs = BlobStore::new(dir.join("blobs"));
        let journal = Arc::new(Journal::open(&dir.join("journal.sqlite"), blobs).unwrap());
        let kernels = dir.join("kernels");
        std::fs::create_dir_all(&kernels).unwrap();
        let start = Start::default();
        let session = SessionHandle::start(journal.clone(), &kernels, kernel, dir, start)
            .await
            .unwrap();
        let events = session.subscribe();
        Self {
            session,
            journal,
            events,
            ended: HashMap::new(),
        }
    }

    async fn send(&self, code: &str, quiet: bool) -> String {
        let sent = self
            .session
            .execute(code.into(), None, quiet, None, None)
            .await;
        sent.unwrap().run
    }

    /// How a run ended, once it has.
    async fn end(&mut self, run: &str) -> String {
        while !self.ended.contains_key(run) {
            let event = tokio::time::timeout(TIMEOUT, self.events.recv()).await;
            let event = event.expect("a run never ended").unwrap();
            if event.msg_type == EVENT_RUN_FINISHED {
                let status = event.content["status"].as_str().unwrap().to_owned();
                self.ended.insert(event.run.unwrap(), status);
            }
        }
        self.ended[run].clone()
    }

    /// What a run has printed so far.
    fn printed(&self, run: &str) -> String {
        let events = self.journal.run_events(run, i64::MAX).unwrap();
        let streams = events.iter().filter(|(kind, _)| kind == "stream");
        streams.filter_map(|(_, c)| c["text"].as_str()).collect()
    }
}

/// A quiet run that is being stopped isn't asked again: it never runs.
#[tokio::test]
async fn a_dropped_run_that_was_stopped_stays_stopped() {
    for kernel in common::installed(&["ir", "python3"]).await {
        let dir = common::tempdir().unwrap();
        let mut own = Own::start(kernel, dir.path()).await;
        let code = code(kernel);
        own.send(code.table, true).await;
        let fails = own.send(code.fails, false).await;
        let stopped = own.send(&(code.count)("stopped"), true).await;
        let read = own.send(&(code.count)("read"), true).await;
        own.session.stop_run(&stopped).await.unwrap();
        assert_eq!(own.end(&fails).await, "error", "{kernel}");
        assert_eq!(own.end(&stopped).await, "aborted", "{kernel}");
        assert_eq!(own.end(&read).await, "ok", "{kernel}");
        assert_eq!(own.printed(&stopped), "", "{kernel}");
        own.session.shutdown().await.unwrap();
    }
}

/// Stop on a run that was asked again reaches that run, whatever the kernel
/// said of the one it dropped, and none of the user's code beside it.
#[tokio::test]
async fn stop_reaches_only_the_run_that_was_asked_again() {
    for kernel in common::installed(&["ir", "python3"]).await {
        let dir = common::tempdir().unwrap();
        let mut own = Own::start(kernel, dir.path()).await;
        let code = code(kernel);
        own.send(code.table, true).await;
        // Stopped while it runs.
        let fails = own.send(code.fails, false).await;
        let sleeps = format!("{}\n{}", (code.count)("asleep"), code.sleeps);
        let read = own.send(&sleeps, true).await;
        assert_eq!(own.end(&fails).await, "error", "{kernel}");
        let asleep = async {
            while !own.printed(&read).contains("asleep 1") {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(TIMEOUT, asleep)
            .await
            .expect("the read was never asked again");
        let after = own.send(&(code.count)("after"), false).await;
        own.session.stop_run(&read).await.unwrap();
        assert_eq!(own.end(&read).await, "error", "{kernel}");
        assert_eq!(own.end(&after).await, "ok", "{kernel}");
        assert_eq!(own.printed(&after).trim(), "after 1", "{kernel}");

        // Stopped while it waits behind the user's code, which goes on.
        let fails = own.send(code.fails, false).await;
        let read = own.send(&(code.count)("read"), true).await;
        assert_eq!(own.end(&fails).await, "error", "{kernel}");
        let long = format!("{}\n{0}\n{}", code.wait, (code.count)("long"));
        let long = own.send(&long, false).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        own.session.stop_run(&read).await.unwrap();
        assert_eq!(own.end(&long).await, "ok", "{kernel}");
        assert_eq!(own.printed(&long).trim(), "long 1", "{kernel}");
        own.end(&read).await;
        own.session.shutdown().await.unwrap();
    }
}
