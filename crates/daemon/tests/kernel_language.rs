//! Live-kernel language requests and Ark's TCP LSP handshake. Missing kernels
//! skip explicitly.

use crate::common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use sandhill_daemon::blobs::BlobStore;
use sandhill_daemon::journal::Journal;
use sandhill_daemon::kernel;
use sandhill_daemon::session::{SessionHandle, Start};
use sandhill_daemon::{Daemon, StateDir};
use sandhill_proto::client::Client;
use sandhill_proto::{
    Call, EVENT_RUN_FINISHED, EVENT_RUN_STARTED, IsCompleteReply, RunFinished, SessionInfo,
    SessionStatus, skips,
};
use serde_json::json;
use tokio::net::UnixListener;

const TIMEOUT: Duration = Duration::from_secs(90);

struct TestSession {
    session: SessionHandle,
    journal: Arc<Journal>,
    _dir: common::TempDir,
}

impl TestSession {
    async fn start(name: &str) -> Option<Self> {
        if !common::have_kernel(name).await {
            return None;
        }
        let dir = common::tempdir().unwrap();
        let kernels = dir.path().join("kernels");
        std::fs::create_dir_all(&kernels).unwrap();
        let journal = Arc::new(
            Journal::open(
                &dir.path().join("journal.sqlite"),
                BlobStore::new(dir.path().join("blobs")),
            )
            .unwrap(),
        );
        let session = SessionHandle::start(
            journal.clone(),
            &kernels,
            name,
            dir.path(),
            Start::default(),
        )
        .await
        .unwrap();
        Some(Self {
            session,
            journal,
            _dir: dir,
        })
    }

    async fn run(&self, code: &str) -> RunFinished {
        let mut events = self.session.subscribe();
        let run = self
            .session
            .execute(code.into(), None, false, None, None)
            .await
            .unwrap();
        tokio::time::timeout(TIMEOUT, async {
            loop {
                let event = events.recv().await.unwrap();
                if event.run.as_deref() == Some(run.run.as_str())
                    && event.msg_type == EVENT_RUN_FINISHED
                {
                    let finished: RunFinished = serde_json::from_value(event.content).unwrap();
                    assert_eq!(finished.status, "ok");
                    return finished;
                }
            }
        })
        .await
        .expect("kernel execution timed out")
    }
}

impl Drop for TestSession {
    fn drop(&mut self) {
        // Tests own these kernels; never leave one behind after an assertion.
        if self.session.is_running() {
            for record in self.journal.sessions().unwrap_or_default() {
                if record.id == self.session.id
                    && let Some(pid) = record.pid
                {
                    kernel::kill_process_group(pid);
                }
            }
            self.session.detach();
        }
    }
}

async fn ark_kernel() -> Option<String> {
    for info in common::list_kernels().await {
        let Ok(spec) = common::find_kernel(&info.name, None).await else {
            continue;
        };
        if spec.kernelspec.language.eq_ignore_ascii_case("r")
            && spec.kernelspec.argv.first().is_some_and(|program| {
                Path::new(program)
                    .file_name()
                    .is_some_and(|name| name == "ark")
            })
        {
            return Some(info.name);
        }
    }
    skips::test(skips::kernel("ark"));
    None
}

async fn draft_session(kernel: &str) -> Option<(Client, String, common::TempDir)> {
    if !common::have_kernel(kernel).await {
        return None;
    }
    let dir = common::tempdir().unwrap();
    let daemon = Daemon::open(StateDir::new(dir.path().join("state")))
        .await
        .unwrap();
    let (socket, peer) = tokio::net::UnixStream::pair().unwrap();
    let (reader, writer) = peer.into_split();
    tokio::spawn(daemon.serve_connection(reader, writer));
    let (reader, writer) = socket.into_split();
    let client = Client::new(reader, writer);
    let cwd = dir.path().canonicalize().unwrap();
    let cwd = cwd.to_str().unwrap();
    client.trust_folder(cwd).await.unwrap();
    let session = client.start_session(kernel, Some(cwd)).await.unwrap().id;
    client.subscribe(&session, None).await.unwrap();
    Some((client, session, dir))
}

async fn check_draft(client: &Client, session: &str, code: &str) -> IsCompleteReply {
    tokio::time::timeout(
        Duration::from_secs(2),
        client.call(Call::IsComplete {
            session: session.into(),
            code: code.into(),
            checked: false,
        }),
    )
    .await
    .expect("the daemon did not bound the draft check")
    .unwrap()
}

