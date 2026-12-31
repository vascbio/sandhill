//! A Guide's step told outside its project (Juanjose, 2026-12-23, Q1803 A,
//! `docs/design/done/guide-background-plan.md`, phase 5): what Recent says of it
//! while it runs and afterwards, the macOS notification as a run of a
//! minute or more ends while its step isn't on screen, and the step's name
//! beside its R in the device menu.
//!
//! The background program of each connected device tells of every project's
//! run, open or not ([`follow`]). What was heard is one memory for the whole
//! app ([`Memory`]), whichever connection said it, so each end is told once.
//! A notification needs a run that this Sandhill saw going: one that ended
//! before it was opened is Recent's alone. No clock decides that.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use nsh_core::prelude::*;
use sandhill_proto::{
    AppRequest, Call, GUIDE_CARD_NEWS, GuidedAnalysis, GuidedStepId, STEP_RUN_NEWS, StepRunEnded,
    StepRunKind, StepRunNews,
};

use crate::agents::notify;
use crate::daemon::Daemon;
use crate::devices::Devices;
use crate::notifications::{self, Act};
use crate::welcome::{base_name, host_label};
use crate::workbench::{Workbench, now_ms};

pub mod cards;
pub mod words;

/// A run notifies when it took at least this long: the agents' minute.
const LONG_MS: u64 = notify::LONG_TURN_MS as u64;

/// A project's last run, as this Mac heard of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub news: StepRunNews,
    /// When it began, by this Mac's clock.
    pub since_ms: i64,
}

impl Run {
    pub fn goes_on(&self) -> bool {
        self.news.end.is_none()
    }
}

/// Each project's run, by device and folder.
pub type Runs = HashMap<(String, String), Run>;

/// What was heard of the runs since Sandhill was opened.
#[derive(Default)]
pub struct Memory {
    /// Seen going, by device and run.
    going: HashSet<(String, String)>,
    /// Their end has been told, or is not to be.
    ended: HashSet<(String, String)>,
    /// Their end is in the project, by device and run.
    saved: HashSet<(String, String)>,
    /// Nothing more is to be said of them: shown in their project, or a
    /// newer run took their place.
    gone: HashSet<(String, String)>,
    pub(crate) cards: cards::Known,
}

/// Whether a run's end is one that notifies: a step's own Run, which the
/// analyst or an agent asked for. Not the reading of samples, which starts
/// by itself, nor new cutoffs and figures drawn again or for the first time,
/// which follow a press on the page. Recent has all of them.
pub fn notifies(news: &StepRunNews) -> bool {
    let step = news.step.is_some_and(|step| step != GuidedStepId::Samples);
    news.kind == StepRunKind::Step && step
}

impl Memory {
    /// The run's end, if it is told now. `seen` says whether its step is
    /// on screen.
    pub fn tells<'a>(
        &mut self,
        host: &str,
        news: &'a StepRunNews,
        seen: impl FnOnce() -> bool,
    ) -> Option<&'a StepRunEnded> {
        let id = (host.to_owned(), news.run.clone());
        let Some(end) = &news.end else {
            // One whose result couldn't be saved goes on once more.
            if !news.gone && !self.ended.contains(&id) {
                self.going.insert(id);
            }
            return None;
        };
        let went = self.going.remove(&id);
        if !self.ended.insert(id) || !went {
            return None;
        }
        (notifies(news) && end.took_ms >= LONG_MS && !seen()).then_some(end)
    }

    /// Takes the news into what each project's run is now. Whether that
    /// changed. Two connections to a device can tell the same run, one
    /// later than the other.
    pub fn takes(&mut self, runs: &mut Runs, host: &str, news: StepRunNews, now_ms: i64) -> bool {
        let at = (host.to_owned(), news.project.clone());
        let id = (host.to_owned(), news.run.clone());
        let known = runs.get(&at);
        let same = known.filter(|known| known.news.run == news.run);
        if news.gone {
            self.gone.insert(id);
            return same.is_some() && runs.remove(&at).is_some();
        }
        if self.gone.contains(&id) {
            return false;
        }
        let end = news.end.as_ref();
        if end.is_some_and(|end| end.unwritten.is_none()) {
            self.saved.insert(id);
        } else if self.saved.contains(&id) {
            return false;
        }
        let ran_ms = match &news.end {
            Some(end) => end.ago_ms + end.took_ms,
            None => news.elapsed_ms,
        };
        let since_ms = now_ms - ran_ms as i64;
        if let Some(other) = known.filter(|_| same.is_none()) {
            let newer = other.news.started_ms > news.started_ms;
            let older = if newer { &news.run } else { &other.news.run };
            self.gone.insert((host.to_owned(), older.clone()));
            if newer {
                return false;
            }
        }
        let run = Run {
            since_ms: same.map_or(since_ms, |same| same.since_ms),
            news,
        };
        if same.is_some_and(|same| words_alike(same, &run)) {
            return false;
        }
        runs.insert(at, run);
        true
    }
}

