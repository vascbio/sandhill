//! The Guide's R or Python stopping, by a crash or from the Console
//! (Juanjose, 2026-11-27). The step that was running says so plainly: which
//! language stopped, that the step didn't finish, and that nothing already
//! saved was changed. Its Run (Read Again on Your samples) starts the same
//! kernel again in the project and runs the step again; earlier steps keep
//! their saved results. One path for R and Python, in the Guide only: the
//! Console and notebooks restart their own kernels.

use std::cell::RefCell;
use std::rc::Rc;

use sandhill_proto::{
    Call, EVENT_SESSION_ENDED, Event, GuidedLanguage, GuidedStepId, SessionInfo, SessionStatus,
};

use crate::workbench::Workbench;

/// The Guide's kernel stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped {
    pub language: GuidedLanguage,
    /// The step that was running and didn't finish; `None` when the kernel
    /// stopped between steps, which needs no words: the next Run starts it.
    pub step: Option<GuidedStepId>,
}

impl Stopped {
    /// Whether `id`'s footer and page say so.
    pub fn shows_on(self, id: GuidedStepId) -> bool {
        self.step == Some(id)
    }

    /// The footer's line on the step that was running.
    pub fn footer(self) -> String {
        let language = self.language.label();
        if self.step == Some(GuidedStepId::Samples) {
            format!("{language} stopped, so your samples weren't read.")
        } else {
            format!("{language} stopped, so this step didn't finish.")
        }
    }