async fn check_idle_draft(client: &Client, session: &str, code: &str) -> IsCompleteReply {
    // The shell reply can arrive before the kernel's idle status on IOPub.
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let reply = check_draft(client, session, code).await;
            if reply != IsCompleteReply::Unknown {
                return reply;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("kernel kept returning unknown for {code:?}"))
}

#[tokio::test]
async fn ipykernel_checks_console_drafts_through_the_daemon() {
    let Some((client, session, _dir)) = draft_session("python3").await else {
        return;
    };
    assert_eq!(
        check_idle_draft(&client, &session, "def f():").await,
        IsCompleteReply::Incomplete {
            indent: Some("    ".into())
        }
    );
    assert_eq!(
        check_idle_draft(&client, &session, "x = 1").await,
        IsCompleteReply::Complete
    );
    assert_eq!(
        check_idle_draft(&client, &session, "if True print(1)").await,
        IsCompleteReply::Invalid
    );
    assert!(
        client
            .session_runs(&session, None)
            .await
            .unwrap()
            .runs
            .is_empty()
    );
    client.shutdown(&session).await.unwrap();
}

#[tokio::test]
async fn ark_checks_console_drafts_through_the_daemon() {
    let Some(name) = ark_kernel().await else {
        return;
    };
    let Some((client, session, _dir)) = draft_session(&name).await else {
        return;
    };
    assert!(matches!(
        check_idle_draft(&client, &session, "score <- function(x) {").await,
        IsCompleteReply::Incomplete { .. }
    ));
    assert_eq!(
        check_idle_draft(&client, &session, "1 + 1").await,
        IsCompleteReply::Complete
    );
    assert_eq!(
        check_idle_draft(&client, &session, "1 + )").await,
        IsCompleteReply::Invalid
    );
    assert!(
        client
            .session_runs(&session, None)
            .await
            .unwrap()
            .runs
            .is_empty()
    );
    client.shutdown(&session).await.unwrap();
}

async fn wait_for_wire_run(client: &mut Client, run: &str) {
    tokio::time::timeout(TIMEOUT, async {
        loop {
            let event = client.next_event().await.unwrap();
            if event.run.as_deref() == Some(run) && event.msg_type == EVENT_RUN_FINISHED {
                assert_eq!(event.content["status"], "ok");
                break;
            }
        }
    })
    .await
    .expect("kernel execution timed out");
}

#[tokio::test]
async fn ipykernel_console_draft_check_is_bounded_for_busy_and_slow_kernels() {
    let Some((mut client, session, _dir)) = draft_session("python3").await else {
        return;
    };
    let setup = client
        .execute(
            &session,
            r#"import time
kernel = get_ipython().kernel
original = kernel.do_is_complete
def slow_is_complete(code):
    time.sleep(3)
    return original(code)
kernel.do_is_complete = slow_is_complete
time.sleep(3)"#,
            None,
        )
        .await
        .unwrap();
    let started = tokio::time::Instant::now();
    assert_eq!(
        check_draft(&client, &session, "x = 1").await,
        IsCompleteReply::Unknown
    );
    assert!(started.elapsed() < Duration::from_secs(1));
    wait_for_wire_run(&mut client, &setup.run).await;

    let started = tokio::time::Instant::now();
    assert_eq!(
        check_draft(&client, &session, "def f():").await,
        IsCompleteReply::Unknown
    );
    assert!(started.elapsed() >= Duration::from_millis(900));
    // Checked (Q1458 B), the checker answers when the kernel doesn't in
    // time, long before the kernel's three seconds.
    let started = tokio::time::Instant::now();
    assert_eq!(
        ask(&client, &session, "def f():", true).await,
        IsCompleteReply::Incomplete {
            indent: Some("    ".into())
        }
    );
    assert!(started.elapsed() < Duration::from_millis(2500));

    // The Console can submit the draft while the late reply is still pending.
    let run = tokio::time::timeout(
        Duration::from_secs(1),
        client.execute(&session, "kernel.do_is_complete = original", None),
    )
    .await
    .expect("the timed-out draft check blocked the daemon")
    .unwrap();
    wait_for_wire_run(&mut client, &run.run).await;
    assert_eq!(
        check_idle_draft(&client, &session, "x = 1").await,
        IsCompleteReply::Complete
    );
    client.shutdown(&session).await.unwrap();
}

