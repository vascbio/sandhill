//! Stop for the requests of a Guide or an explored table, at any moment
//! (Juanjose, 2026-12-22). A kernel drops an interrupt that comes before it
//! has taken the step's code up, and `quick_run` sends that code only after
//! its checks and set-up: Stop pressed in the first moments was lost, and
//! the step ran to its end. So Stop is kept here for the whole request,
//! which looks at it between its parts and while it waits.
//!
//! Closing a project stops the requests of the window that closes the same
//! way, and Stop All those of every window, before it waits to have the
//! daemon to itself (Juanjose, 2026-12-23,
//! `docs/design/done/guide-background-plan.md`): a Stop sent after that waited
//! behind it, 51 s in a try, until the step had ended.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, ensure};
use tokio::sync::watch;

pub(super) const STOPPED: &str = "This step was stopped.";

/// How long a stopped request may take to end its code before it is given
/// up and its session is stopped as it is.
const PATIENCE: Duration = Duration::from_millis(if cfg!(test) { 100 } else { 4000 });

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Asked {
    Nothing,
    /// The request interrupts its code and ends with it.
    Stop,
    /// It answers at once, wherever it is.
    GiveUp,
}

/// One request going on.
struct Going {
    session: String,
    /// The connection of the window that asked.
    connection: u64,
    /// A Guide step's: only these hear the Console's Stop here.
    step: bool,
    asked: Arc<watch::Sender<Asked>>,
}

#[derive(Default)]
pub(super) struct StepStops(Arc<Mutex<Vec<Going>>>);

/// One request's Stop, from its start to its end.
pub(super) struct StepStop {
    stops: Arc<Mutex<Vec<Going>>>,
    sender: Arc<watch::Sender<Asked>>,
    asked: watch::Receiver<Asked>,
}

impl StepStops {
    /// A request starts in `session`, from the window on `connection`.
    pub fn start(&self, session: &str, connection: u64, step: bool) -> StepStop {
        let (sender, asked) = watch::channel(Asked::Nothing);
        let sender = Arc::new(sender);
        self.0.lock().unwrap().push(Going {
            session: session.to_owned(),
            connection,
            step,
            asked: sender.clone(),
        });
        StepStop {
            stops: self.0.clone(),
            sender,
            asked,
        }
    }

    /// Stops the step's request in `session`; `false` when none goes on.
    /// Other runs are interrupted in the kernel, as before.
    pub fn ask(&self, session: &str) -> bool {
        let told = self.tell(Asked::Stop, |going| going.step && going.session == session);
        !told.is_empty()
    }

    /// Whether a request goes on in `session`.
    pub fn going(&self, session: &str) -> bool {
        let going = self.0.lock().unwrap();
        going.iter().any(|going| going.session == session)
    }

    /// Stops every request of the window on `connection`, and returns once
    /// none is left: the sessions they were in.
    pub async fn end_window(&self, connection: u64) -> HashSet<String> {
        self.end(|going| going.connection == connection).await
    }

    /// Stops every request, also those that start meanwhile, until dropped.
    pub async fn end_all(&self) {
        loop {
            self.end_these().await;
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Stops every request there is now, and returns once none is left:
    /// also the steps that the daemon carries, which no window waits for.
    pub async fn end_these(&self) {
        self.end(|_| true).await;
    }

    async fn end(&self, which: impl Fn(&Going) -> bool) -> HashSet<String> {
        let started = tokio::time::Instant::now();
        let mut sessions = HashSet::new();
        loop {
            let what = if started.elapsed() < PATIENCE {
                Asked::Stop
            } else {
                Asked::GiveUp
            };
            let told = self.tell(what, &which);
            if told.is_empty() {
                return sessions;
            }
            sessions.extend(told);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The sessions of the requests that were there to tell.
    fn tell(&self, what: Asked, which: impl Fn(&Going) -> bool) -> HashSet<String> {
        let mut found = HashSet::new();
        for going in self.0.lock().unwrap().iter().filter(|going| which(going)) {
            going.asked.send_if_modified(|asked| {
                let more = *asked < what;
                *asked = what.max(*asked);
                more
            });
            found.insert(going.session.clone());
        }
        found
    }
}

impl StepStop {
    /// An error once Stop was asked.
    pub fn check(&self) -> Result<()> {
        ensure!(*self.asked.borrow() == Asked::Nothing, STOPPED);
        Ok(())
    }

    /// Waits until Stop is asked, for good when it isn't.
    pub async fn asked(&self) {
        self.reaches(Asked::Stop).await;
    }

    /// Waits until the request is given up, for good when it isn't.
    pub async fn given_up(&self) {
        self.reaches(Asked::GiveUp).await;
    }

    async fn reaches(&self, what: Asked) {
        // The sender lives as long as this does, so the wait can't fail.
        let _ = self.asked.clone().wait_for(|asked| *asked >= what).await;
    }
}

impl Drop for StepStop {
    fn drop(&mut self) {
        let mut going = self.stops.lock().unwrap();
        going.retain(|going| !Arc::ptr_eq(&going.asked, &self.sender));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn waits(wait: impl Future<Output = ()>) -> bool {
        let limit = Duration::from_millis(20);
        tokio::time::timeout(limit, wait).await.is_err()
    }

    #[tokio::test]
    async fn stop_reaches_the_step_of_its_session_until_it_ends() {
        let stops = StepStops::default();
        assert!(!stops.ask("r"));
        let step = stops.start("r", 1, true);
        let other = stops.start("python", 1, true);
        let explore = stops.start("r", 1, false);
        assert!(step.check().is_ok());
        assert!(stops.ask("r"));
        assert!(stops.ask("r"), "asked again while it ends");
        assert!(step.check().is_err());
        step.asked().await;
        assert!(waits(step.given_up()).await);
        assert!(other.check().is_ok() && explore.check().is_ok());
        assert!(waits(other.asked()).await);
        // The next run of the step starts afresh.
        drop(step);
        assert!(!stops.ask("r"));
        assert!(stops.start("r", 1, true).check().is_ok());
    }

    #[tokio::test]
    async fn a_closing_window_stops_its_own_requests_and_gives_up_the_stuck() {
        let stops = StepStops::default();
        let step = stops.start("r", 1, true);
        let table = stops.start("r", 1, false);
        let elsewhere = stops.start("r", 2, true);
        let (ended, ()) = tokio::join!(stops.end_window(1), async {
            step.asked().await;
            drop(step);
            table.asked().await;
            // This one's code never ends.
            table.given_up().await;
            drop(table);
        });
        assert_eq!(ended, HashSet::from(["r".to_owned()]));
        assert!(elsewhere.check().is_ok());
        assert!(stops.going("r"));
        // Stop All reaches it, and one that starts while it waits.
        tokio::select! {
            () = stops.end_all() => unreachable!(),
            () = async {
                elsewhere.asked().await;
                drop(elsewhere);
                stops.start("r", 3, false).asked().await;
            } => {}
        }
        assert!(!stops.going("r"));
    }
}
