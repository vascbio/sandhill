//! Both counts on the workbench: the quick count's Read quality when it
//! waits beside the full pipeline's, the comparison and its changed genes,
//! Use These Counts and the report's tick (`docs/protocol.md`, Both
//! counts). Work a button starts runs under the window's owner
//! (`Workbench::task`).

use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{
    Call, GuidedAnalysis, ReadsCompareChangedState, ReadsComparison, ReadsQuality, ReadsRoute,
};

use crate::quick::guided::reads::pipeline::Way;
use crate::workbench::Workbench;

/// How often the comparison is read while its changed genes run.
const FOLLOW: Duration = Duration::from_secs(2);

impl Workbench {
    /// The quick count's Read quality, for the pills when its counts wait
    /// beside the full pipeline's.
    pub fn reads_read_quality(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let read = daemon.call::<Option<ReadsQuality>>(Call::ReadQuality {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            if let Ok(quality) = read {
                wb.guide.reads.update(|r| r.quick_quality = quality);
            }
        });
    }

    /// Both counts side by side, once both ways have counted. The changed
    /// genes start on their own once Find changed genes has run; while
    /// they run, the comparison is read again until they finish.
    pub fn reads_compare(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        let mut asked = 0;
        self.guide.reads.update(|r| {
            r.compare_asked += 1;
            asked = r.compare_asked;
        });
        let read = daemon.call::<Option<ReadsComparison>>(Call::ReadsComparison {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let read = read.await;
            if wb.project_path().as_deref() != Some(&project)
                || wb.guide.reads.with_untracked(|r| r.compare_asked != asked)
            {
                return;
            }
            wb.reads_take_comparison(read.map_err(|err| format!("{err:#}")));
        });
    }

    /// Takes a comparison as read: starts the changed genes when they are
    /// ready and nothing counts, and follows them while they run.
    fn reads_take_comparison(&self, read: Result<Option<ReadsComparison>, String>) {
        let state = read
            .as_ref()
            .ok()
            .and_then(|c| c.as_ref())
            .map(|c| c.changed_state.clone());
        self.guide.reads.update(|r| {
            // Once they finished, or wait for Find changed genes, changed
            // settings start them again on their own; after a failure only
            // Try Again does.
            if matches!(
                state,
                Some(ReadsCompareChangedState::Done | ReadsCompareChangedState::WaitingForSettings)
            ) {
                r.compare_started = false;
            }
            match read {
                Ok(comparison) => {
                    r.comparison = comparison;
                    r.comparison_error = None;
                }
                Err(err) => r.comparison_error = Some(err),
            }
        });
        let (started, counting) = self.guide.reads.with_untracked(|r| {
            (
                r.compare_started,
                r.running() || r.pipeline.running() || r.choosing,
            )
        });
        match state {
            Some(ReadsCompareChangedState::Ready) if !started && !counting => {
                self.reads_compare_changed();
            }
            Some(ReadsCompareChangedState::Running { .. }) => self.reads_compare_follow(),
            _ => {}
        }
    }

    /// Finds changed genes on both tables, with the same groups and
    /// settings, in a job.
    pub fn reads_compare_changed(&self) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.guide.reads.update(|r| {
            r.compare_started = true;
            r.choose_error = None;
        });
        let start = daemon.call::<Option<ReadsComparison>>(Call::StartReadsCompare {
            project: project.clone(),
        });
        let wb = self.clone();
        self.task(async move {
            let started = start.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            match started {
                Ok(comparison) => {
                    let running = comparison.as_ref().is_some_and(|c| {
                        matches!(c.changed_state, ReadsCompareChangedState::Running { .. })
                    });
                    wb.guide.reads.update(|r| r.comparison = comparison);
                    if running {
                        wb.reads_compare_follow();
                    }
                }
                Err(err) => wb
                    .guide
                    .reads
                    .update(|r| r.choose_error = Some(format!("{err:#}"))),
            }
        });
    }

    /// Reads the comparison again while its changed genes run.
    fn reads_compare_follow(&self) {
        if self.guide.reads.with_untracked(|r| r.compare_following) {
            return;
        }
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.guide.reads.update(|r| r.compare_following = true);
        let wb = self.clone();
        self.task(async move {
            loop {
                timer(FOLLOW).await;
                if wb.project_path().as_deref() != Some(&project) {
                    return;
                }
                let read = daemon
                    .call::<Option<ReadsComparison>>(Call::ReadsComparison {
                        project: project.clone(),
                    })
                    .await;
                if wb.project_path().as_deref() != Some(&project) {
                    return;
                }
                let state = read
                    .as_ref()
                    .ok()
                    .and_then(|c| c.as_ref())
                    .map(|c| c.changed_state.clone());
                let running = matches!(state, Some(ReadsCompareChangedState::Running { .. }));
                if let Ok(comparison) = read {
                    wb.guide.reads.update(|r| r.comparison = comparison);
                }
                if !running {
                    wb.guide.reads.update(|r| {
                        r.compare_following = false;
                        if state == Some(ReadsCompareChangedState::Done) {
                            r.compare_started = false;
                        }
                    });
                    return;
                }
            }
        });
    }

    /// Use These Counts: the way's table becomes the analysis's counts.
    /// The record comes back with the later steps out of date; the table
    /// is read into the session, and the cards turn round.
    pub fn reads_use_counts(&self, way: Way) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        if self.guide.reads.with_untracked(|r| r.choosing) {
            return;
        }
        self.guide.reads.update(|r| {
            r.choosing = true;
            r.choose_error = None;
        });
        let route = match way {
            Way::Quick => ReadsRoute::Quick,
            Way::Pipeline => ReadsRoute::Pipeline,
        };
        let call = daemon.call::<GuidedAnalysis>(Call::UseReadsCounts {
            project: project.clone(),
            route,
        });
        let wb = self.clone();
        self.task(async move {
            let used = call.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            match used {
                Ok(analysis) => {
                    wb.guide.reads.update(|r| {
                        r.choosing = false;
                        r.chosen = Some(way);
                    });
                    // Opens the record again: the states, the other way's
                    // Read quality and the comparison are read again.
                    wb.sc_load_record(Ok(analysis));
                    let session = wb.with_quick_untracked(|q| q.loaded_in.clone()).flatten();
                    if let Some(session) = session {
                        wb.quick_load(session, crate::quick::TableLoad::All);
                    }
                }
                Err(err) => wb.guide.reads.update(|r| {
                    r.choosing = false;
                    r.choose_error = Some(format!("{err:#}"));
                }),
            }
        });
    }

    /// The tick for the report's paragraph on the comparison.
    pub fn reads_compare_report(&self, on: bool) {
        let (Some(daemon), Some(project)) = (self.daemon(), self.project_path()) else {
            return;
        };
        self.guide.reads.update(|r| {
            if let Some(c) = &mut r.comparison {
                c.in_report = on;
            }
            r.choose_error = None;
        });
        let call = daemon.call::<GuidedAnalysis>(Call::SetReadsCompareReport {
            project: project.clone(),
            on,
        });
        let wb = self.clone();
        self.task(async move {
            let saved = call.await;
            if wb.project_path().as_deref() != Some(&project) {
                return;
            }
            match saved {
                Ok(analysis) => wb.update_quick(|q| q.analysis = Some(analysis)),
                Err(err) => wb.guide.reads.update(|r| {
                    if let Some(c) = &mut r.comparison {
                        c.in_report = !on;
                    }
                    r.choose_error = Some(format!("{err:#}"));
                }),
            }
        });
    }
}
