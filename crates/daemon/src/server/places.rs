//! What goes on in the background belongs to one analysis, by its path and
//! its number (`crate::quick::number`; Juanjose, 2026-12-23,
//! `docs/design/guide-background-plan.md`). Whenever an analysis is turned
//! to, what was started for another one at its path, or for this one at a
//! path that it has left, ends here: nothing of it is written, and it is
//! said where there is somebody to tell.

use super::*;
use crate::quick::number::{self, There};
use crate::quick::step_run::{MOVED, REPLACED};

/// Why what was started for the analysis `number` at `at` has no place any
/// more, now that the one at `project`, whose number is `now`, is turned to.
pub(super) fn strayed(
    at: &str,
    number: Option<&str>,
    project: &str,
    now: Option<&str>,
) -> Option<&'static str> {
    let there = || number::there(Path::new(at), number);
    if at == project {
        (there() == There::Another).then_some(REPLACED)
    } else {
        (number.is_some() && number == now && there() != There::Same).then_some(MOVED)
    }
}

impl Daemon {
    pub(super) async fn settle_place(&self, project: &str) {
        let now = number::read(Path::new(project)).ok().flatten();
        let now = now.as_deref();
        self.settle_cards(project, now).await;
        self.settle_runs(project, now);
    }

    /// Whether the session is of the analysis that is in its project now:
    /// `false` also for one that the analyst used in another that was there.
    pub(super) fn of_this_analysis(&self, session: &str, project: &str) -> bool {
        let number = self.journal.guide_session_number(session).ok().flatten();
        number::there(Path::new(project), number.as_deref()) != There::Another
    }
}
