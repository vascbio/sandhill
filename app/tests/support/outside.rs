//! What Sandhill says of a project outside it: Recent's rows, and the
//! notifications, which a test's app records and never posts.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use nsh_testing::Headless;
use sandhill::notifications::{Act, recorded};

use super::guide_bench::alone;
use super::guide_held::{LONG, answers, name, press_close};
use super::guide_peaks::wait_for;
use super::guide_world::World;
use super::{recovery, wait_outside, welcome_back};

/// Welcome's page of that name.
const RECENT: &str = "id:page-projects";

/// How many notifications the tests before this one left: the list is the
/// whole program's, and their projects have the same name.
static BEFORE: AtomicUsize = AtomicUsize::new(0);

/// One test at a time, each with only its own notifications.
pub fn begin() -> impl Drop {
    let alone = alone();
    BEFORE.store(recorded().len(), Ordering::SeqCst);
    alone
}

/// What was shown for `w`'s steps: each notification's id, title and words.
pub fn told(w: &World) -> Vec<[String; 3]> {
    let ours = format!("{}: ", name(w));
    let all = recorded().into_iter().skip(BEFORE.load(Ordering::SeqCst));
    all.filter_map(|act| match act {
        Act::Show { id, title, body } if title.starts_with(&ours) => Some([id, title, body]),
        _ => None,
    })
    .collect()
}

pub fn is_told(app: &mut Headless, w: &World, times: usize) {
    wait_outside(app, "the notification", LONG, || told(w).len() >= times);
    // Its R ends too, which is said once more.
    app.wait(Duration::from_secs(2)).unwrap();
    assert_eq!(told(w).len(), times, "{:?}", told(w));
}

/// Pressed, as macOS reports a press to the app.
pub fn press_notice(app: &mut Headless, id: &str) {
    app.engine().control().dispatch_event(
        nsh_core::ROOT_ID,
        nsh_core::EventKind::Notification,
        nsh_core::EventPayload::Map(vec![(
            nsh_core::notifications::NotificationEvent::PRESSED,
            nsh_core::PayloadValue::Str(id.to_owned()),
        )]),
    );
}

pub fn close_project(app: &mut Headless, w: &World) {
    answers(app, "Close");
    press_close(app, w);
    welcome_back(app, LONG);
    app.press(RECENT).unwrap();
}

/// Recent's row of the project, in the group titled `group`.
pub fn recent(w: &World, group: &str, words: &str) -> String {
    format!(
        "id:recent-group-{group} >> id:project-{} >> id:project-state >> text:{words}",
        w.project
    )
}

/// Recent has nothing more to say of the project, nor of its R, which ends
/// a moment after the project has closed.
pub fn nothing_to_say(app: &mut Headless, w: &World) {
    wait_for(app, &recent(w, "opened-before", "opened today"));
}

/// Sandhill opened with no project: Welcome alone.
pub fn open_on_welcome(w: &World) -> Headless {
    recovery::set_env(&w.dir.app_daemon(&w.exe).unwrap(), &w.home, &w.state);
    let mut app = Headless::start(super::app_config(1650.0, 962.0)).unwrap();
    app.wait_for_within(RECENT, LONG).unwrap();
    app.press(RECENT).unwrap();
    app
}