/// A draft checked while the kernel is busy (Juanjose, 2026-12-17, Q1458
/// B): the session's own R or Python, started apart from the kernel and
/// running nothing, answers.
async fn ask(client: &Client, session: &str, code: &str, checked: bool) -> IsCompleteReply {
    tokio::time::timeout(
        Duration::from_secs(30),
        client.call(Call::IsComplete {
            session: session.into(),
            code: code.into(),
            checked,
        }),
    )
    .await
    .expect("the daemon did not bound the checked draft")
    .unwrap()
}

/// An answer as the Console reads it: Ark gives R's `+` as the indent,
/// which the Console drops; the checker gives none.
fn as_read(reply: IsCompleteReply) -> IsCompleteReply {
    match reply {
        IsCompleteReply::Incomplete { indent } => IsCompleteReply::Incomplete {
            indent: indent.filter(|i| i.chars().all(|c| c == ' ' || c == '\t')),
        },
        other => other,
    }
}

/// The checker of `session`: a child of this process (the daemon runs in
/// it) named by its label and the session's id.
fn checker_of(session: &str) -> Option<u32> {
    let me = std::process::id().to_string();
    let children = std::process::Command::new("pgrep")
        .args(["-P", &me])
        .output()
        .ok()?;
    String::from_utf8_lossy(&children.stdout)
        .split_whitespace()
        .filter_map(|pid| pid.parse::<u32>().ok())
        .find(|pid| {
            std::process::Command::new("ps")
                .args(["-ww", "-o", "command=", "-p", &pid.to_string()])
                .output()
                .is_ok_and(|out| {
                    let command = String::from_utf8_lossy(&out.stdout);
                    command.contains("sandhill-check") && command.contains(session)
                })
        })
}

/// Whether process `pid` has ended (and been reaped, or is waiting to be).
fn ended(pid: u32) -> bool {
    std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .is_ok_and(|out| {
            let stat = String::from_utf8_lossy(&out.stdout);
            stat.trim().is_empty() || stat.trim_start().starts_with('Z')
        })
}

async fn wait_ended(pid: u32) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !ended(pid) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the checker {pid} outlived its session"));
}

struct BusyCase<'a> {
    kernel: &'a str,
    /// A variable whose read takes two seconds.
    slow: &'a str,
    /// The user's code, running five seconds.
    sleep: &'a str,
    unfinished: &'a str,
    /// What the checker says of it.
    expected: IsCompleteReply,
    finished: &'a str,
    /// Drafts the checker and the kernel must agree on.
    drafts: &'a [&'a str],
}

/// While the user's code runs, and while the Variables list is read, a
/// checked question is answered at once, as the kernel answers it when
/// free; when the session ends, so does the checker.
async fn drafts_are_checked_while_busy(case: BusyCase<'_>) {
    let Some((mut client, session, _dir)) = draft_session(case.kernel).await else {
        return;
    };
    let setup = client.execute(&session, case.slow, None).await.unwrap();
    wait_for_wire_run(&mut client, &setup.run).await;
    // What the kernel says of each draft while it is free; the first
    // question also starts the checker, as the Console's first Enter does.
    let mut kernel_says = Vec::new();
    for draft in case.drafts {
        kernel_says.push(check_idle_draft(&client, &session, draft).await);
    }

    // The user's code runs: the kernel can't answer, the checker does.
    let run = client.execute(&session, case.sleep, None).await.unwrap();
    let started = tokio::time::Instant::now();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        check_draft(&client, &session, case.unfinished).await,
        IsCompleteReply::Unknown
    );
    assert_eq!(
        ask(&client, &session, case.unfinished, true).await,
        case.expected
    );
    assert_eq!(
        ask(&client, &session, case.finished, true).await,
        IsCompleteReply::Complete
    );
    for (draft, said) in case.drafts.iter().zip(&kernel_says) {
        assert_eq!(
            as_read(ask(&client, &session, draft, true).await),
            as_read(said.clone()),
            "{draft:?}"
        );
    }
    // A draft holding a NUL is "invalid" before either R is asked (the
    // daemon says so, as Ark 0.1.252 ends its session on one), and the
    // checker goes on answering.
    assert_eq!(
        ask(&client, &session, "a\u{0}b", true).await,
        IsCompleteReply::Invalid
    );
    assert_eq!(
        ask(&client, &session, case.unfinished, true).await,
        case.expected
    );
    // All answered before the run ended: the checker's answers, not the
    // kernel's.
    let took = started.elapsed();
    assert!(took < Duration::from_millis(4500), "{took:?}");
    wait_for_wire_run(&mut client, &run.run).await;

    // The Variables list is read (two seconds): asked 0.3 s in, answered
    // long before it ends.
    let read = client.call::<serde_json::Value>(Call::ListVariables {
        session: session.clone(),
        path: Vec::new(),
    });
    let asked = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let asked = tokio::time::Instant::now();
        let unchecked = check_draft(&client, &session, case.unfinished).await;
        let checked = ask(&client, &session, case.unfinished, true).await;
        (unchecked, checked, asked.elapsed())
    };
    let (listed, (unchecked, checked, took)) = tokio::join!(read, asked);
    listed.unwrap();
    assert_eq!(unchecked, IsCompleteReply::Unknown);
    assert_eq!(checked, case.expected);
    assert!(took < Duration::from_millis(1000), "{took:?}");
    // Nothing the checker was asked about ran.
    let runs = client.session_runs(&session, None).await.unwrap().runs;
    assert_eq!(runs.len(), 2, "{runs:?}");

    let checker = checker_of(&session).expect("the checker runs");
    client.shutdown(&session).await.unwrap();
    wait_ended(checker).await;
}

