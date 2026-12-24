//! The Guide's R or Python stopping, by a crash or from the Console
//! (Juanjose, 2026-11-27). The step that was running says so plainly: which
//! language stopped, that the step didn't finish, and that nothing already
//! saved was changed. Its Run (Read Again on Your samples) starts the same
//! kernel again in the project and runs the step again; earlier steps keep
//! their saved results. One path for R and Python, in the Guide only: the
//! Console and notebooks restart their own kernels.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::timer;
use sandhill_daemon::quick::{approved, step_kept, step_result};
use sandhill_proto::{
    Call, EVENT_SESSION_ENDED, Event, GuidedLanguage, GuidedStep, GuidedStepId, SessionInfo,
    SessionStatus,
};
use serde_json::Value;

use super::images::words::and_list;
use super::running::Stop;
use crate::workbench::Workbench;

/// How often a Stop is sent again while its run goes on.
pub(super) const STOP_AGAIN: Duration = Duration::from_millis(500);

/// The Guide's kernel stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped {
    pub language: GuidedLanguage,
    /// The step that was running and didn't finish; `None` when the kernel
    /// stopped between steps, which needs no words: the next Run starts it.
    pub step: Option<GuidedStepId>,
    /// When, if that was while the project was closed.
    pub at_ms: Option<i64>,
    /// It was interrupted while the background program was away: the step
    /// left no answer, though the kernel may still be there (`carried`).
    pub lost: bool,
    /// Its new tables were in the project already: figures were drawn.
    pub tables: bool,
}

impl Stopped {
    /// Whether `id`'s footer and page say so.
    pub fn shows_on(self, id: GuidedStepId) -> bool {
        self.step == Some(id)
    }

    /// The footer's line on the step that was running.
    pub fn footer(self) -> String {
        let language = self.language.label();
        let stopped = if self.lost {
            "was interrupted"
        } else {
            "stopped"
        };
        let at = self.at_ms.map(|ms| format!(" {}", super::carried::at(ms)));
        let at = at.unwrap_or_default();
        if self.step == Some(GuidedStepId::Samples) {
            format!("{language} {stopped}{at}, so your samples weren't read.")
        } else {
            format!("{language} {stopped}{at}, so this step didn't finish.")
        }
    }

    /// The whole reason, on the page of the step that was running.
    pub fn page(self) -> String {
        let language = self.language.label();
        let samples = self.step == Some(GuidedStepId::Samples);
        if self.tables {
            let stopped = if self.lost {
                "was interrupted"
            } else {
                "stopped"
            };
            format!("{language} {stopped} while the figures were drawn. The new tables are saved.")
        } else if self.lost {
            let (what, again) = if samples {
                ("your samples were read", "Read them again.")
            } else {
                ("this step finished", "Run the step again.")
            };
            format!(
                "{language} was interrupted before {what}, and left no result. Nothing already \
                 saved was changed. {again}"
            )
        } else if samples {
            format!(
                "{language} stopped before your samples were read. Nothing already saved was \
                 changed. Read Again starts {language} and reads them."
            )
        } else {
            format!(
                "{language} stopped before this step finished. Nothing already saved was \
                 changed. Run the step again to start {language} and finish it."
            )
        }
    }
}

/// A step stopped with the footer's Stop (Juanjose, 2026-12-07, Q925): an
/// interrupted run comes back as an error, which this tells apart. A step's
/// files are put in place together at the end, so the ones before are as they
/// were, and a finished step goes on showing them (Juanjose, 2026-12-23,
/// Q1807, `results_before`). Some may be new and others not when an older
/// Sandhill began the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Halted {
    pub step: GuidedStepId,
    /// How long it had run, in milliseconds.
    pub after_ms: i64,
    /// Its files change together, at its end.
    pub together: bool,
    /// Its new tables were in the project already: figures were drawn.
    pub tables: bool,
}

impl Halted {
    /// Whether `id`'s footer and page say so.
    pub fn shows_on(self, id: GuidedStepId) -> bool {
        self.step == id
    }

    /// The footer's line on a step that isn't done: "Stopped after 1m 12s.
    /// Run it again to continue."
    pub fn footer(self) -> String {
        format!(
            "Stopped after {}. Run it again to continue.",
            crate::units::duration(self.after_ms)
        )
    }

