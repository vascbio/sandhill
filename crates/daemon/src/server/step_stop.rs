//! Stop for a Guide step's request, at any moment of it (Juanjose,
//! 2026-12-22). A kernel drops an interrupt that comes before it has taken
//! the step's code up, and `quick_run` sends that code only after its
//! checks and set-up: Stop pressed in the first moments was lost, and the
//! step ran to its end. So Stop is kept here for the whole request, which
//! looks at it between its parts and while it waits.

use std::sync::{Arc, Mutex};

use anyhow::{Result, ensure};
use tokio::sync::watch;

/// The Guide steps' requests going on, each with its session.
#[derive(Default)]
pub(super) struct StepStops(Mutex<Vec<(String, Arc<watch::Sender<bool>>)>>);

/// One request's Stop, from its start to its end.
pub(super) struct StepStop<'a> {
    stops: &'a StepStops,
    sender: Arc<watch::Sender<bool>>,
    asked: watch::Receiver<bool>,
}

impl StepStops {
    /// A request starts in `session`. Only a Guide step's (`step`) hears
    /// Stop here; other runs are interrupted in the kernel, as before.
    pub fn start(&self, session: &str, step: bool) -> StepStop<'_> {
        let (sender, asked) = watch::channel(false);
        let sender = Arc::new(sender);
        if step {
            let mut going = self.0.lock().unwrap();
            going.push((session.to_owned(), sender.clone()));
        }
        StepStop {
            stops: self,
            sender,
            asked,
        }
    }

    /// Stops the step's request in `session`; `false` when none goes on.
    pub fn ask(&self, session: &str) -> bool {
        let going = self.0.lock().unwrap();
        let mut found = false;
        for (_, sender) in going.iter().filter(|(id, _)| id == session) {
            sender.send_replace(true);
            found = true;
        }
        found
    }
}

impl StepStop<'_> {
    /// An error once Stop was asked.
    pub fn check(&self) -> Result<()> {
        ensure!(!*self.asked.borrow(), "This step was stopped.");
        Ok(())
    }

    /// Waits until Stop is asked, for good when it isn't.
    pub async fn asked(&self) {
        // The sender lives as long as this does, so the wait can't fail.
        let _ = self.asked.clone().wait_for(|asked| *asked).await;
    }
}

impl Drop for StepStop<'_> {
    fn drop(&mut self) {
        let mut going = self.stops.0.lock().unwrap();
        going.retain(|(_, sender)| !Arc::ptr_eq(sender, &self.sender));
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn stop_reaches_the_step_of_its_session_until_it_ends() {
        let stops = StepStops::default();
        assert!(!stops.ask("r"));
        let step = stops.start("r", true);
        let other = stops.start("python", true);
        let explore = stops.start("r", false);
        assert!(step.check().is_ok());
        assert!(stops.ask("r"));
        assert!(stops.ask("r"), "asked again while it ends");
        assert!(step.check().is_err());
        step.asked().await;
        assert!(other.check().is_ok() && explore.check().is_ok());
        let waits = tokio::time::timeout(Duration::from_millis(20), other.asked());
        assert!(waits.await.is_err());
        // The next run of the step starts afresh.
        drop(step);
        assert!(!stops.ask("r"));
        assert!(stops.start("r", true).check().is_ok());
    }
}