#[tokio::test]
async fn ark_drafts_are_checked_while_busy() {
    let Some(name) = ark_kernel().await else {
        return;
    };
    drafts_are_checked_while_busy(BusyCase {
        kernel: &name,
        slow: "makeActiveBinding(\"slow\", function() { Sys.sleep(2); 1 }, globalenv())",
        sleep: "Sys.sleep(5)",
        unfinished: "total <- 1 +",
        expected: IsCompleteReply::Incomplete { indent: None },
        finished: "total <- 1 + 2",
        drafts: &[
            "total <- 1 +",
            "mean(1:3)",
            "1 +* 2",
            "1 + )",
            "x <- \"abc",
            "f <- function(x) {",
            "x |>",
            "\\(x) x + 1",
            "g <- \\(x)",
            "if (TRUE) 1 else",
            "x <- '中文",
            "名字 <- 1 +",
            "`a b` <- 1",
            "x[1",
            "# a comment",
            "r\"(abc",
            "1\n2 +",
            "x <- c(1,\n2,",
        ],
    })
    .await;
}

#[tokio::test]
async fn ipykernel_drafts_are_checked_while_busy() {
    drafts_are_checked_while_busy(BusyCase {
        kernel: "python3",
        slow: "import time\nclass Slow:\n    def __repr__(self):\n        time.sleep(2)\n        return 'slow'\nslow = Slow()",
        sleep: "time.sleep(5)",
        unfinished: "for i in range(3):",
        expected: IsCompleteReply::Incomplete {
            indent: Some("    ".into()),
        },
        finished: "total = 1 + 2",
        drafts: &[
            "for i in range(3):",
            "x = (1,",
            "print(1)",
            "def f(:",
            "if True print(1)",
            "%time 1 + 1",
            "%%time",
            "!ls",
            "x?",
            "def f():\n    return 1",
            "x = \"中文",
            "名字 = (1 +",
            "class A:\n    def f(self):",
            "lambda: (",
            "'''abc",
            "x = 1\n",
        ],
    })
    .await;
}

/// Stopped by force, the session takes its checker with it.
async fn the_checker_ends_when_forced(kernel: &str, sleep: &str, unfinished: &str) {
    let Some((client, session, _dir)) = draft_session(kernel).await else {
        return;
    };
    check_idle_draft(&client, &session, "1").await;
    client.execute(&session, sleep, None).await.unwrap();
    assert!(matches!(
        ask(&client, &session, unfinished, true).await,
        IsCompleteReply::Incomplete { .. }
    ));
    let checker = checker_of(&session).expect("the checker runs");
    client
        .call::<serde_json::Value>(Call::ForceStop {
            session: session.clone(),
        })
        .await
        .unwrap();
    wait_ended(checker).await;
}

#[tokio::test]
async fn ark_s_checker_ends_when_forced() {
    let Some(name) = ark_kernel().await else {
        return;
    };
    the_checker_ends_when_forced(&name, "Sys.sleep(30)", "x <- c(1,").await;
}

