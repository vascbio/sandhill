//! Where a request's time went: the meters of
//! `docs/design/performance-plan.md` (phase 0; Juanjose, 2026-12-12).
//!
//! A handler makes a [`Stages`] and marks the end of each stage; when it
//! is dropped, however the handler ended, the record joins the latest
//! [`KEPT`], which `Call::Timings` returns. Nothing is written to disk and
//! a mark costs one clock reading, so the meters stay on.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use sandhill_proto::{Timing, TimingStage};

/// How many records are kept: a Guide step sends 5 to 15 requests.
const KEPT: usize = 512;

#[derive(Default)]
pub struct Recorder {
    next: AtomicU64,
    kept: Mutex<VecDeque<Timing>>,
}

impl Recorder {
    /// Starts timing `what` (a call's name, with its action).
    pub fn start(self: &Arc<Self>, what: impl Into<String>) -> Stages {
        let now = Instant::now();
        Stages {
            recorder: self.clone(),
            what: what.into(),
            at_ms: crate::journal::now_ms(),
            started: now,
            last: now,
            stages: Vec::new(),
        }
    }

    /// The records after number `after`, oldest first.
    pub fn after(&self, after: u64) -> Vec<Timing> {
        self.kept
            .lock()
            .unwrap()
            .iter()
            .filter(|timing| timing.seq > after)
            .cloned()
            .collect()
    }

    fn keep(&self, mut timing: Timing) {
        timing.seq = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        tracing::debug!(
            target: "sandhilld::timings",
            what = %timing.what,
            total_ms = timing.total_ms,
            stages = ?timing.stages,
        );
        let mut kept = self.kept.lock().unwrap();
        if kept.len() == KEPT {
            kept.pop_front();
        }
        kept.push_back(timing);
    }
}

/// One request being timed. Each [`Stages::mark`] ends a stage; the time
/// after the last mark is left out of the stages and shows in the total.
pub struct Stages {
    recorder: Arc<Recorder>,
    what: String,
    at_ms: i64,
    started: Instant,
    last: Instant,
    stages: Vec<TimingStage>,
}

impl Stages {
    /// Ends the stage `name`: the time since the previous mark.
    pub fn mark(&mut self, name: &str) {
        let now = Instant::now();
        self.stages.push(TimingStage {
            name: name.to_string(),
            ms: (now - self.last).as_secs_f64() * 1000.0,
        });
        self.last = now;
    }
}

impl Drop for Stages {
    fn drop(&mut self) {
        self.recorder.keep(Timing {
            seq: 0,
            at_ms: self.at_ms,
            what: std::mem::take(&mut self.what),
            total_ms: self.started.elapsed().as_secs_f64() * 1000.0,
            stages: std::mem::take(&mut self.stages),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_request_is_kept_with_its_stages_in_order() {
        let recorder = Arc::new(Recorder::default());
        {
            let mut stages = recorder.start("quick_run load");
            stages.mark("set up");
            stages.mark("ran");
        }
        drop(recorder.start("quick_run factors"));
        let all = recorder.after(0);
        assert_eq!(
            all.iter()
                .map(|t| (t.seq, t.what.as_str()))
                .collect::<Vec<_>>(),
            [(1, "quick_run load"), (2, "quick_run factors")]
        );
        let names: Vec<_> = all[0].stages.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["set up", "ran"]);
        let staged: f64 = all[0].stages.iter().map(|s| s.ms).sum();
        assert!(staged <= all[0].total_ms, "{:?}", all[0]);
        assert_eq!(recorder.after(1).len(), 1);
    }

    #[test]
    fn only_the_latest_records_are_kept() {
        let recorder = Arc::new(Recorder::default());
        for _ in 0..KEPT + 3 {
            drop(recorder.start("ping"));
        }
        let all = recorder.after(0);
        assert_eq!(all.len(), KEPT);
        assert_eq!(all[0].seq, 4);
    }
}