    /// The page of a step that isn't done: what stopping did to its
    /// files, and to what it had `earlier`.
    pub fn page(self, earlier: bool) -> String {
        if self.tables {
            return format!(
                "You stopped this step after {}, while its figures were drawn. Its new tables \
                 are saved.",
                crate::units::duration(self.after_ms)
            );
        }
        let files = if self.together && earlier {
            "Nothing already saved was changed. What it had made before counts as out of \
             date until you run it again."
        } else if self.together {
            "Nothing already saved was changed."
        } else {
            "Some of its files may already be new and others not, so run it again before \
             using its results."
        };
        format!(
            "You stopped this step after {}, before it finished. {files}",
            crate::units::duration(self.after_ms)
        )
    }
}

/// What the page of a finished step says over its results when its last run
/// was stopped (Juanjose, 2026-12-23, Q1807): they are those of the run
/// before it. `unused` are the choices that the page has and they weren't
/// made with.
pub fn results_before(step: &GuidedStep, unused: &[&str]) -> Option<String> {
    let after = step_result::stopped_since(step)?.stopped_ms?;
    let after = crate::units::duration(after as i64);
    let stopped = format!("You stopped this step’s last run after {after}.");
    Some(if unused.is_empty() {
        format!("{stopped} These results are from the run before it.")
    } else {
        format!(
            "{stopped} These results are from the settings before it. Not used yet: {}.",
            and_list(unused)
        )
    })
}

/// A guided run, as Run pressed it.
type Run = Box<dyn FnOnce(&Workbench)>;

/// A guided run waiting for the Guide's kernel to start again.
#[derive(Clone)]
pub struct Rerun {
    pub step: Option<GuidedStepId>,
    run: Rc<RefCell<Option<Run>>>,
}

impl Rerun {
    pub fn new(step: Option<GuidedStepId>, run: impl FnOnce(&Workbench) + 'static) -> Self {
        let run: Run = Box::new(run);
        Rerun {
            step,
            run: Rc::new(RefCell::new(Some(run))),
        }
    }
}

/// Whether the daemon has ended `session` (a guided run's failure was its
/// kernel stopping), from its sessions' ids and statuses. Asked after the
/// failure, when the daemon has already ended a session whose kernel
/// exited.
pub fn ended<'a>(
    sessions: impl IntoIterator<Item = (&'a str, SessionStatus)>,
    session: &str,
) -> bool {
    sessions
        .into_iter()
        .find(|(id, _)| *id == session)
        .is_none_or(|(_, status)| status == SessionStatus::Ended)
}

impl Workbench {
    pub(super) fn guided_language(&self) -> GuidedLanguage {
        if self.guide_is_python() {
            GuidedLanguage::Python
        } else {
            GuidedLanguage::R
        }
    }

    /// A session event (`on_event`): the Guide's session ending means its
    /// kernel stopped, during the step that was running in it, if any. How
    /// a step that the background program carries ended is its to say.
    pub fn guided_session_ended(&self, event: &Event) {
        if event.msg_type != EVENT_SESSION_ENDED {
            return;
        }
        let Some(Some((running, carried))) = self.with_quick_untracked(|q| {
            (q.analysis.is_some() && q.loaded_in.as_deref() == Some(event.session.as_str())).then(
                || {
                    let step = q
                        .running
                        .as_ref()
                        .filter(|(session, _)| *session == event.session)
                        .and_then(|(_, step)| *step);
                    (step, q.work.as_ref().is_some_and(|work| work.carried))
                },
            )
        }) else {
            return;
        };
        if carried {
            let language = self.guided_language();
            return self.update_quick(|q| {
                q.loaded_in = None;
                q.stopped = Some(Stopped {
                    language,
                    step: None,
                    at_ms: None,
                    lost: false,
                    tables: false,
                });
            });
        }
        self.guided_stopped(running);
    }

    /// Forgets the Guide's stopped kernel; `step` is the step it was
    /// running, which didn't finish and now says so instead of the
    /// daemon's error.
    pub(crate) fn guided_stopped(&self, step: Option<GuidedStepId>) {
        // Stop can end R itself instead of the step's code. The step was
        // stopped all the same, and its next Run starts R again.
        if step.is_some()
            && self.with_quick_untracked(|q| {
                q.stop == Stop::Stopping && q.work.as_ref().is_some_and(|w| w.step == step)
            }) == Some(true)
        {
            let language = self.guided_language();
            self.update_quick(|q| {
                q.loaded_in = None;
                q.rerun = None;
                q.stopped = Some(Stopped {
                    language,
                    step: None,
                    at_ms: None,
                    lost: false,
                    tables: false,
                });
            });
            return self.guided_halted();
        }
        if let Some(id) = step {
            super::ai_work::failed(self, id, approved::SESSION_ENDED);
        }
        let language = self.guided_language();
        self.update_quick(|q| {
            q.loaded_in = None;
            q.running = None;
            // The step's next run counts its own time.
            q.work = None;
            q.stop = Stop::No;
            if q.guide_draft.is_none() {
                q.busy = None;
            }
            q.progress = None;
            q.rerun = None;
            if step.is_some() {
                q.error = None;
                q.problem = None;
                q.missing_packages.clear();
            }
            q.stopped = Some(Stopped {
                language,
                step,
                at_ms: None,
                lost: false,
                tables: false,
            });
        });
    }