#[tokio::test]
async fn ipykernel_s_checker_ends_when_forced() {
    the_checker_ends_when_forced("python3", "import time\ntime.sleep(30)", "x = (1,").await;
}

/// Its kernel gone on its own (a crash, or killed from outside), the
/// session ends, and its checker with it.
async fn the_checker_ends_when_its_kernel_dies(kernel: &str, sleep: &str, unfinished: &str) {
    let Some((client, session, _dir)) = draft_session(kernel).await else {
        return;
    };
    check_idle_draft(&client, &session, "1").await;
    client.execute(&session, sleep, None).await.unwrap();
    assert!(matches!(
        ask(&client, &session, unfinished, true).await,
        IsCompleteReply::Incomplete { .. }
    ));
    let checker = checker_of(&session).expect("the checker runs");
    let pid = client
        .list_sessions()
        .await
        .unwrap()
        .into_iter()
        .find(|info| info.id == session)
        .and_then(|info| info.pid)
        .expect("the kernel's process id");
    // The test started this kernel.
    let killed = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    wait_ended(checker).await;
}

#[tokio::test]
async fn ark_s_checker_ends_when_its_kernel_dies() {
    let Some(name) = ark_kernel().await else {
        return;
    };
    the_checker_ends_when_its_kernel_dies(&name, "Sys.sleep(30)", "x <- c(1,").await;
}

#[tokio::test]
async fn ipykernel_s_checker_ends_when_its_kernel_dies() {
    the_checker_ends_when_its_kernel_dies("python3", "import time\ntime.sleep(30)", "x = (1,")
        .await;
}