/// Only its times differ, which every message has anew.
fn words_alike(a: &Run, b: &Run) -> bool {
    let still = |run: &Run| {
        let mut news = run.news.clone();
        news.elapsed_ms = 0;
        if let Some(end) = &mut news.end {
            end.ago_ms = 0;
        }
        (news, run.since_ms)
    };
    still(a) == still(b)
}

/// The R and Python sessions on `host` that a Guide's step runs in now.
pub(crate) fn sessions_at_work(runs: &Runs, host: &str) -> HashSet<String> {
    let here = runs
        .iter()
        .filter(|((on, _), run)| on == host && run.goes_on());
    here.filter_map(|(_, run)| run.news.session.clone())
        .collect()
}

/// A step that runs now, for the row of the R or Python it runs in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StepIn {
    pub words: String,
    pub project: String,
    pub project_name: String,
}

/// The step that runs in `session` on `host` (tracked).
pub(crate) fn step_in(d: &Devices, host: &str, session: &str) -> Option<StepIn> {
    let (project, words) = d.runs.with(|runs| {
        let mut here = runs
            .iter()
            .filter(|((on, _), run)| on == host && run.goes_on());
        let ((_, project), run) =
            here.find(|(_, run)| run.news.session.as_deref() == Some(session))?;
        Some((project.clone(), words::beside_kernel(&run.news)))
    })?;
    Some(StepIn {
        words,
        project_name: project_name(d, host, &project),
        project,
    })
}

/// A project's name as Recent lists it.
fn project_name(d: &Devices, host: &str, project: &str) -> String {
    let name = d.machines.with_untracked(|machines| {
        let recent = machines.get(host)?.recent.as_ref()?.as_ref().ok()?;
        let info = recent.iter().find(|info| info.path == project)?;
        Some(info.name.clone())
    });
    name.unwrap_or_else(|| base_name(project).to_owned())
}

/// Asks `daemon` for the device's runs and to be told of each change, which
/// comes with the connection's requests ([`heard`]).
pub(crate) fn follow(d: &Devices, on: &str, daemon: &Daemon) {
    let before: Vec<(String, String)> = d.runs.with_untracked(|runs| {
        let here = runs.iter().filter(|((host, _), _)| host == on);
        here.map(|((_, project), run)| (project.clone(), run.news.run.clone()))
            .collect()
    });
    let listed = daemon.call::<Vec<StepRunNews>>(Call::FollowStepRuns);
    let (list, host) = (d.clone(), on.to_owned());
    d.task(async move {
        let Ok(listed) = listed.await else {
            return;
        };
        // Those shown or cleaned up while nobody here listened.
        list.runs.update(|runs| {
            for (project, run) in before {
                let at = (host.clone(), project);
                let there = listed.iter().any(|news| news.run == run);
                if !there && runs.get(&at).is_some_and(|known| known.news.run == run) {
                    runs.remove(&at);
                }
            }
        });
        for news in listed {
            told(&list, &host, news);
        }
    });
    cards::read(d, on, daemon);
}

/// A connection's request, when it is news of a run or of an agent's card.
/// Whether it was.
pub(crate) fn heard(d: &Devices, host: &str, request: &AppRequest) -> bool {
    if request.method == GUIDE_CARD_NEWS {
        cards::heard(d, host, request);
        return true;
    }
    if request.method != STEP_RUN_NEWS {
        return false;
    }
    match serde_json::from_value(request.params.clone()) {
        Ok(news) => told(d, host, news),
        Err(err) => tracing::warn!("a run's news can't be read: {err}"),
    }
    true
}

fn told(d: &Devices, host: &str, news: StepRunNews) {
    let end = {
        let mut memory = d.run_memory();
        let end = memory.tells(host, &news, || on_screen(d, host, &news));
        end.cloned()
    };
    if let Some(end) = end {
        notify_end(d, host, &news, &end);
    }
    // Its R or Python has started, or has ended: Recent counts them. One
    // whose project is closed says so once more when it is gone.
    let begins_or_ends = d.runs.with_untracked(|runs| {
        let known = runs.get(&(host.to_owned(), news.project.clone()));
        news.end.is_some() || known.is_none_or(|known| known.news.run != news.run)
    });
    let mut runs = d.runs.get_untracked();
    let changed = d.run_memory().takes(&mut runs, host, news, now_ms());
    if changed {
        d.runs.set(runs);
    }
    if begins_or_ends {
        d.fetch_soon(host);
    }
}