    /// A run with the Guide's kernel stopped: starts it again in the
    /// project, as the Guide first started it, and runs `rerun` once it is
    /// ready. False while it is still starting for the first time.
    pub(crate) fn guided_start_again(
        &self,
        step: Option<GuidedStepId>,
        rerun: impl FnOnce(&Workbench) + 'static,
    ) -> bool {
        if !self
            .with_quick_untracked(|q| q.stopped.is_some())
            .unwrap_or(false)
        {
            return false;
        }
        let rerun = Rerun::new(step, rerun);
        self.update_quick(|q| {
            q.stopped = None;
            q.error = None;
            q.problem = None;
            q.rerun = Some(rerun);
        });
        if self.guide_is_python() {
            self.py_start();
        } else {
            self.quick_start_r();
        }
        true
    }

    /// Runs `run` once the Guide's R is ready, starting it when `start`
    /// (RT-qPCR's R starts once Replicates and blanks is done).
    pub(crate) fn guided_start_r_then(
        &self,
        step: GuidedStepId,
        run: impl FnOnce(&Workbench) + 'static,
        start: bool,
    ) {
        let rerun = Rerun::new(Some(step), run);
        self.update_quick(|q| q.rerun = Some(rerun));
        if start {
            self.quick_start_r();
        }
    }

    /// The Guide's kernel is ready again: runs what waited for it, if
    /// anything did.
    pub(crate) fn guided_resume(&self) -> bool {
        let rerun = self.with_quick_untracked(|q| q.rerun.clone()).flatten();
        self.update_quick(|q| q.rerun = None);
        let Some(run) = rerun.and_then(|r| r.run.borrow_mut().take()) else {
            return false;
        };
        run(self);
        super::ai_work::r_settled(self);
        true
    }

    /// The footer's Stop: asked in its row first (`asked`), or the
    /// question's Cancel (Juanjose, 2026-12-07, Q925).
    pub fn guided_stop_ask(&self, asked: bool) {
        self.update_quick(|q| {
            if asked && q.work.as_ref().is_some_and(super::running::Work::stoppable) {
                q.stop = Stop::Asked;
            } else if q.stop == Stop::Asked {
                q.stop = super::running::Stop::No;
            }
        });
    }

    /// The question's red Stop: stops the step's request in the Guide's R
    /// or Python ("Stopping…" until it answers); the run then ends as
    /// stopped (`guided_halted`), and a step's next run doesn't start. The
    /// background program stops the request wherever it is, once it has
    /// it: it is told again until the run has ended, so that a Stop
    /// arriving with the request, or before it, counts too.
    pub fn guided_stop(&self) {
        let Some(session) = self
            .with_quick_untracked(|q| {
                q.work
                    .as_ref()
                    .filter(|work| work.stoppable())
                    .and_then(|work| work.session.clone())
            })
            .flatten()
        else {
            return;
        };
        self.update_quick(|q| q.stop = Stop::Stopping);
        if self.with_quick_untracked(|q| super::carried::still_busy(q).is_some()) == Some(true) {
            return self.guided_stop_carried();
        }
        let Some(daemon) = self.daemon() else { return };
        let wb = self.clone();
        self.task(async move {
            let going = || {
                wb.with_quick_untracked(|q| {
                    let running = q.running.as_ref().is_some_and(|(id, _)| *id == session);
                    q.stop == Stop::Stopping && running
                }) == Some(true)
            };
            while going() {
                let session = session.clone();
                let _ = daemon.call::<Value>(Call::Interrupt { session }).await;
                timer(STOP_AGAIN).await;
            }
        });
    }

    /// A step's run ended because of Stop before any of it had begun: it
    /// says "Stopped after 1m 12s", with a line in History.
    pub(crate) fn guided_halted(&self) {
        if let Some(id) = self.guided_halt() {
            super::ai_work::failed(self, id, approved::STOPPED);
        }
    }