/// Runs `code` through the daemon and gives the run's events, to its end.
async fn run_events(
    client: &mut Client,
    session: &str,
    code: &str,
) -> Vec<(String, serde_json::Value)> {
    client.subscribe(session, None).await.unwrap();
    let run = client.execute(session, code, None).await.unwrap().run;
    let mut events = Vec::new();
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let event = client.next_event().await.expect("connection closed");
            if event.run.as_deref() != Some(run.as_str()) {
                continue;
            }
            let end = event.msg_type == EVENT_RUN_FINISHED;
            events.push((event.msg_type, event.content));
            if end {
                break;
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the run of {code:?} never ended: {events:?}"));
    client.unsubscribe(session).await.unwrap();
    events
}

/// A NUL character, pasted or in a file, never reaches the kernel, which it
/// would end (Ark 0.1.252) or leave without an answer (ipykernel): a draft
/// holding one is "invalid", and its run fails at once with the language's
/// own error and the NUL's line, the session going on (Juanjose,
/// 2026-12-18).
async fn a_nul_leaves_the_session_running(
    kernel: &str,
    assign: &str,
    error: fn(usize) -> String,
    works: &str,
) {
    let Some((mut client, session, _dir)) = draft_session(kernel).await else {
        return;
    };
    check_idle_draft(&client, &session, "1").await;
    for checked in [false, true] {
        assert_eq!(
            ask(&client, &session, "a\u{0}b", checked).await,
            IsCompleteReply::Invalid
        );
    }
    for (code, line) in [(assign, 1), ("1 + 1\n\u{0}", 2)] {
        let events = run_events(&mut client, &session, code).await;
        let kinds: Vec<&str> = events.iter().map(|(kind, _)| kind.as_str()).collect();
        // Nothing from the kernel: not even its echo of the code.
        assert_eq!(
            kinds,
            [EVENT_RUN_STARTED, "error", EVENT_RUN_FINISHED],
            "{events:?}"
        );
        let said = error(line);
        assert_eq!(events[1].1["evalue"], json!(said), "{events:?}");
        assert_eq!(events[2].1["status"], json!("error"));
    }
    // The session goes on: it answers (asked again while the kernel is
    // slower than its second, as under a full test run), and runs code. An
    // ended session would fail the question.
    assert_eq!(
        check_idle_draft(&client, &session, "1").await,
        IsCompleteReply::Complete
    );
    let events = run_events(&mut client, &session, works).await;
    assert!(
        events
            .iter()
            .any(|(_, content)| content.to_string().contains("still here")),
        "{events:?}"
    );
    assert_eq!(
        events.last().unwrap().1["status"],
        json!("ok"),
        "{events:?}"
    );
    let info = client
        .list_sessions()
        .await
        .unwrap()
        .into_iter()
        .find(|info| info.id == session)
        .unwrap();
    assert_eq!(info.status, SessionStatus::Running);
}

#[tokio::test]
async fn a_nul_leaves_ark_running() {
    let Some(name) = ark_kernel().await else {
        return;
    };
    a_nul_leaves_the_session_running(
        &name,
        "x <- \"a\u{0}b\"",
        |line| format!("Error:\n! Syntax error: unexpected nul character on line {line}"),
        "paste(\"still\", \"here\")",
    )
    .await;
}

#[tokio::test]
async fn a_nul_leaves_ipykernel_running() {
    a_nul_leaves_the_session_running(
        "python3",
        "x = 'a\u{0}b'",
        |line| format!("source code string cannot contain null bytes (line {line})"),
        "'still ' + 'here'",
    )
    .await;
}

async fn completion_uses_runtime_without_execution(name: &str, setup: &str, prefix: &str) {
    let Some(test) = TestSession::start(name).await else {
        return;
    };
    let first = test.run(setup).await;
    let before = test
        .journal
        .events_since(&test.session.id, 0, 1000)
        .unwrap();
    // A fresh kernel's first completion loads its completer (jedi in
    // ipykernel: 0.19 s here against 0.01 s after), which can pass the
    // 2 s limit on a busy CI machine (macOS, 2026-11-15 and 2026-11-18).
    // Its answer, or its timeout, is not what this test checks.
    let _ = test
        .session
        .complete(prefix.into(), prefix.chars().count())
        .await;
    // The kernel is busy with it until its idle status, which comes on
    // another channel than its reply. The load took 7 s on a slowed Mac, and
    // longer than the 2 s once allowed here on GitHub's (2026-12-30).
    let asked = async {
        loop {
            match test
                .session
                .complete(prefix.into(), prefix.chars().count())
                .await
            {
                Err(err) if err.to_string().starts_with("kernel_busy") => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                reply => break reply.unwrap(),
            }
        }
    };
    let reply = tokio::time::timeout(TIMEOUT, asked).await.expect(
        "the session stayed busy after the kernel's first completion: \
         its completer is still loading, or its idle status never came",
    );
    assert!(
        reply
            .matches
            .iter()
            .any(|item| item == "sandhill_live_completion"),
        "runtime variable missing from completion: {reply:?}"
    );
    assert_eq!(reply.cursor_start, "# café\n".chars().count());
    assert_eq!(reply.cursor_end, prefix.chars().count());
    assert!(reply.metadata.is_object());
    let after = test
        .journal
        .events_since(&test.session.id, 0, 1000)
        .unwrap();
    assert_eq!(
        after.len(),
        before.len(),
        "completion must not enter the journal"
    );
    let second = test.run("1 + 1").await;
    assert_eq!(
        second.execution_count,
        first.execution_count.map(|count| count + 1)
    );
    test.session.shutdown().await.unwrap();
}

#[tokio::test]
async fn ipykernel_completes_live_variables_without_a_run() {
    completion_uses_runtime_without_execution(
        "python3",
        "sandhill_live_completion = 42",
        "# café\nsandhill_live_comp",
    )
    .await;
}

#[tokio::test]
async fn ipykernel_inspects_live_function_signature_without_a_run() {
    let Some(test) = TestSession::start("python3").await else {
        return;
    };
    let first = test
        .run("def sandhill_signature(alpha, beta=2):\n    return alpha")
        .await;
    let before = test
        .journal
        .events_since(&test.session.id, 0, 1000)
        .unwrap()
        .len();
    // The cursor sits after the callee's name, inside `# café\n…(`.
    let code = "# café\nsandhill_signature(1, ";
    let name_end = "# café\nsandhill_signature".chars().count();
    let reply = test.session.inspect(code.into(), name_end).await.unwrap();
    assert!(reply.found, "{reply:?}");
    // IPython colours its help text; compare the plain characters.
    let raw = reply.data["text/plain"].as_str().unwrap_or_default();
    let mut text = String::new();
    let mut escape = false;
    for ch in raw.chars() {
        match ch {
            '\u{1b}' => escape = true,
            'm' if escape => escape = false,
            _ if escape => {}
            _ => text.push(ch),
        }
    }
    assert!(
        text.contains("Signature: sandhill_signature(alpha, beta=2)"),
        "signature missing from inspection: {raw:?}"
    );
    assert_eq!(
        test.journal
            .events_since(&test.session.id, 0, 1000)
            .unwrap()
            .len(),
        before,
        "inspection must not enter the journal"
    );
    let second = test.run("1 + 1").await;
    assert_eq!(
        second.execution_count,
        first.execution_count.map(|count| count + 1)
    );
    test.session.shutdown().await.unwrap();
}

#[tokio::test]
async fn ark_standard_completion_reply_does_not_create_a_run() {
    let Some(name) = ark_kernel().await else {
        return;
    };
    let Some(test) = TestSession::start(&name).await else {
        return;
    };
    let first = test.run("sandhill_live_completion <- 42").await;
    let before = test
        .journal
        .events_since(&test.session.id, 0, 1000)
        .unwrap()
        .len();
    let code = "sandhill_live_comp";
    let reply = test
        .session
        .complete(code.into(), code.len())
        .await
        .unwrap();
    // Ark currently returns an empty standard complete_reply; actual Ark
    // suggestions are exercised through its LSP below, not invented here.
    assert!(reply.metadata.is_object());
    assert!(reply.cursor_start <= reply.cursor_end);
    assert!(reply.cursor_end <= code.len());
    assert_eq!(
        test.journal
            .events_since(&test.session.id, 0, 1000)
            .unwrap()
            .len(),
        before
    );
    let second = test.run("1 + 1").await;
    assert_eq!(
        second.execution_count,
        first.execution_count.map(|count| count + 1)
    );
    test.session.shutdown().await.unwrap();
}

#[tokio::test]
async fn ipykernel_completion_timeout_does_not_block_the_session_actor() {
    let Some(test) = TestSession::start("python3").await else {
        return;
    };
    test.run(
        r#"import time
sandhill_original_complete = get_ipython().kernel.do_complete
def sandhill_slow_complete(code, cursor_pos):
    time.sleep(3)
    return {'matches': [], 'cursor_start': 0, 'cursor_end': cursor_pos, 'metadata': {}, 'status': 'ok'}
get_ipython().kernel.do_complete = sandhill_slow_complete"#,
    )
    .await;
    let before = test
        .journal
        .events_since(&test.session.id, 0, 1000)
        .unwrap()
        .len();
    let started = tokio::time::Instant::now();
    let error = test
        .session
        .complete("sandhill".into(), 8)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("timed out"), "{error}");
    assert!(started.elapsed() < Duration::from_millis(2800));
    assert_eq!(
        test.journal
            .events_since(&test.session.id, 0, 1000)
            .unwrap()
            .len(),
        before
    );
    // Execution is accepted while the timed-out request is still finishing.
    // Its late shell reply must not complete or consume this later run.
    test.run("get_ipython().kernel.do_complete = sandhill_original_complete")
        .await;
    test.session.shutdown().await.unwrap();
}

