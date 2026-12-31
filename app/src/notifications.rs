//! Sandhill's macOS notifications, in one place: what an agent
//! (`crate::agents::notify`), a Guide's step (`crate::step_news`) or a count
//! of reads (`crate::quick::guided::reads::banners`) decided to show is
//! posted here, macOS is asked here, and a click comes in here.
//!
//! Only Sandhill's own program posts and asks ([`post_for_real`]). In a
//! test, and while the check aid drives the app, what would have shown is
//! kept instead ([`recorded`]).

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use nsh_core::notifications::Notification;
use nsh_core::prelude::*;

/// What to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Show {
        id: String,
        title: String,
        body: String,
    },
    /// Take it off Notification Centre: its question was answered.
    Close(String),
}

/// Sandhill's own program runs, not a test.
static REAL: AtomicBool = AtomicBool::new(false);
/// What would have been posted while recording.
static RECORDED: Mutex<Vec<Act>> = Mutex::new(Vec::new());
/// macOS was asked (or, recording, would have been) in this run.
static ASKED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// The app listens to the notifications pressed.
    static LISTENING: Cell<bool> = const { Cell::new(false) };
    /// Shown in this run, so the same news shows once.
    static SHOWN: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Posts notifications and asks macOS from now on. For the program's own
/// start (`crate::run`) and nothing else: a test never calls it.
pub(crate) fn post_for_real() {
    REAL.store(true, Ordering::SeqCst);
}

fn recording() -> bool {
    !REAL.load(Ordering::SeqCst) || crate::checks::folder().is_some()
}

/// What was recorded instead of posted, oldest first.
pub fn recorded() -> Vec<Act> {
    RECORDED.lock().map(|r| r.clone()).unwrap_or_default()
}

/// Whether macOS was asked (recording: would have been) in this run.
pub fn asked() -> bool {
    ASKED.load(Ordering::SeqCst)
}

/// Shows or takes off a notification; the same news shows once.
pub(crate) fn post(act: Act) {
    if let Act::Show { id, .. } = &act
        && !SHOWN.with(|s| s.borrow_mut().insert(id.clone()))
    {
        return;
    }
    if recording() {
        if let Ok(mut all) = RECORDED.lock() {
            all.push(act);
        }
        return;
    }
    match act {
        Act::Show { id, title, body } => {
            drop(show_notification(Notification::new(id, title, body)));
        }
        Act::Close(id) => close_notification(id),
    }
}

/// Asks macOS once whether Sandhill may show notifications: when the first
/// thing starts that can end in one, never at launch. macOS shows its
/// question only once; a "no" is never asked again.
pub(crate) fn ask_once() {
    if ASKED.swap(true, Ordering::SeqCst) || recording() {
        return;
    }
    drop(request_notification_permission());
}

/// Listens to the notifications pressed, once for the app. Listening
/// shows nothing and asks nothing, so it goes on while recording: a test
/// presses as macOS reports a press.
pub(crate) fn listen() {
    if LISTENING.with(|l| l.replace(true)) {
        return;
    }
    crate::tasks::lasting(async {
        loop {
            let id = next_notification_press().await.id;
            pressed(&id);
        }
    });
}

/// A notification was pressed: what it is about comes to the front, for
/// each of them (Juanjose, 2026-12-31, Q1723). Whether it was one of this
/// run's.
pub fn pressed(id: &str) -> bool {
    crate::step_news::pressed(id) || crate::agents::notify::pressed(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every test runs so, whatever it presses.
    #[test]
    fn nothing_is_posted_unless_the_program_itself_runs() {
        assert!(recording());
        ask_once();
        assert!(asked());
        let act = Act::Show {
            id: "test:once".into(),
            title: "PBMC".into(),
            body: "Ran".into(),
        };
        post(act.clone());
        post(act.clone());
        let shown = recorded().into_iter().filter(|a| *a == act).count();
        assert_eq!(shown, 1, "the same news shows once");
    }
}
