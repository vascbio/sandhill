//! Stop on a Guide step's run in R's and Python's real kernels
//! (`SessionHandle::stop_run`, Juanjose, 2026-12-22), and the Console's Stop
//! outside the code it is meant for (`SessionHandle::interrupt`). A kernel
//! that hasn't taken the run up yet drops an interrupt, so the start is held
//! still here: Stop is sure to come first. `app/tests/guide_stop.rs` presses
//! the Guide's own Stop. And a run given to a kernel that has just ended.
//! Missing kernels skip with a message.

use crate::common;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sandhill_daemon::blobs::BlobStore;
use sandhill_daemon::journal::Journal;
use sandhill_daemon::kernel;
use sandhill_daemon::session::{SessionHandle, Start};
use sandhill_proto::{EVENT_RUN_FINISHED, EVENT_SESSION_ENDED, Event, RunFinished, skips};
use tokio::sync::broadcast::Receiver;

const SOON: Duration = Duration::from_secs(20);

struct Kernel {
    session: SessionHandle,
    journal: Arc<Journal>,
    _dir: common::TempDir,
}

impl Kernel {
    async fn start(name: &str) -> Self {
        let dir = common::tempdir().unwrap();
        let kernels = dir.path().join("kernels");
        std::fs::create_dir_all(&kernels).unwrap();
        let blobs = BlobStore::new(dir.path().join("blobs"));
        let journal = Arc::new(Journal::open(&dir.path().join("journal.sqlite"), blobs).unwrap());
        let start = Start::default();
        let session = SessionHandle::start(journal.clone(), &kernels, name, dir.path(), start)
            .await
            .unwrap();
        Self {
            session,
            journal,
            _dir: dir,
        }
    }

    fn pid(&self) -> u32 {
        let sessions = self.journal.sessions().unwrap();
        let mine = sessions.iter().find(|record| record.id == self.session.id);
        mine.and_then(|record| record.pid).unwrap()
    }

    fn signal(&self, signal: &str) {
        let sent = std::process::Command::new("/bin/kill")
            .args([signal, &self.pid().to_string()])
            .status();
        assert!(sent.unwrap().success());
    }

    /// Whether its process still is one, not only what the daemon hasn't
    /// taken note of yet.
    fn is_there(&self) -> bool {
        let state = std::process::Command::new("/bin/ps")
            .args(["-o", "stat=", "-p", &self.pid().to_string()])
            .output();
        let state = String::from_utf8(state.unwrap().stdout).unwrap();
        !state.trim().is_empty() && !state.contains('Z')
    }

    async fn execute(&self, code: &str) -> (String, Receiver<Event>) {
        let events = self.session.subscribe();
        let run = self.session.execute(code.into(), None, false, None, None);
        (run.await.unwrap().run, events)
    }

    /// Runs `code`, which must work.
    async fn works(&self, code: &str) {
        let (run, mut events) = self.execute(code).await;
        let status = ended(&run, &mut events).await;
        assert_eq!(
            status,
            "ok",
            "{code}: {:?}",
            self.journal.run_events(&run, i64::MAX)
        );
    }
}

impl Drop for Kernel {
    fn drop(&mut self) {
        // Tests own these kernels; never leave one behind after an assertion.
        if self.session.is_running() {
            kernel::kill_process_group(self.pid());
            self.session.detach();
        }
    }
}

/// How `run` ended, long before its code would have. Ark says "ok" of an
/// interrupted run too, so the time tells, not the status.
async fn ended(run: &str, events: &mut Receiver<Event>) -> String {
    let finished = async {
        loop {
            let event = events.recv().await.unwrap();
            if event.run.as_deref() == Some(run) && event.msg_type == EVENT_RUN_FINISHED {
                let finished: RunFinished = serde_json::from_value(event.content).unwrap();
                return finished.status;
            }
        }
    };
    tokio::time::timeout(SOON, finished)
        .await
        .expect("the run went on after Stop")
}