async fn completion_rejects_busy_kernel(name: &str, code: &str) {
    let Some(test) = TestSession::start(name).await else {
        return;
    };
    test.run("1 + 1").await;
    let mut events = test.session.subscribe();
    let run = test
        .session
        .execute(code.into(), None, false, None, None)
        .await
        .unwrap();
    let started = tokio::time::Instant::now();
    let error = test
        .session
        .complete("sandhill".into(), 8)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "kernel_busy: kernel busy");
    assert!(started.elapsed() < Duration::from_secs(1));
    tokio::time::timeout(TIMEOUT, async {
        loop {
            let event = events.recv().await.unwrap();
            if event.run.as_deref() == Some(run.run.as_str())
                && event.msg_type == EVENT_RUN_FINISHED
            {
                break;
            }
        }
    })
    .await
    .unwrap();
    test.session.shutdown().await.unwrap();
}

#[tokio::test]
async fn ipykernel_completion_rejects_queued_execution_immediately() {
    completion_rejects_busy_kernel("python3", "import time; time.sleep(3)").await;
}

#[tokio::test]
async fn ark_completion_rejects_queued_execution_immediately() {
    let Some(name) = ark_kernel().await else {
        return;
    };
    completion_rejects_busy_kernel(&name, "Sys.sleep(3)").await;
}

