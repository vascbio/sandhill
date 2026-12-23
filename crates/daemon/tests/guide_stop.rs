//! Stop on a Guide step's run in R's and Python's real kernels
//! (`SessionHandle::stop_run`, Juanjose, 2026-12-22). A kernel that hasn't
//! taken the run up yet drops an interrupt, so the start is held still
//! here: Stop is sure to come first. `app/tests/guide_stop.rs` presses the
//! Guide's own Stop. Missing kernels skip with a message.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use sandhill_daemon::blobs::BlobStore;
use sandhill_daemon::journal::Journal;
use sandhill_daemon::kernel;
use sandhill_daemon::session::{SessionHandle, Start};
use sandhill_proto::{EVENT_RUN_FINISHED, Event, RunFinished};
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

    async fn execute(&self, code: &str) -> (String, Receiver<Event>) {
        let events = self.session.subscribe();
        let run = self.session.execute(code.into(), None, false, None, None);
        (run.await.unwrap().run, events)
    }

    /// Runs `code`, which must work.
    async fn works(&self, code: &str) {
        let (run, mut events) = self.execute(code).await;
        assert_eq!(ended(&run, &mut events).await, "ok");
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
        eprintln!("skipping: no Jupyter kernel for {language} is installed");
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

/// A daemon that starts again takes the kernel back in the middle of a run
/// that the one before it sent. Stop ends that run too, though this daemon
/// never saw it begin, and the kernel hears what comes after it: Ark took
/// the new connection for a copy of the old one, and never answered again.
async fn goes_on_after_a_restart(name: &str, code: &str, stop: bool) {
    eprintln!("testing {name}, stopped: {stop}");
    let mut kernel = Kernel::start(name).await;
    kernel.works("1 + 1").await;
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