/// Stop before the kernel takes the run up, in the middle of it, on code
/// that lets the first interrupt pass, and after it ended; `short` takes
/// three seconds.
async fn stops(name: &str, long: &str, stubborn: &str, short: &str) {
    eprintln!("testing {name}");
    let kernel = Kernel::start(name).await;
    kernel.works("1 + 1").await;

    kernel.signal("-STOP");
    let (run, mut events) = kernel.execute(long).await;
    kernel.session.stop_run(&run).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    kernel.signal("-CONT");
    ended(&run, &mut events).await;
    kernel.works("1 + 1").await;

    for code in [long, stubborn] {
        let (run, mut events) = kernel.execute(code).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        kernel.session.stop_run(&run).await.unwrap();
        // Asked twice, it is stopped once.
        kernel.session.stop_run(&run).await.unwrap();
        ended(&run, &mut events).await;
        kernel.works("1 + 1").await;
    }

    // A run that has ended is left alone, and so is the next one.
    let (run, mut events) = kernel.execute("1 + 1").await;
    assert_eq!(ended(&run, &mut events).await, "ok");
    kernel.session.stop_run(&run).await.unwrap();
    let started = Instant::now();
    kernel.works(short).await;
    assert!(started.elapsed() > Duration::from_secs(2), "{name}");
}

/// The test's kernels of `language`: IRkernel and Ark both run R.
async fn kernels(language: &str) -> Vec<String> {
    let found: Vec<String> = common::list_kernels()
        .await
        .into_iter()
        .filter(|kernel| kernel.language.eq_ignore_ascii_case(language))
        .map(|kernel| kernel.name)
        .collect();
    if found.is_empty() {
        skips::test(skips::kernel(language));
    }
    found
}

#[tokio::test]
async fn stop_ends_a_run_in_r_at_any_moment() {
    for name in kernels("r").await {
        let stubborn = "tryCatch(Sys.sleep(60), interrupt = function(e) NULL); Sys.sleep(60)";
        stops(&name, "Sys.sleep(60)", stubborn, "Sys.sleep(3)").await;
    }
}

#[tokio::test]
async fn stop_ends_a_run_in_python_at_any_moment() {
    for name in kernels("python").await {
        let stubborn = "import time\ntry:\n    time.sleep(60)\nexcept KeyboardInterrupt:\n    \
                        pass\ntime.sleep(60)";
        let long = "import time; time.sleep(60)";
        stops(&name, long, stubborn, "time.sleep(3)").await;
    }
}

/// The Console's Stop (`SessionHandle::interrupt`) as a new session is still
/// at Sandhill's own code, which goes first: the run ends, the session stays,
/// and so does what that code set up.
async fn stops_from_the_start(name: &str, long: &str, set_up: &str) {
    eprintln!("testing {name}");
    let kernel = Kernel::start(name).await;
    kernel.signal("-STOP");
    let (run, mut events) = kernel.execute(long).await;
    kernel.session.interrupt().await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    kernel.signal("-CONT");
    ended(&run, &mut events).await;
    kernel.works(set_up).await;
}

#[tokio::test]
async fn stop_right_after_a_start_leaves_the_session_as_it_was() {
    for name in kernels("r").await {
        let set_up = r#"stopifnot(is.function(getOption("shiny.launch.browser")))"#;
        stops_from_the_start(&name, "Sys.sleep(60)", set_up).await;
    }
    for name in kernels("python").await {
        let long = "import time; time.sleep(60)";
        let set_up = "import sys; assert sys.breakpointhook is sys.__breakpointhook__";
        stops_from_the_start(&name, long, set_up).await;
    }
}