#[tokio::test]
async fn ark_lsp_initializes_and_completes_through_the_daemon_wire() {
    let Some(name) = ark_kernel().await else {
        return;
    };
    let dir = common::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project = project
        .canonicalize()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let state = dir.path().join("state");
    let daemon = Daemon::open(StateDir::new(&state)).await.unwrap();
    let socket = state.join("test.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let server = tokio::spawn({
        let daemon = daemon.clone();
        async move {
            let _ = daemon.serve(listener).await;
        }
    });
    let mut client = Client::connect_unix(&socket).await.unwrap();
    let mut messages = client.take_lsp_messages().unwrap();
    client.open_project(&project).await.unwrap();
    client.trust_folder(&project).await.unwrap();
    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: name,
            cwd: Some(project.clone()),
            project: Some(project.clone()),
        })
        .await
        .unwrap();
    client.subscribe(&session.id, None).await.unwrap();
    let run = client.execute(&session.id, "1 + 1", None).await.unwrap();
    tokio::time::timeout(TIMEOUT, async {
        loop {
            let event = client.next_event().await.unwrap();
            if event.run.as_deref() == Some(run.run.as_str())
                && event.msg_type == EVENT_RUN_FINISHED
            {
                assert_eq!(event.content["status"], "ok");
                break;
            }
        }
    })
    .await
    .unwrap();
    let started = client
        .lsp_start(
            &project,
            "r",
            Some("script".into()),
            Some(session.id.clone()),
        )
        .await
        .unwrap();
    assert!(started.capabilities["capabilities"].is_object());
    assert_eq!(
        started.capabilities["capabilities"]["positionEncoding"],
        "utf-16"
    );
    client
        .lsp_send(
            &started.lsp,
            json!({
                "jsonrpc": "2.0", "id": 101, "method": "initialize",
                "params": {"capabilities": {}}
            }),
        )
        .await
        .unwrap();
    let initialized = tokio::time::timeout(TIMEOUT, async {
        loop {
            let message = messages.recv().await.unwrap();
            if message.lsp == started.lsp && message.message["id"] == 101 {
                break message.message;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(initialized["result"], started.capabilities);
    client
        .lsp_send(
            &started.lsp,
            json!({
                "jsonrpc": "2.0", "method": "initialized", "params": {}
            }),
        )
        .await
        .unwrap();
    let uri = format!("file://{project}/completion.R");
    let prefix = "sandhill_wire_comp";
    client
        .lsp_send(
            &started.lsp,
            json!({
                "jsonrpc": "2.0", "method": "textDocument/didOpen",
                "params": {"textDocument": {
                    "uri": uri, "languageId": "r", "version": 1,
                    "text": format!("# café\nsandhill_wire_completion <- 42\n{prefix}")
                }}
            }),
        )
        .await
        .unwrap();
    client
        .lsp_send(
            &started.lsp,
            json!({
                "jsonrpc": "2.0", "id": 102, "method": "textDocument/completion",
                "params": {
                    "textDocument": {"uri": uri},
                    "position": {"line": 2, "character": prefix.encode_utf16().count()}
                }
            }),
        )
        .await
        .unwrap();
    let completion = tokio::time::timeout(TIMEOUT, async {
        loop {
            let message = messages.recv().await.unwrap();
            if message.lsp == started.lsp && message.message["id"] == 102 {
                break message.message;
            }
        }
    })
    .await
    .unwrap();
    assert!(completion.get("error").is_none(), "{completion}");
    let items = completion["result"]
        .as_array()
        .or_else(|| completion["result"]["items"].as_array())
        .expect("Ark did not return completion items");
    assert!(
        items
            .iter()
            .any(|item| item["label"] == "sandhill_wire_completion"),
        "{completion}"
    );
    client
        .lsp_send(
            &started.lsp,
            json!({
                "jsonrpc": "2.0", "method": "textDocument/didClose",
                "params": {"textDocument": {"uri": uri}}
            }),
        )
        .await
        .unwrap();
    client.lsp_stop(&started.lsp).await.unwrap();
    client.shutdown(&session.id).await.unwrap();
    server.abort();
    daemon.detach_all();
}

#[tokio::test]
async fn irkernel_reports_why_ark_language_service_is_unavailable() {
    let Some(test) = TestSession::start("ir").await else {
        return;
    };
    let error = test.session.start_ark_lsp().await.unwrap_err().to_string();
    assert!(error.contains("requires an Ark session"), "{error}");
    assert!(error.contains("IRkernel"), "{error}");
    test.session.shutdown().await.unwrap();
}