    /// The whole reason, on the page of the step that was running.
    pub fn page(self) -> String {
        let language = self.language.label();
        if self.step == Some(GuidedStepId::Samples) {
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
/// interrupted run comes back as an error, which this tells apart. The
/// step's scripts write each file whole (to a temporary, then renamed),
/// but one after another, so a stop can leave some of its files new and
/// others old: the step is out of date, and nothing says the last results
/// were kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Halted {
    pub step: GuidedStepId,
    /// How long it had run, in milliseconds.
    pub after_ms: i64,
}

impl Halted {
    /// Whether `id`'s footer and page say so.
    pub fn shows_on(self, id: GuidedStepId) -> bool {
        self.step == id
    }

    /// The footer's line: "Stopped after 1m 12s. Run it again to continue."
    pub fn footer(self) -> String {
        format!(
            "Stopped after {}. Run it again to continue.",
            crate::units::duration(self.after_ms)
        )
    }

    /// The step's page: what stopping did to its files.
    pub fn page(self) -> String {
        format!(
            "You stopped this step after {}, before it finished. Some of its files may \
             already be new and others not, so run it again before using its results.",
            crate::units::duration(self.after_ms)
        )
    }
}

/// A guided run, as Run pressed it.
type Run = Box<dyn FnOnce(&Workbench)>;

/// A guided run waiting for the Guide's kernel to start again.
#[derive(Clone)]
pub struct Rerun(Rc<RefCell<Option<Run>>>);

impl Rerun {
    fn new(run: impl FnOnce(&Workbench) + 'static) -> Self {
        Rerun(Rc::new(RefCell::new(Some(Box::new(run)))))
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
    fn guided_language(&self) -> GuidedLanguage {
        if self.guide_is_python() {
            GuidedLanguage::Python
        } else {
            GuidedLanguage::R
        }
    }

    /// A session event (`on_event`): the Guide's session ending means its
    /// kernel stopped, during the step that was running in it, if any.
    pub fn guided_session_ended(&self, event: &Event) {
        if event.msg_type != EVENT_SESSION_ENDED {
            return;
        }
        let Some(Some(running)) = self.with_quick_untracked(|q| {
            (q.analysis.is_some() && q.loaded_in.as_deref() == Some(event.session.as_str())).then(
                || {
                    q.running
                        .as_ref()
                        .filter(|(session, _)| *session == event.session)
                        .and_then(|(_, step)| *step)
                },
            )
        }) else {
            return;
        };
        self.guided_stopped(running);
    }

    /// Forgets the Guide's stopped kernel; `step` is the step it was
    /// running, which didn't finish and now says so instead of the
    /// daemon's error.
    pub(crate) fn guided_stopped(&self, step: Option<GuidedStepId>) {
        if let Some(id) = step {
            super::ai_work::failed(
                self,
                id,
                "The Guide’s session ended before the step finished.",
            );
        }
        if let Some(id @ GuidedStepId::CompareGroups) = step {
            self.guided_update(|analysis| super::qpcr::answer::cut_short(analysis, id));
        }
        let language = self.guided_language();
        self.update_quick(|q| {
            q.loaded_in = None;
            q.running = None;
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
            q.stopped = Some(Stopped { language, step });
        });
    }

    /// A run with the Guide's kernel stopped: starts it again in the
    /// project, as the Guide first started it, and runs `rerun` once it is
    /// ready. False while it is still starting for the first time.
    pub(crate) fn guided_start_again(&self, rerun: impl FnOnce(&Workbench) + 'static) -> bool {
        if !self
            .with_quick_untracked(|q| q.stopped.is_some())
            .unwrap_or(false)
        {
            return false;
        }
        let rerun = Rerun::new(rerun);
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
    pub(crate) fn guided_start_r_then(&self, run: impl FnOnce(&Workbench) + 'static, start: bool) {
        let rerun = Rerun::new(run);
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
        let Some(run) = rerun.and_then(|r| r.0.borrow_mut().take()) else {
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
                q.stop = super::running::Stop::Asked;
            } else if q.stop == super::running::Stop::Asked {
                q.stop = super::running::Stop::No;
            }
        });
    }

    /// The question's red Stop: interrupts the step's request in the
    /// Guide's R or Python ("Stopping…" until it answers); the run then
    /// ends as stopped (`guided_halted`), and a step's next run doesn't
    /// start.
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
        self.update_quick(|q| q.stop = super::running::Stop::Stopping);
        if let Some(daemon) = self.daemon() {
            daemon.fire(Call::Interrupt { session });
        }
    }

    /// A step's run ended because of Stop: it says "Stopped after 1m
    /// 12s", and it is out of date, with the steps after it, since some of
    /// its files may be new (`Halted`).
    pub(crate) fn guided_halted(&self) {
        let now = crate::workbench::now_ms();
        let mut halted = None;
        self.update_quick(|q| {
            let work = q.work.take();
            q.busy = None;
            q.running = None;
            q.progress = None;
            q.phase = None;
            q.stop = super::running::Stop::No;
            q.error = None;
            q.problem = None;
            q.missing_packages.clear();
            if let Some(work) = work
                && let Some(step) = work.step
            {
                q.halted = Some(Halted {
                    step,
                    after_ms: now - work.started_ms,
                });
                halted = Some(step);
            }
        });
        let Some(id) = halted else {
            return;
        };
        super::ai_work::failed(self, id, "The analyst stopped the step.");
        self.guide.figures.invalidate(id);
        self.guided_update(|analysis| {
            // RT-qPCR's Reference genes had only its figures drawn: its
            // numbers aren't R's, and Compare groups stands on them.
            if id == GuidedStepId::ReferenceGenes {
                return;
            }
            if let Some(step) = super::step_mut(analysis, id)
                && super::finished(step.status)
            {
                step.status = sandhill_proto::GuidedStatus::OutOfDate;
            }
            super::outdate_after(analysis, id);
        });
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
    use super::*;

    fn stopped(language: GuidedLanguage, step: GuidedStepId) -> Stopped {
        Stopped {
            language,
            step: Some(step),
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
    fn a_step_you_stopped_says_how_long_it_ran_and_to_run_it_again() {
        let halted = Halted {
            step: GuidedStepId::Changed,
            after_ms: 72_000,
        };
        assert_eq!(
            halted.footer(),
            "Stopped after 1m 12s. Run it again to continue."
        );
        assert_eq!(
            halted.page(),
            "You stopped this step after 1m 12s, before it finished. Some of its files may \
             already be new and others not, so run it again before using its results."
        );
        assert!(!halted.page().contains("Nothing already saved was changed"));
        assert!(halted.shows_on(GuidedStepId::Changed));
        assert!(!halted.shows_on(GuidedStepId::Pathways));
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