/// Waits for the file that says a kernel is held at its moment.
async fn there(file: &Path) {
    let started = Instant::now();
    while !file.exists() {
        assert!(started.elapsed() < SOON, "{} never came", file.display());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// IRkernel heeds an interrupt only in the user's code. One that came before
/// it, or after it while the last figure was drawn, ended R itself.
#[tokio::test]
async fn stop_outside_the_code_leaves_r_alive() {
    let mut found = kernels("r").await;
    let mut irkernels = Vec::new();
    for name in found.drain(..) {
        let spec = common::find_kernel(&name, None).await.unwrap().kernelspec;
        if spec.argv.iter().any(|arg| arg.contains("IRkernel")) {
            irkernels.push(name);
        }
    }
    let Some(name) = irkernels.first() else {
        skips::test("IRkernel isn't installed");
        return;
    };
    let kernel = Kernel::start(name).await;
    let held = kernel._dir.path().join("held");
    // At work, as with a figure: in `Sys.sleep` R always heeds an interrupt.
    let hold = format!(
        "hold <- function() {{ file.create({held}); while (file.exists({held})) sum(rnorm(1e4)) }}",
        held = serde_json::json!(held)
    );
    kernel.works(&hold).await;
    kernel.works("kept <- 42").await;

    // Before the code: IRkernel first puts its own `readline` in place.
    kernel
        .works(
            r#"local({
  executor <- environment(getOption("jupyter.base_display_func"))
  put <- get("replace_in_package", envir = executor)
  assign("replace_in_package", function(...) {
    rm("replace_in_package", envir = executor)
    hold()
    put(...)
  }, envir = executor)
})"#,
        )
        .await;
    let (run, mut events) = kernel.execute("Sys.sleep(60)").await;
    there(&held).await;
    kernel.session.interrupt().await.unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    std::fs::remove_file(&held).unwrap();
    ended(&run, &mut events).await;
    kernel.works("stopifnot(kept == 42)").await;

    // After it: IRkernel draws the last figure once the code is over.
    let figure = "drawDetails.held <- function(x, recording) hold()\n\
                  registerS3method(\"drawDetails\", \"held\", drawDetails.held, \
                  envir = asNamespace(\"grid\"))\n\
                  grid::grid.newpage(); grid::grid.draw(grid::grob(cl = \"held\"))";
    let (run, mut events) = kernel.execute(figure).await;
    there(&held).await;
    std::fs::remove_file(&held).unwrap();
    // Drawn on the screen's own device; now again for the picture.
    there(&held).await;
    kernel.session.interrupt().await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    std::fs::remove_file(&held).unwrap();
    ended(&run, &mut events).await;
    kernel.works("stopifnot(kept == 42)").await;
}

/// ipykernel gives a run no answer when the interrupt comes as its code is
/// over and the answer isn't sent yet: the run said "running" for ever.
#[tokio::test]
async fn stop_as_a_run_ends_in_python_ends_it() {
    for name in kernels("python").await {
        eprintln!("testing {name}");
        let kernel = Kernel::start(&name).await;
        let held = kernel._dir.path().join("held");
        let hold = format!(
            r#"
def hold():
    import os, time
    session = get_ipython().kernel.session
    send = session.send
    def held(stream, msg, *args, **kwargs):
        if msg == "execute_reply":
            session.send = send
            open({held}, "w").close()
            while os.path.exists({held}):
                time.sleep(0.05)
        return send(stream, msg, *args, **kwargs)
    session.send = held
"#,
            held = serde_json::json!(held)
        );
        kernel.works(&hold).await;
        let (run, mut events) = kernel.execute("hold(); kept = 42").await;
        there(&held).await;
        // Past the moment in which a Stop waits for the code.
        tokio::time::sleep(Duration::from_secs(1)).await;
        kernel.session.interrupt().await.unwrap();
        ended(&run, &mut events).await;
        kernel.works("assert kept == 42").await;
    }
}

/// Has IRkernel stop at the file `held`, until it is gone, once it has dropped
/// the first of what waits behind a stopped run. It drops what comes in then
/// too, which on a busy computer was the user's next run.
fn holds(held: &Path) -> String {
    format!(
        r#"local({{
  drop <- environment(getOption("jupyter.base_display_func"))$abort_queued_messages
  kernel <- environment(environment(drop)$.drop)
  one <- get("abort_shell_msg", envir = kernel)
  first <- function() {{
    assign("abort_shell_msg", one, envir = kernel)
    one()
    file.create({held})
    while (file.exists({held})) Sys.sleep(0.05)
  }}
  assign("abort_shell_msg", first, envir = kernel)
}})"#,
        held = serde_json::json!(held)
    )
}

