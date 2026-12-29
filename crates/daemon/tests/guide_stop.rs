//! Stop on a Guide step's run in R's and Python's real kernels
//! (`SessionHandle::stop_run`, Juanjose, 2026-12-22), and the Console's Stop
//! outside the code it is meant for (`SessionHandle::interrupt`). A kernel
//! that hasn't taken the run up yet drops an interrupt, so the start is held
//! still here: Stop is sure to come first. `app/tests/guide_stop.rs` presses
//! the Guide's own Stop. And a run given to a kernel that has just ended, or
//! that ends as the daemon starts again.
//! Missing kernels skip with a message.

use crate::common;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sandhill_daemon::blobs::BlobStore;
use sandhill_daemon::journal::Journal;
use sandhill_daemon::kernel;
use sandhill_daemon::session::{SessionHandle, Start};
use sandhill_proto::{
    EVENT_RUN_FINISHED, EVENT_RUN_STARTED, EVENT_SESSION_ENDED, Event, RunFinished, SessionStatus,
    skips,
};
use serde_json::json;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast::Receiver, oneshot};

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

    fn signal(&self, name: &str) {
        signal(self.pid(), name);
    }

    /// What `ps` says of its process: nothing once it is gone.
    fn ps(&self, what: &str) -> String {
        let said = std::process::Command::new("/bin/ps")
            .args(["-o", what, "-p", &self.pid().to_string()])
            .output();
        let said = String::from_utf8(said.unwrap().stdout).unwrap();
        said.trim().to_string()
    }

    /// Whether its process still is one, not only what the daemon hasn't
    /// taken note of yet.
    fn is_there(&self) -> bool {
        let state = self.ps("stat=");
        !state.is_empty() && !state.contains('Z')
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

fn signal(pid: u32, signal: &str) {
    let sent = std::process::Command::new("/bin/kill")
        .args([signal, &pid.to_string()])
        .status();
    assert!(sent.unwrap().success());
}

/// How `run` ended, long before its code would have.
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

    leaves_the_next_lines(&kernel, name).await;
}