    /// Closing or quitting stops the step that runs (Juanjose, 2026-12-23,
    /// `docs/design/guide-background-plan.md`): kept as stopped now, since
    /// nobody is here any more when the background program has stopped it.
    /// One whose results were being kept counts as stopped too: its next
    /// run (its figures) doesn't come. A step that the background program
    /// carries goes on.
    pub(crate) fn guided_leave(&self) {
        self.update_quick(|q| {
            if let Some(draft) = q.guide_draft.take() {
                q.analysis = Some(draft.borrow().clone());
            }
        });
        if self.with_quick_untracked(|q| {
            let work = q.work.as_ref().filter(|work| !work.carried);
            work.is_some_and(super::running::Work::stoppable)
        }) == Some(true)
        {
            self.guided_halt();
        }
    }

    fn guided_halt(&self) -> Option<GuidedStepId> {
        let now = crate::workbench::now_ms();
        let mut halted = None;
        self.update_quick(|q| {
            q.run_no += 1;
            let work = q.work.take();
            q.busy = None;
            q.running = None;
            q.progress = None;
            q.phase = None;
            q.stop = Stop::No;
            q.error = None;
            q.problem = None;
            q.missing_packages.clear();
            if let Some(work) = work
                && let Some(step) = work.step
            {
                let after_ms = now - work.started_ms;
                q.halted = Some(Halted {
                    step,
                    after_ms,
                    // Nothing of it had begun.
                    together: true,
                    tables: false,
                });
                halted = Some((step, after_ms, work.kind.is_step()));
            }
        });
        let (id, after_ms, own_run) = halted?;
        let author = super::ai_work::attribution(self, id).0;
        self.guide.figures.invalidate(id);
        self.guided_update(|analysis| {
            if own_run {
                let author = author.clone();
                step_result::stopped_line(analysis, id, now, after_ms, author);
            }
            if step_kept::compares(analysis.kind, id) {
                step_result::outdate_stopped(analysis, id);
            }
        });
        Some(id)
    }