/// A daemon that starts again takes the kernel back in the middle of a run
/// that the one before it sent. Stop ends that run too, though this daemon
/// never saw it begin, and the kernel hears what comes after it: Ark took
/// the new connection for a copy of the old one, and never answered again,
/// and IRkernel dropped a run sent before it was done with the stopped one.
async fn goes_on_after_a_restart(name: &str, code: &str, stop: bool) {
    eprintln!("testing {name}, stopped: {stop}");
    let mut kernel = Kernel::start(name).await;
    let held = kernel._dir.path().join("held");
    let spec = common::find_kernel(name, None).await.unwrap().kernelspec;
    let irkernel = spec.argv.iter().any(|arg| arg.contains("IRkernel"));
    let first = if irkernel { &holds(&held) } else { "1 + 1" };
    kernel.works(first).await;
    let (run, _) = kernel.execute(code).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    kernel.session.detach();
    let sessions = kernel.journal.sessions().unwrap();
    let mine = sessions.into_iter().find(|r| r.id == kernel.session.id);
    let again = SessionHandle::reattach(kernel.journal.clone(), mine.unwrap()).await;
    kernel.session = again.unwrap();
    let mut events = kernel.session.subscribe();
    if stop {
        kernel.session.stop_run(&run).await.unwrap();
    }
    if stop && irkernel {
        let started = Instant::now();
        while !held.exists() {
            assert!(started.elapsed() < SOON, "IRkernel dropped nothing");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let early = ended(&run, &mut events);
        let early = tokio::time::timeout(Duration::from_secs(1), early).await;
        assert!(early.is_err(), "the run was over before IRkernel was");
        std::fs::remove_file(&held).unwrap();
    }
    ended(&run, &mut events).await;
    kernel.works("1 + 1").await;
}

#[tokio::test]
async fn r_goes_on_after_a_restart_in_the_middle_of_a_run() {
    for name in kernels("r").await {
        goes_on_after_a_restart(&name, "Sys.sleep(60)", true).await;
        goes_on_after_a_restart(&name, "Sys.sleep(4)", false).await;
    }
}

#[tokio::test]
async fn python_goes_on_after_a_restart_in_the_middle_of_a_run() {
    for name in kernels("python").await {
        goes_on_after_a_restart(&name, "import time; time.sleep(60)", true).await;
        goes_on_after_a_restart(&name, "import time; time.sleep(4)", false).await;
    }
}

/// R or Python has ended, which the daemon only looks at every two seconds. A
/// run pressed before it has looked was given to nobody: it is refused, so
/// that it can be run again, nothing of it is written down, and the session
/// is over.
#[tokio::test]
async fn a_run_isnt_given_to_a_kernel_that_has_just_ended() {
    for name in [kernels("r").await, kernels("python").await].concat() {
        eprintln!("testing {name}");
        let kernel = Kernel::start(&name).await;
        kernel.works("1 + 1").await;
        let id = &kernel.session.id;
        let runs = || kernel.journal.console_runs(id, 100).unwrap().len();
        let before = runs();
        let mut events = kernel.session.subscribe();
        kernel.signal("-KILL");
        while kernel.is_there() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        let run = kernel
            .session
            .execute("1 + 2".into(), None, false, None, None);
        let refused = run.await.map(|run| run.run).unwrap_err().to_string();
        assert!(sandhill_proto::is_not_run(&refused), "{name}: {refused}");
        assert_eq!(runs(), before, "{name}: the run is written down");
        assert!(!kernel.session.is_running(), "{name}");
        let event = tokio::time::timeout(SOON, events.recv()).await;
        assert_eq!(event.unwrap().unwrap().msg_type, EVENT_SESSION_ENDED);
    }
}
