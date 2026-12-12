//! The window's own meters: `docs/design/performance-plan.md`, phase 0
//! (Juanjose, 2026-12-12).
//!
//! A stall is the engine held by one piece of work for longer than
//! [`LIMIT`]: nothing is laid out and no click is answered meanwhile (a
//! 39,377-line output held it for 318 ms). A timer that should fire every
//! [`TICK`] notices by firing late. It runs only for the check aid
//! (`SANDHILL_CHECKS`) or when `SANDHILL_METERS` is set, so an ordinary
//! Sandhill wakes for nothing.
//!
//! The check aid's `timings` command logs the stalls since it was last
//! asked, and the daemon's record of where its latest requests' time
//! went, stage by stage (`sandhill_daemon::timings`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use nsh_core::prelude::*;

const TICK: Duration = Duration::from_millis(10);
/// What counts as a stall: three frames of a 60 Hz screen.
const LIMIT: Duration = Duration::from_millis(50);
/// The stalls kept between two askings.
const KEPT: usize = 1000;

thread_local! {
    static STARTED: Cell<bool> = const { Cell::new(false) };
    static STALLS: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
}

fn wanted() -> bool {
    crate::checks::folder().is_some() || std::env::var_os("SANDHILL_METERS").is_some()
}

/// Starts watching for stalls, once, from the first window.
pub fn start() {
    if !wanted() || STARTED.with(|s| s.replace(true)) {
        return;
    }
    let last = Rc::new(Cell::new(Instant::now()));
    set_interval(TICK, move || {
        let now = Instant::now();
        let late = (now - last.replace(now)).saturating_sub(TICK);
        if late >= LIMIT {
            let ms = late.as_secs_f64() * 1000.0;
            tracing::debug!(target: "sandhill::meters", "the engine was held for {ms:.0} ms");
            STALLS.with(|s| {
                let mut s = s.borrow_mut();
                if s.len() < KEPT {
                    s.push(ms);
                }
            });
        }
    });
}

/// The stalls since this was last asked, as one line, and forgets them.
pub fn stalls() -> String {
    summary(&STALLS.with(|s| std::mem::take(&mut *s.borrow_mut())))
}

fn summary(stalls: &[f64]) -> String {
    if stalls.is_empty() {
        return format!("no stall over {} ms", LIMIT.as_millis());
    }
    let longest = stalls.iter().copied().fold(0.0, f64::max);
    let total: f64 = stalls.iter().sum();
    format!(
        "{} stalls over {} ms: longest {longest:.0} ms, {total:.0} ms in all",
        stalls.len(),
        LIMIT.as_millis()
    )
}

/// One of the daemon's records as a line: what, the total, each stage.
pub fn line(timing: &sandhill_proto::Timing) -> String {
    let stages: Vec<String> = timing
        .stages
        .iter()
        .map(|stage| format!("{} {:.1}", stage.name, stage.ms))
        .collect();
    format!(
        "{}: {:.1} ms ({})",
        timing.what,
        timing.total_ms,
        stages.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_counts_the_stalls_and_names_the_longest() {
        assert_eq!(summary(&[]), "no stall over 50 ms");
        assert_eq!(
            summary(&[318.4, 84.0]),
            "2 stalls over 50 ms: longest 318 ms, 402 ms in all"
        );
    }

    #[test]
    fn a_record_reads_as_one_line() {
        let timing = sandhill_proto::Timing {
            seq: 7,
            at_ms: 0,
            what: "quick_run factors".into(),
            total_ms: 12.34,
            stages: vec![
                sandhill_proto::TimingStage {
                    name: "set up".into(),
                    ms: 4.21,
                },
                sandhill_proto::TimingStage {
                    name: "ran".into(),
                    ms: 5.0,
                },
            ],
        };
        assert_eq!(
            line(&timing),
            "quick_run factors: 12.3 ms (set up 4.2, ran 5.0)"
        );
    }
}