    /// Whether the daemon has ended `session`, after a guided run in it
    /// failed.
    pub(crate) async fn guided_session_gone(&self, session: &str) -> bool {
        let Some(daemon) = self.daemon() else {
            return false;
        };
        daemon
            .call::<Vec<SessionInfo>>(Call::ListSessions)
            .await
            .is_ok_and(|sessions| {
                ended(sessions.iter().map(|s| (s.id.as_str(), s.status)), session)
            })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn stopped(language: GuidedLanguage, step: GuidedStepId) -> Stopped {
        Stopped {
            language,
            step: Some(step),
            at_ms: None,
            lost: false,
            tables: false,
        }
    }

    #[test]
    fn a_step_says_which_language_stopped_and_how_to_go_on() {
        let python = stopped(GuidedLanguage::Python, GuidedStepId::Quality);
        assert_eq!(
            python.footer(),
            "Python stopped, so this step didn't finish."
        );
        assert_eq!(
            python.page(),
            "Python stopped before this step finished. Nothing already saved was changed. \
             Run the step again to start Python and finish it."
        );
        let r = stopped(GuidedLanguage::R, GuidedStepId::Changed);
        assert_eq!(r.footer(), "R stopped, so this step didn't finish.");
        assert_eq!(
            r.page(),
            "R stopped before this step finished. Nothing already saved was changed. \
             Run the step again to start R and finish it."
        );
    }

    #[test]
    fn a_step_says_when_its_kernel_stopped_while_the_project_was_closed() {
        let now = crate::workbench::now_ms();
        let at = super::super::carried::at(now);
        let r = Stopped {
            at_ms: Some(now),
            ..stopped(GuidedLanguage::R, GuidedStepId::Quality)
        };
        assert_eq!(
            r.footer(),
            format!("R stopped {at}, so this step didn't finish.")
        );
        assert!(r.page().starts_with("R stopped before this step finished."));
        let lost = Stopped { lost: true, ..r };
        assert_eq!(
            lost.footer(),
            format!("R was interrupted {at}, so this step didn't finish.")
        );
        assert_eq!(
            lost.page(),
            "R was interrupted before this step finished, and left no result. Nothing already \
             saved was changed. Run the step again."
        );
        let samples = Stopped {
            step: Some(GuidedStepId::Samples),
            ..lost
        };
        assert_eq!(
            samples.page(),
            "R was interrupted before your samples were read, and left no result. Nothing \
             already saved was changed. Read them again."
        );
    }

    #[test]
    fn a_step_you_stopped_says_how_long_it_ran_and_to_run_it_again() {
        let halted = Halted {
            step: GuidedStepId::Changed,
            after_ms: 72_000,
            together: false,
            tables: false,
        };
        assert_eq!(
            halted.footer(),
            "Stopped after 1m 12s. Run it again to continue."
        );
        assert_eq!(
            halted.page(true),
            "You stopped this step after 1m 12s, before it finished. Some of its files may \
             already be new and others not, so run it again before using its results."
        );
        let together = Halted {
            together: true,
            ..halted
        };
        assert_eq!(
            together.page(true),
            "You stopped this step after 1m 12s, before it finished. Nothing already saved \
             was changed. What it had made before counts as out of date until you run it again."
        );
        assert_eq!(
            together.page(false),
            "You stopped this step after 1m 12s, before it finished. Nothing already saved \
             was changed."
        );
        let tables = Halted {
            tables: true,
            ..together
        };
        assert_eq!(
            tables.page(false),
            "You stopped this step after 1m 12s, while its figures were drawn. Its new tables \
             are saved."
        );
        assert!(halted.shows_on(GuidedStepId::Changed));
        assert!(!halted.shows_on(GuidedStepId::Pathways));
    }

    /// Only a finished step whose last run was stopped says so, for as long
    /// as no other run has finished.
    #[test]
    fn results_from_before_a_stopped_run_say_so() {
        use sandhill_proto::GuidedStatus;
        let mut analysis: sandhill_proto::GuidedAnalysis = serde_json::from_value(json!({
            "version": 1, "kind": "bulk-rnaseq", "name": "airway", "inputs": [],
            "steps": [{"id": "changed", "status": "done"}],
        }))
        .unwrap();
        let id = GuidedStepId::Changed;
        let says = |a: &sandhill_proto::GuidedAnalysis, unused: &[&str]| {
            results_before(&a.steps[0], unused)
        };
        assert_eq!(says(&analysis, &["Method"]), None);
        step_result::stopped_line(&mut analysis, id, 5, 72_000, None);
        assert_eq!(
            says(&analysis, &[]).unwrap(),
            "You stopped this step’s last run after 1m 12s. These results are from the run \
             before it."
        );
        assert_eq!(
            says(&analysis, &["Method", "Design"]).unwrap(),
            "You stopped this step’s last run after 1m 12s. These results are from the settings \
             before it. Not used yet: Method and Design."
        );
        for status in [GuidedStatus::NotRun, GuidedStatus::OutOfDate] {
            analysis.steps[0].status = status;
            assert_eq!(says(&analysis, &[]), None);
        }
        // A run that finished since, or one whose result wasn't kept.
        analysis.steps[0].status = GuidedStatus::Done;
        let stopped = analysis.steps[0].history[0].clone();
        analysis.steps[0]
            .history
            .push(sandhill_proto::GuideHistory {
                stopped_ms: None,
                elapsed_ms: Some(3),
                ..stopped.clone()
            });
        assert_eq!(says(&analysis, &[]), None);
        analysis.steps[0]
            .history
            .push(sandhill_proto::GuideHistory {
                unsaved: Some("the folder was renamed".into()),
                ..stopped
            });
        assert_eq!(says(&analysis, &[]), None);
    }

    #[test]
    fn your_samples_offers_read_again() {
        let samples = stopped(GuidedLanguage::Python, GuidedStepId::Samples);
        assert_eq!(
            samples.footer(),
            "Python stopped, so your samples weren't read."
        );
        assert_eq!(
            samples.page(),
            "Python stopped before your samples were read. Nothing already saved was changed. \
             Read Again starts Python and reads them."
        );
    }

    #[test]
    fn only_the_step_that_was_running_says_so() {
        let quality = stopped(GuidedLanguage::R, GuidedStepId::Quality);
        assert!(quality.shows_on(GuidedStepId::Quality));
        assert!(!quality.shows_on(GuidedStepId::Clusters));
        let between = Stopped {
            language: GuidedLanguage::R,
            step: None,
            at_ms: None,
            lost: false,
            tables: false,
        };
        assert!(!between.shows_on(GuidedStepId::Quality));
    }

    #[test]
    fn a_session_ended_or_missing_has_ended() {
        let sessions = [
            ("a", SessionStatus::Running),
            ("b", SessionStatus::Ended),
            ("c", SessionStatus::Starting),
        ];
        assert!(!ended(sessions, "a"));
        assert!(ended(sessions, "b"));
        assert!(!ended(sessions, "c"));
        assert!(ended(sessions, "d"));
    }
}