/// Stop leaves out the lines after the one that runs, and the run ends as
/// stopped: in the Console, a cell or a chunk (`interrupt`) and in a Guide's
/// step (`stop_run`). In R also when the line never looks for an interrupt.
async fn leaves_the_next_lines(kernel: &Kernel, name: &str) {
    let file = |name: &str| kernel._dir.path().join(name);
    let (begun, go, next) = (file("begun"), file("go"), file("next"));
    let (b, g, n) = (json!(begun), json!(go), json!(next));
    let mut codes = if name.starts_with("python") {
        let code =
            format!("import time\nopen({b}, 'w').close()\ntime.sleep(60)\nopen({n}, 'w').close()");
        vec![code]
    } else {
        // As `solve()` is; `Sys.sleep()` would take the interrupt.
        let deaf = format!("while (!file.exists({g})) NULL");
        vec![
            format!("cat(file = {b})\nSys.sleep(60)\ncat(file = {n})"),
            format!("cat(file = {b})\nsuspendInterrupts({deaf})\ncat(file = {n})"),
        ]
    };
    if name == "ark" {
        // Hold Sandhill's task callback at entry, before suspendInterrupts
        // can protect it. R takes a pending interrupt here occasionally.
        // Shadow the function for this call only, in the callback's own
        // environment. The next Stop needs the callback back.
        kernel.works("saved <- 42").await;
        codes.push(format!(
            r#"local({{
  env <- environment(globalCallingHandlers()$interrupt)
  env$suspendInterrupts <- function(expr) {{
    rm("suspendInterrupts", envir = env)
    cat(file = {b})
    Sys.sleep(60)
  }}
}})
cat(file = {n})"#
        ));
    }
    for code in &codes {
        for step in [false, true] {
            let _ = [&begun, &go].map(std::fs::remove_file);
            let (run, mut events) = kernel.execute(code).await;
            let begins = async {
                while !begun.exists() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            };
            tokio::time::timeout(SOON, begins).await.unwrap();
            // A Stop is held for the first half second of the code
            // (`STOP_AFTER`); this one is to come during the second line.
            tokio::time::sleep(Duration::from_millis(600)).await;
            if step {
                kernel.session.stop_run(&run).await.unwrap();
            } else {
                kernel.session.interrupt().await.unwrap();
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
            std::fs::write(&go, "").unwrap();
            let status = ended(&run, &mut events).await;
            let how = format!("{name}, a step's Stop: {step}, {code}");
            assert!(!next.exists(), "the line after Stop ran: {how}");
            assert_eq!(status, "error", "it ended as stopped: {how}");
            if name == "ark" {
                kernel
                    .works("stopifnot(saved == 42, sum(getTaskCallbackNames() == 'sandhill') == 1)")
                    .await;
            } else {
                kernel.works("1 + 1").await;
            }
        }
    }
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
///
/// On Linux a process has ended before the daemon, which waits for it, is
/// told: only once its last thread is gone and its memory is free, which
/// takes seconds where that is a lot, and Ark's own parent has ended too.
/// Here that parent is held, or the first thread ends and the others stay.
#[tokio::test]
async fn a_run_isnt_given_to_a_kernel_that_has_just_ended() {
    let python = kernels("python").await;
    for name in [kernels("r").await, python.clone()].concat() {
        for lingers in [false, true] {
            if lingers && !cfg!(target_os = "linux") {
                continue;
            }
            eprintln!("testing {name}, lingers: {lingers}");
            let kernel = Kernel::start(&name).await;
            kernel.works("1 + 1").await;
            let id = &kernel.session.id;
            let runs = || kernel.journal.console_runs(id, 100).unwrap().len();
            // Ark's parent, which only waits for it.
            let parent =
                (kernel.ps("ppid=").parse::<u32>().ok()).filter(|p| *p != std::process::id());
            if let Some(parent) = parent.filter(|_| lingers) {
                signal(parent, "-STOP");
                kernel.signal("-KILL");
            } else if !lingers {
                kernel.signal("-KILL");
            } else if python.contains(&name) {
                let code = "import ctypes; ctypes.CDLL(None).pthread_exit(None)";
                kernel.execute(code).await;
            } else {
                kernel.execute(".C('pthread_exit', 0L)").await;
            }
            let ends = async {
                while kernel.is_there() {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            };
            tokio::time::timeout(SOON, ends).await.unwrap();
            let before = runs();
            let mut events = kernel.session.subscribe();

            let run = kernel
                .session
                .execute("1 + 2".into(), None, false, None, None);
            let run = run.await.map(|run| run.run);
            if lingers {
                match parent {
                    Some(parent) => signal(parent, "-CONT"),
                    None => kernel.signal("-KILL"),
                }
            }
            let how = format!("{name}, lingers: {lingers}");
            let refused = run.expect_err(&how).to_string();
            assert!(sandhill_proto::is_not_run(&refused), "{how}: {refused}");
            assert_eq!(runs(), before, "{how}: the run is written down");
            assert!(!kernel.session.is_running(), "{how}");
            let over = async {
                loop {
                    let event = events.recv().await.unwrap();
                    assert_ne!(event.msg_type, EVENT_RUN_STARTED, "{how}");
                    if event.msg_type == EVENT_SESSION_ENDED {
                        break;
                    }
                }
            };
            tokio::time::timeout(SOON, over).await.expect(&how);
        }
    }
}

/// When R or Python ends, with a daemon that starts again taking it back in
/// the middle of a run.
#[derive(Debug, Clone, Copy)]
enum Ends {
    /// Before the daemon looks.
    Before,
    /// As the daemon connects: its first port still answers, the next has
    /// closed, and then its process goes.
    Connecting,
    /// Right after: the connection breaks once it is made, and its process
    /// goes a little later.
    Connected,
}

/// Has the kernel's connection file name another port in place of its own.
/// What comes in there goes on to the kernel, until the returned sender is
/// dropped; the receiver hears that the daemon has come.
async fn door(file: &Path, name: &str) -> (oneshot::Sender<()>, oneshot::Receiver<()>) {
    let door = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let to = names_port(file, name, door.local_addr().unwrap().port());
    let (open, shut) = oneshot::channel();
    let (came, arrived) = oneshot::channel();
    tokio::spawn(async move {
        let (mut daemon, _) = door.accept().await.unwrap();
        let _ = came.send(());
        let mut kernel = TcpStream::connect(("127.0.0.1", to)).await.unwrap();
        tokio::select! {
            _ = tokio::io::copy_bidirectional(&mut daemon, &mut kernel) => {}
            _ = shut => {}
        }
    });
    (open, arrived)
}

/// Writes `port` into the connection file and returns the one it had.
fn names_port(file: &Path, name: &str, port: u16) -> u16 {
    let mut saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    let had = saved[name].as_u64().unwrap();
    saved[name] = port.into();
    std::fs::write(file, saved.to_string()).unwrap();
    had.try_into().unwrap()
}

/// R or Python ends just as a daemon starts again: the run that was going
/// ends too, with what it had said, and so does the session. It went on as
/// "running" for ever, and in the middle of connecting the daemon never came
/// up at all.
async fn ends_as_its_taken_back(name: &str, code: &str, ends: Ends) {
    eprintln!("testing {name}, {ends:?}");
    let mut kernel = Kernel::start(name).await;
    let begun = kernel._dir.path().join("begun");
    let code = code.replace("{begun}", &serde_json::json!(begun).to_string());
    let (run, mut events) = kernel.execute(&code).await;
    there(&begun).await;
    let said = async { while events.recv().await.unwrap().msg_type != "stream" {} };
    tokio::time::timeout(SOON, said).await.unwrap();
    kernel.session.detach();
    let id = kernel.session.id.clone();
    let record = |kernel: &Kernel| {
        let sessions = kernel.journal.sessions().unwrap();
        sessions.into_iter().find(|r| r.id == id).unwrap()
    };
    let mine = record(&kernel);
    let file = mine.connection_file.clone();
    let dies = async |kernel: &Kernel| {
        kernel.signal("-KILL");
        while kernel.is_there() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };

    let again = SessionHandle::reattach(kernel.journal.clone(), mine);
    let again = match ends {
        Ends::Before => {
            dies(&kernel).await;
            again.await
        }
        Ends::Connecting => {
            let (_open, arrived) = door(&file, "iopub_port").await;
            let closed = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            names_port(&file, "shell_port", closed.local_addr().unwrap().port());
            drop(closed);
            let again = tokio::spawn(again);
            arrived.await.unwrap();
            // On to the closed one, which it asks again and again.
            tokio::time::sleep(Duration::from_millis(500)).await;
            dies(&kernel).await;
            let again = tokio::time::timeout(SOON, again).await;
            again.expect("the daemon never came up").unwrap()
        }
        Ends::Connected => {
            let (shell, _) = door(&file, "shell_port").await;
            // The daemon comes here once it is through the first.
            let (_open, arrived) = door(&file, "control_port").await;
            let again = tokio::spawn(again);
            arrived.await.unwrap();
            drop(shell);
            let again = again.await.unwrap();
            dies(&kernel).await;
            again
        }
    };
    if let Ok(session) = again {
        kernel.session = session;
    }

    let started = Instant::now();
    while record(&kernel).status != SessionStatus::Ended {
        assert!(
            started.elapsed() < SOON,
            "{name}, {ends:?}: the session goes on"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let runs = kernel.journal.console_runs(&id, 1).unwrap();
    assert_eq!(runs[0].run_id, run);
    let how = (runs[0].status.as_deref(), runs[0].finished_ms.is_some());
    assert_eq!(
        how,
        (Some("unknown"), true),
        "{name}, {ends:?}: the run goes on"
    );
    let events = kernel.journal.run_events(&run, i64::MAX).unwrap();
    assert!(events[0].1.to_string().contains("GAPDH"), "{events:?}");
    let last = events.last().unwrap();
    assert_eq!(last.0, EVENT_RUN_FINISHED);
}

#[tokio::test]
async fn a_run_ends_with_an_r_that_ends_as_the_daemon_starts_again() {
    for name in kernels("r").await {
        let code = "cat('GAPDH\\n'); invisible(file.create({begun})); Sys.sleep(600)";
        for ends in [Ends::Before, Ends::Connecting, Ends::Connected] {
            ends_as_its_taken_back(&name, code, ends).await;
        }
    }
}

#[tokio::test]
async fn a_run_ends_with_a_python_that_ends_as_the_daemon_starts_again() {
    for name in kernels("python").await {
        let code =
            "import time\nprint('GAPDH', flush=True)\nopen({begun}, 'w').close()\ntime.sleep(600)";
        for ends in [Ends::Before, Ends::Connecting, Ends::Connected] {
            ends_as_its_taken_back(&name, code, ends).await;
        }
    }
}