/// Whether the run's step is on screen: the main window in front and not
/// minimised, its project in front, and the Guide showing that step.
fn on_screen(d: &Devices, host: &str, news: &StepRunNews) -> bool {
    untracked(|| {
        d.projects_open().into_iter().any(|(wb, on, project)| {
            let shows = || {
                wb.with_quick_untracked(|q| {
                    let analysis = q.analysis.as_ref()?;
                    crate::quick::guided::open_step(analysis, q.step_open)
                })
            };
            on == host
                && project == news.project
                && notify::in_front(&wb)
                && wb.layout.show_middle.get()
                && wb.guide_selected()
                && shows().flatten() == news.step
        })
    })
}

/// What a press on a notification opens: a project, its Guide on a step.
#[derive(Clone, Debug, PartialEq)]
struct Place {
    host: String,
    project: String,
    /// None for a count of reads, whose notice names no step.
    step: Option<GuidedStepId>,
}

impl Place {
    /// The step it opens in `analysis`: a count of reads, the one that
    /// counts them or finds their peaks.
    fn step_in(&self, analysis: &GuidedAnalysis) -> GuidedStepId {
        self.step
            .unwrap_or_else(|| crate::quick::guided::reads::count_step(analysis))
    }
}

thread_local! {
    /// What the notifications shown in this run are about, by their ids.
    static PLACES: RefCell<HashMap<String, Place>> = RefCell::default();
    /// The step to show once its project is open.
    static NEXT: RefCell<Option<Place>> = const { RefCell::new(None) };
}

fn notify_end(d: &Devices, host: &str, news: &StepRunNews, end: &StepRunEnded) {
    let Some(step) = news.step else {
        return;
    };
    let name = project_name(d, host, &news.project);
    let away = host != sandhill_link::LOCAL;
    let said = words::notification(news, end, &name, &host_label(host), away);
    let id = format!("step:{host}:{}", news.run);
    let place = Place {
        host: host.to_owned(),
        project: news.project.clone(),
        step: Some(step),
    };
    post(id, said, place);
}

/// A press on the notification `id`, of a count of reads
/// (`crate::quick::guided::reads::banners`), opens `project` on the step
/// that counted them.
pub(crate) fn opens_count(id: &str, host: &str, project: &str) {
    let place = Place {
        host: host.to_owned(),
        project: project.to_owned(),
        step: None,
    };
    PLACES.with(|places| places.borrow_mut().insert(id.to_owned(), place));
}

/// Shows a notification that opens `place`, unless the switch is off.
/// Whether it did.
fn post(id: String, (title, body): (String, String), place: Place) -> bool {
    let on = crate::settings::general().agent_notifications;
    if on {
        PLACES.with(|places| places.borrow_mut().insert(id.clone(), place));
        notifications::post(Act::Show { id, title, body });
    }
    on
}

/// Asks macOS once whether Sandhill may show notifications: the first time
/// a step's Run is pressed that can end in one, and not while the switch is
/// off.
pub(crate) fn ask_once() {
    if crate::settings::general().agent_notifications {
        notifications::ask_once();
    }
}

/// A notification of a step or a count was pressed: its project opens or
/// comes to the front, with the Guide on that step. Whether it was one.
pub(crate) fn pressed(id: &str) -> bool {
    let Some(place) = PLACES.with(|places| places.borrow().get(id).cloned()) else {
        return false;
    };
    let open = crate::devices::devices().projects_open();
    let open = open
        .into_iter()
        .find(|(_, host, project)| *host == place.host && *project == place.project);
    NEXT.with(|next| *next.borrow_mut() = Some(place.clone()));
    crate::welcome::open_project_window(&place.host, &place.project);
    if let Some((wb, ..)) = open {
        show_pressed(&wb);
    }
    true
}

/// Shows the step whose notification was pressed, once `wb`'s analysis has
/// been read.
pub(crate) fn show_pressed(wb: &Workbench) {
    if wb.with_quick_untracked(|q| q.card_read && q.analysis.is_some()) != Some(true) {
        return;
    }
    let ours = |place: &mut Place| {
        place.host == wb.host && wb.project_path().as_deref() == Some(&*place.project)
    };
    let Some(place) = NEXT.with(|next| next.borrow_mut().take_if(ours)) else {
        return;
    };
    wb.update_quick(|q| q.step_open = q.analysis.as_ref().map(|a| place.step_in(a)));
    wb.select_guide();
}

#[cfg(test)]
mod tests;
