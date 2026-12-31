//! The Console's kernel choice, per-session drafts and journaled runs.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    rc::Rc,
    time::{Duration, Instant},
};

use nsh_base::{
    Editor, EditorApi, EditorClasses, EditorCommand, EditorPosition, EditorSelection, editor,
    editor::{EditorContextMenuEvent, EditorReadOnlyTyping},
};
use nsh_core::{KeyEvent, element::input, keyboard::KeyCapture, keymap::Keystroke, prelude::*};
use sandhill_proto::{
    Call, CellRef, EVENT_INPUT_REPLY, EVENT_INPUT_REQUEST, EVENT_RUN_FINISHED, EVENT_RUN_STARTED,
    EVENT_SESSION_ENDED, Event, HistoryPage, IsCompleteReply, RunStarted, SessionInfo, SessionRun,
    SessionRuns, SessionStatus, Subscribed, is_not_run,
};
use serde_json::Value;

use super::{icon_button, in_window, note, require_trust};
use crate::{
    icons::icon,
    look, notebook,
    workbench::{Session, Workbench},
};

const RUNS: usize = 100;
/// How long Enter waits, at most, for the kernel to finish the app's own
/// work after a run before asking whether code is finished: the daemon's
/// limit for that answer. Then the session's checker answers (Juanjose,
/// 2026-12-17, Q1458 B).
const SETTLE: Duration = Duration::from_secs(1);
/// How often that wait looks again.
const SETTLE_STEP: Duration = Duration::from_millis(50);
/// Just after a run ends, the app's own reads (the Variables list) may not
/// have started yet.
const AFTER_RUN: Duration = Duration::from_millis(300);
/// A quiet run older than this no longer holds Enter back (its end was
/// lost; the wait is capped by [`SETTLE`] anyway).
const QUIET_LONGEST: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq)]
struct Question {
    prompt: String,
    password: bool,
}

#[derive(Clone, PartialEq)]
struct Run {
    id: String,
    code: String,
    cell: Option<CellRef>,
    by: Option<String>,
    outputs: Vec<Value>,
    pending: bool,
    /// When it started and ended, as the daemon recorded them
    /// (milliseconds since the epoch), and how it ended (`ok`, `error`,
    /// `aborted`).
    started_ms: Option<i64>,
    finished_ms: Option<i64>,
    status: Option<String>,
}

impl From<SessionRun> for Run {
    fn from(run: SessionRun) -> Self {
        Self {
            id: run.run,
            code: run.code,
            cell: run.cell,
            by: run.by,
            outputs: run.outputs,
            pending: run.finished_ms.is_none(),
            started_ms: Some(run.started_ms),
            finished_ms: run.finished_ms,
            status: run.status,
        }
    }
}

/// The Guide's own runs carry this source; the Guide's footer has their
/// time, so the Console shows none for them (Juanjose, 2026-12-07, Q926).
const GUIDE_SOURCE: &str = "Sandhill";

impl Run {
    fn guides(&self) -> bool {
        self.by.as_deref() == Some(GUIDE_SOURCE)
    }

    /// How long it took, once it ended.
    fn took_ms(&self) -> Option<i64> {
        Some(self.finished_ms? - self.started_ms?)
    }

    /// Its end, in the notebook cells' words: "took 1m 56s" for a run of 3
    /// seconds or more (`look::motion::shows_took`; Juanjose, 2026-12-07,
    /// Q932), or "failed after 12s" (`failed`) for any failed run, however
    /// short; nothing for the Guide's runs, whose time the Guide's footer
    /// has.
    fn end_words(&self) -> Option<(String, bool)> {
        if self.pending || self.guides() {
            return None;
        }
        let took = self.took_ms()?;
        let words = crate::units::duration(took);
        match self.status.as_deref() {
            Some("ok") | None => {
                look::motion::shows_took(took).then(|| (format!("took {words}"), false))
            }
            _ => Some((format!("failed after {words}"), true)),
        }
    }
}

/// What runs in a session, for the prompt and the Console tab: nothing,
/// the Guide's run (the spinner without a time), or a run started at
/// `started_ms` (the oldest still going that isn't the Guide's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Running {
    Idle,
    Guide,
    Since(i64),
}

impl Running {
    fn of(runs: &[Run]) -> Self {
        let mut pending = runs.iter().filter(|run| run.pending).peekable();
        if pending.peek().is_none() {
            return Running::Idle;
        }
        pending
            .filter(|run| !run.guides())
            .find_map(|run| run.started_ms)
            .map_or(Running::Guide, Running::Since)
    }

    pub fn busy(self) -> bool {
        self != Running::Idle
    }

    pub fn since(self) -> Option<i64> {
        match self {
            Running::Since(ms) => Some(ms),
            _ => None,
        }
    }
}

#[derive(Clone)]
struct Transcript {
    runs: Signal<Vec<Run>>,
    question: Signal<Option<Question>>,
    cleared: Signal<Vec<String>>,
    events: Rc<RefCell<RunEvents>>,
    /// The kernel's quiet runs, which the Console doesn't show (the
    /// Variables list read after each run), by when each started.
    quiet: Rc<RefCell<HashMap<String, Instant>>>,
    /// When a run, quiet or not, last ended.
    ended: Rc<Cell<Option<Instant>>>,
    /// The run whose "took 1m 56s" shows at the prompt's right end: the
    /// last to end, until something is typed (Juanjose, 2026-12-07, Q926).
    took: Signal<Option<String>>,
}

#[derive(Default)]
struct RunEvents {
    loading: bool,
    waiting: BTreeMap<i64, Event>,
    collected: HashMap<String, BTreeMap<i64, (String, Value)>>,
    /// The runs with collected outputs not shown yet, and whether a display
    /// came, which can be a web page ([`Transcript::show_outputs`]).
    unshown: HashMap<String, bool>,
}

impl Transcript {
    /// Whether `run` came from a script (`.R` or `.py`), a line or all of
    /// it.
    fn ran_a_script(&self, run: &str) -> bool {
        self.runs.with_untracked(|runs| {
            runs.iter().any(|r| {
                r.id == run
                    && r.cell
                        .as_ref()
                        .is_some_and(|c| crate::panes::viewer::is_script(&c.file))
            })
        })
    }

    fn new() -> Self {
        Self {
            runs: signal(Vec::new()),
            question: signal(None),
            cleared: signal(Vec::new()),
            events: Rc::new(RefCell::new(RunEvents {
                loading: true,
                ..RunEvents::default()
            })),
            quiet: Rc::default(),
            ended: Rc::default(),
            took: signal(None),
        }
    }

    /// Whether the kernel is finishing the app's own work after a run (a
    /// quiet run, or a run that ended a moment ago): the daemon says
    /// "unknown" to the is-complete question meanwhile.
    fn settling(&self) -> bool {
        self.quiet
            .borrow()
            .values()
            .any(|at| at.elapsed() < QUIET_LONGEST)
            || self.ended.get().is_some_and(|at| at.elapsed() < AFTER_RUN)
    }

    /// An output waits for [`Self::show_outputs`]; what else comes finds
    /// those before it shown.
    fn event(&self, wb: &Workbench, event: &Event) {
        if !is_output(&event.msg_type) {
            self.show_outputs(wb, &event.session);
        }
        if let Some(id) = &event.run {
            match event.msg_type.as_str() {
                EVENT_RUN_STARTED if event.content["quiet"].as_bool() == Some(true) => {
                    self.quiet.borrow_mut().insert(id.clone(), Instant::now());
                }
                EVENT_RUN_FINISHED => {
                    self.quiet.borrow_mut().remove(id);
                    self.ended.set(Some(Instant::now()));
                }
                _ => {}
            }
        }
        let mut state = self.events.borrow_mut();
        if state.loading {
            state.waiting.insert(event.seq, event.clone());
            return;
        }
        let Some(id) = &event.run else { return };
        if event.msg_type == EVENT_RUN_STARTED && event.content["quiet"].as_bool() != Some(true) {
            let code = event.content["code"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            let cell = serde_json::from_value(event.content["cell"].clone()).ok();
            let by = event.content["by"].as_str().map(str::to_owned);
            self.runs.update(|runs| {
                if runs.iter().all(|run| &run.id != id) {
                    let extra = (runs.len() + 1).saturating_sub(RUNS);
                    runs.drain(..extra);
                    runs.push(Run {
                        id: id.clone(),
                        code,
                        cell,
                        by,
                        outputs: Vec::new(),
                        pending: true,
                        started_ms: Some(event.ts_ms),
                        finished_ms: None,
                        status: None,
                    });
                }
            });
            return;
        }
        if !self
            .runs
            .with_untracked(|runs| runs.iter().any(|run| &run.id == id && run.pending))
        {
            return;
        }
        match event.msg_type.as_str() {
            EVENT_INPUT_REQUEST => {
                self.question.set(Some(question(event)));
            }
            EVENT_INPUT_REPLY => {
                self.question.set(None);
            }
            EVENT_RUN_FINISHED => {
                state.collected.remove(id);
                self.question.set(None);
                let status = event.content["status"].as_str().map(str::to_owned);
                let mut last = false;
                self.runs.update(|runs| {
                    if let Some(run) = runs.iter_mut().find(|run| &run.id == id) {
                        run.pending = false;
                        run.finished_ms = Some(event.ts_ms);
                        run.status = status;
                    }
                    last = !runs.iter().any(|run| run.pending);
                });
                // The last run to end says how long it took at the prompt.
                if last {
                    self.took.set(Some(id.clone()));
                }
            }
            typ if is_output(typ) => {
                let collected = state.collected.entry(id.clone()).or_default();
                collected.insert(event.seq, (typ.into(), event.content.clone()));
                let display = matches!(
                    typ,
                    "display_data" | "execute_result" | "update_display_data"
                );
                *state.unshown.entry(id.clone()).or_default() |= display;
            }
            _ => {}
        }
    }

    /// Shows the outputs that came since the last time: each run's built
    /// once, however many came.
    fn show_outputs(&self, wb: &Workbench, session: &str) {
        let unshown = std::mem::take(&mut self.events.borrow_mut().unshown);
        for (id, display) in unshown {
            let outputs = {
                let state = self.events.borrow();
                let Some(collected) = state.collected.get(&id) else {
                    continue;
                };
                let mut builder = sandhill_daemon::outputs::OutputBuilder::new();
                for (typ, value) in collected.values() {
                    builder.push(typ, value);
                }
                builder.finish()
            };
            wb.fetch_pictures(&outputs);
            // A web page from the Console or a script brings the Viewer
            // forward.
            let cell = self.runs.with_untracked(|runs| {
                runs.iter()
                    .find(|run| run.id == id)
                    .map(|run| run.cell.clone())
            });
            if display
                && cell.is_some_and(|c| for_viewer(c.as_ref()))
                && outputs
                    .iter()
                    .any(|o| matches!(notebook::show(o), notebook::Shown::Page(_)))
            {
                crate::panes::viewer::page_shown(wb, session);
            }
            self.runs.update(|runs| {
                if let Some(run) = runs.iter_mut().find(|run| run.id == id) {
                    run.outputs = outputs;
                }
            });
        }
    }
}

pub(crate) fn is_output(typ: &str) -> bool {
    matches!(
        typ,
        "stream"
            | "error"
            | "display_data"
            | "execute_result"
            | "update_display_data"
            | "clear_output"
    )
}

fn question(event: &Event) -> Question {
    Question {
        prompt: event.content["prompt"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        password: event.content["password"].as_bool().unwrap_or(false),
    }
}

#[derive(Clone)]
pub struct Console {
    live: Signal<Vec<SessionInfo>>,
    current: Signal<Option<String>>,
    starting: Signal<Option<String>>,
    /// The session of the project's Guide or explored table, whatever the
    /// Console shows (`guide_kernel`).
    guides: Signal<Option<String>>,
    pub(super) popup: Signal<bool>,
    history_menu: Signal<bool>,
    error: Signal<Option<String>>,
    refreshed: Signal<bool>,
    drafts: Signal<HashMap<String, String>>,
    sessions: Rc<RefCell<HashMap<String, Transcript>>>,
    editor: ComponentRef<Editor>,
    password: ElementRef,
    scroll: ElementRef,
    /// The prompt line's row, measured to place the signature hint.
    prompt_row: ElementRef,
    focused: Signal<bool>,
    /// Counts the input's focus gains, just after the editor has bound its
    /// own keys for one, so the Console's keys are bound after them.
    focuses: Signal<u64>,
    walk: Rc<RefCell<Option<(usize, String)>>>,
    /// Counts Enter presses: only the last one acts on its answer.
    enters: Rc<Cell<u64>>,
    /// The Enter that waits for the kernel itself, no checker having
    /// answered: the running mark stands in the prompt's place meanwhile.
    waiting: Signal<Option<u64>>,
    /// The script run whose plot last unfolded the Console: once per run,
    /// so folding it again while the run goes on keeps it folded.
    unfolded_by: Rc<RefCell<Option<String>>>,
    /// More came for the session shown: its end is to be in view.
    to_end: Rc<Cell<bool>>,
}

impl Console {
    pub(super) fn new() -> Self {
        Self {
            live: signal(Vec::new()),
            current: signal(None),
            starting: signal(None),
            guides: signal(None),
            popup: signal(false),
            history_menu: signal(false),
            error: signal(None),
            refreshed: signal(false),
            drafts: signal(HashMap::new()),
            sessions: Rc::default(),
            editor: component_ref(),
            password: element_ref(),
            scroll: element_ref(),
            prompt_row: element_ref(),
            focused: signal(false),
            focuses: signal(0),
            walk: Rc::default(),
            enters: Rc::default(),
            waiting: signal(None),
            unfolded_by: Rc::default(),
            to_end: Rc::default(),
        }
    }

    /// The session the Console shows.
    pub fn shown_session(&self) -> Option<String> {
        self.current.get_untracked()
    }

    /// The outputs of the shown session's runs that go to the Viewer (the
    /// Console's own and scripts', not a notebook cell's), oldest first
    /// (tracked).
    pub fn viewer_outputs(&self) -> Vec<Value> {
        let _ = self.live.get();
        let Some(id) = self.current.get() else {
            return Vec::new();
        };
        let Some(transcript) = self.sessions.borrow().get(&id).cloned() else {
            return Vec::new();
        };
        transcript.runs.with(|runs| {
            runs.iter()
                .filter(|run| for_viewer(run.cell.as_ref()))
                .flat_map(|run| run.outputs.iter().cloned())
                .collect()
        })
    }

    pub(super) fn reset(&self, wb: &Workbench) {
        let sessions = std::mem::take(&mut *self.sessions.borrow_mut());
        if let Some(daemon) = wb.daemon() {
            for session in sessions.into_keys() {
                let done = daemon.call_in_order::<Value>(Call::Unsubscribe { session });
                in_window(wb.bottom.owner, async move {
                    let _ = done.await;
                });
            }
        }
        self.live.set(Vec::new());
        self.current.set(None);
        self.starting.set(None);
        self.guides.set(None);
        self.drafts.set(HashMap::new());
        self.popup.set(false);
        self.history_menu.set(false);
        self.refreshed.set(false);
        self.error.set(None);
        self.walk.borrow_mut().take();
    }

    /// An active document with a kernel brings that kernel to the Console.
    /// The Console's session and its language (tracked): the session the
    /// Packages pane lists for, as today's `variables_session`.
    pub fn current_session(&self) -> Option<(String, String)> {
        let id = self.current.get()?;
        self.live.with(|live| {
            live.iter()
                .find(|s| s.id == id)
                .map(|s| (s.id.clone(), s.language.clone()))
        })
    }

    /// The Console's session and its language, untracked: for actions.
    pub fn current_session_untracked(&self) -> Option<(String, String)> {
        untracked(|| self.current_session())
    }

    pub fn follow_document(&self, wb: &Workbench, session: String) {
        if self.current.get_untracked().as_ref() != Some(&session) {
            self.select(wb, session);
        }
        self.refresh_sessions(wb);
    }

    pub(super) fn refresh_sessions(&self, wb: &Workbench) {
        if !wb.trusted() {
            return;
        }
        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
            return;
        };
        let (wb, console, epoch) = (wb.clone(), self.clone(), wb.bottom.epoch());
        let listed = daemon.call::<Vec<SessionInfo>>(Call::ListSessions);
        in_window(wb.bottom.owner, async move {
            let result = listed.await;
            if wb.bottom.epoch() != epoch {
                return;
            }
            match result {
                Ok(list) => {
                    let matching: Vec<_> = list
                        .into_iter()
                        .filter(|s| {
                            s.status == SessionStatus::Running
                                && s.project.as_ref() == Some(&project)
                        })
                        .collect();
                    console.live.set(matching.clone());
                    if !console.refreshed.get_untracked()
                        && console.starting.get_untracked().is_none()
                        && console.current.get_untracked().is_none()
                        && let Some(id) = matching.last().map(|s| s.id.clone())
                    {
                        console.select(&wb, id);
                    }
                    console.refreshed.set(true);
                }
                Err(err) => console
                    .error
                    .set(Some(format!("Could not list the kernels: {err:#}"))),
            }
        });
    }

    /// The project's running sessions the Console last listed, each with
    /// what has run in it since.
    pub fn live_sessions(&self) -> Vec<SessionInfo> {
        let mut live = self.live.get_untracked();
        for info in &mut live {
            info.used |= self.sessions.borrow().get(&info.id).is_some_and(|t| {
                t.runs
                    .with_untracked(|runs| runs.iter().any(|run| !run.guides()))
            });
        }
        live
    }

    /// The running session of the project's Guide or explored table and its
    /// language (tracked).
    pub fn guide_session(&self) -> Option<(String, String)> {
        let id = self.guides.get()?;
        self.live.with(|live| {
            live.iter()
                .find(|s| s.id == id)
                .map(|s| (id, s.language.clone()))
        })
    }

    /// The R or Python that the project's Guide or explored table runs in:
    /// its own, never one that a notebook, a script or the Console started
    /// (Juanjose, 2026-12-23, Q1802 B). The background program gives the
    /// one it has for them, or starts one.
    pub fn guide_kernel(&self, wb: &Workbench, kernel: String) {
        if !require_trust(wb, "start a kernel") {
            return;
        }
        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
            return;
        };
        self.popup.set(false);
        // The Console says so, unless it is starting one itself.
        let says = self.starting.get_untracked().is_none();
        if says {
            self.starting.set(Some(kernel.clone()));
        }
        let own = daemon.call::<SessionInfo>(Call::GuideSession { project, kernel });
        let (wb, console, epoch) = (wb.clone(), self.clone(), wb.bottom.epoch());
        in_window(wb.bottom.owner, async move {
            let own = own.await;
            if wb.bottom.epoch() != epoch {
                return;
            }
            if says {
                console.starting.set(None);
            }
            let (session, failed) = match own {
                Ok(info) => {
                    let session = info.id.clone();
                    console.live.update(|live| {
                        live.retain(|s| s.id != session);
                        live.push(info);
                    });
                    console.guides.set(Some(session.clone()));
                    console.refreshed.set(true);
                    // The Console turns to it, unless it shows the kernel of
                    // the document in front.
                    let shown = console.current.get_untracked();
                    let documents = matches!(
                        wb.session.get_untracked(),
                        crate::workbench::Session::Ready(id) if Some(&id) == shown.as_ref()
                    );
                    if documents {
                        console.follow(&wb, session);
                    } else {
                        console.select(&wb, session);
                    }
                    (untracked(|| console.guide_session()), None)
                }
                Err(err) => (None, Some(crate::quick::plain_error(&err))),
            };
            wb.quick_session_changed(session, failed);
        });
    }

    /// Starts `kernel` from the Console: for the Guide or an explored table
    /// when its own has stopped and this is what it runs in.
    fn start_chosen(&self, wb: &Workbench, kernel: String) {
        if untracked(|| self.guide_session()).is_none() && wb.quick_runs_in(&kernel) {
            self.guide_kernel(wb, kernel);
        } else {
            self.start(wb, kernel);
        }
    }

    pub fn start(&self, wb: &Workbench, kernel: String) {
        if !require_trust(wb, "start a kernel") || self.starting.get_untracked().is_some() {
            return;
        }
        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
            return;
        };
        self.popup.set(false);
        self.error.set(None);
        self.starting.set(Some(kernel.clone()));
        let started = daemon.call::<SessionInfo>(Call::StartSession {
            kernel,
            cwd: Some(project.clone()),
            project: Some(project),
        });
        let (wb, console, epoch) = (wb.clone(), self.clone(), wb.bottom.epoch());
        in_window(wb.bottom.owner, async move {
            let result = started.await;
            if wb.bottom.epoch() != epoch {
                return;
            }
            console.starting.set(None);
            match result {
                Ok(info) => {
                    let session = info.id.clone();
                    let info_kernel = info.kernel.clone();
                    console.live.update(|live| {
                        if live.iter().all(|s| s.id != session) {
                            live.push(info);
                        }
                    });
                    wb.remember_console_kernel(&info_kernel);
                    console.select(&wb, session);
                    request_animation_frame(move |_| {
                        if let Some(api) = console.editor.api::<EditorApi>() {
                            api.focus();
                        }
                    });
                }
                Err(err) => console
                    .error
                    .set(Some(format!("Could not start the kernel: {err:#}"))),
            }
        });
    }

    /// What stood at the prompt of a kernel that has ended moves to the next
    /// one's, if that has nothing yet: nothing shows the old one's again.
    fn move_draft(&self, session: &str) {
        let ended = self.current.get_untracked();
        let ended = ended.filter(|id| id != session && self.session_info(id).is_none());
        let moves = |drafts: &HashMap<String, String>| {
            !drafts.contains_key(session)
                && ended.as_ref().is_some_and(|id| drafts.contains_key(id))
        };
        if self.drafts.with_untracked(moves) {
            self.drafts.update(|drafts| {
                if let Some(code) = ended.as_ref().and_then(|id| drafts.remove(id)) {
                    drafts.insert(session.to_owned(), code);
                }
            });
        }
    }

    fn select(&self, wb: &Workbench, session: String) {
        self.move_draft(&session);
        if let Some(info) = self.session_info(&session) {
            wb.remember_console_kernel(&info.kernel);
        }
        self.popup.set(false);
        self.history_menu.set(false);
        self.error.set(None);
        self.walk.borrow_mut().take();
        let followed = self.sessions.borrow().contains_key(&session);
        // Its transcript comes first: what draws `current` looks it up there,
        // once.
        self.follow(wb, session.clone());
        let known = self.sessions.borrow().contains_key(&session);
        if known {
            self.current.set(Some(session));
        }
        if followed {
            self.scroll_to_end();
        }
    }

    /// Reads what ran in `session`, and hears what does from now on.
    fn follow(&self, wb: &Workbench, session: String) {
        if self.sessions.borrow().contains_key(&session) {
            return;
        }
        let Some(daemon) = wb.daemon() else { return };
        let transcript = wb.bottom.owner.run(Transcript::new);
        self.sessions
            .borrow_mut()
            .insert(session.clone(), transcript.clone());
        let (wb, console, epoch) = (wb.clone(), self.clone(), wb.bottom.epoch());
        let snapshot = daemon.call::<SessionRuns>(Call::SessionRuns {
            session: session.clone(),
            limit: Some(RUNS as u32),
        });
        in_window(wb.bottom.owner, async move {
            let snapshot = snapshot.await;
            if wb.bottom.epoch() != epoch {
                return;
            }
            let since = match snapshot {
                Ok(snapshot) => {
                    let since = snapshot.seq;
                    let runs: Vec<_> = snapshot.runs.into_iter().map(Run::from).collect();
                    let has_pending = runs.iter().any(|run| run.pending);
                    if has_pending {
                        read_pending_prefix(&daemon, &transcript, &session, since, &runs).await;
                    }
                    if wb.bottom.epoch() != epoch {
                        return;
                    }
                    for run in &runs {
                        wb.fetch_pictures(&run.outputs);
                    }
                    transcript.runs.set(runs);
                    since
                }
                Err(err) => {
                    console
                        .error
                        .set(Some(format!("Could not read the kernel history: {err:#}")));
                    0
                }
            };
            let buffered = {
                let mut events = transcript.events.borrow_mut();
                events.loading = false;
                std::mem::take(&mut events.waiting)
            };
            for (_, event) in buffered.range((since + 1)..) {
                transcript.event(&wb, event);
            }
            transcript.show_outputs(&wb, &session);
            let subscription = daemon.call_in_order::<Subscribed>(Call::Subscribe {
                session: session.clone(),
                since_seq: Some(since),
            });
            if let Err(err) = subscription.await
                && wb.bottom.epoch() == epoch
            {
                console
                    .error
                    .set(Some(format!("Could not follow the kernel: {err:#}")));
                console.sessions.borrow_mut().remove(&session);
            }
            if wb.bottom.epoch() == epoch {
                console.scroll_to_end();
            }
        });
    }

    pub(super) fn event(&self, wb: &Workbench, event: &Event) {
        let transcript = self.sessions.borrow().get(&event.session).cloned();
        let Some(transcript) = transcript else { return };
        let active = self.current.get_untracked().as_ref() == Some(&event.session);
        if event.msg_type == EVENT_SESSION_ENDED {
            transcript.question.set(None);
            self.live
                .update(|rows| rows.retain(|s| s.id != event.session));
            // The run that found it gone may be refused before this comes: its
            // line says more.
            let said = |error: &Option<String>| error.as_deref().is_some_and(is_not_run);
            if active && !self.error.with_untracked(said) {
                self.error.set(Some("The kernel stopped.".into()));
            }
            return;
        }
        transcript.event(wb, event);
        if active && (is_output(&event.msg_type) || event.msg_type == EVENT_RUN_STARTED) {
            self.to_end.set(true);
        }
        // A script's plot unfolds a folded Console, so the plot shows
        // (Juanjose, 2026-12-07, question 824); notebooks' runs leave it.
        if active
            && matches!(event.msg_type.as_str(), "display_data" | "execute_result")
            && crate::plot_window::contains_image(&event.content["data"])
            && let Some(run) = &event.run
            && transcript.ran_a_script(run)
            && self.unfolded_by.borrow().as_ref() != Some(run)
        {
            *self.unfolded_by.borrow_mut() = Some(run.clone());
            if untracked(|| wb.layout.console_folded()) {
                wb.layout.reveal(crate::layout::Panel::Console);
            }
        }
        // The answer is typed after the kernel's prompt, in the prompt's
        // line, hidden for a password.
        if active && event.msg_type == EVENT_INPUT_REQUEST {
            let answer = self.password;
            wb.bottom.choose(wb, super::Tab::Console);
            self.scroll_to_end();
            request_animation_frame(move |_| answer.focus());
        }
    }

    /// Shows the outputs that came since the last time, and the end of the
    /// transcript if it grew.
    pub(crate) fn show_outputs(&self, wb: &Workbench) {
        let grown: Vec<(String, Transcript)> = (self.sessions.borrow().iter())
            .filter(|(_, transcript)| !transcript.events.borrow().unshown.is_empty())
            .map(|(session, transcript)| (session.clone(), transcript.clone()))
            .collect();
        for (session, transcript) in grown {
            transcript.show_outputs(wb, &session);
        }
        if self.to_end.take() {
            self.scroll_to_end();
        }
    }

    fn active(&self) -> Option<Transcript> {
        let id = self.current.get()?;
        self.sessions.borrow().get(&id).cloned()
    }

    pub fn kernel(&self) -> Option<(String, String)> {
        let id = self.current.get()?;
        self.live.with(|live| {
            live.iter()
                .find(|s| s.id == id)
                .map(|s| (id, s.language.clone()))
        })
    }

    /// A live session's details, by its id.
    pub fn session_info(&self, id: &str) -> Option<SessionInfo> {
        self.live
            .with_untracked(|live| live.iter().find(|s| s.id == id).cloned())
    }

    pub fn language_of(&self, id: &str) -> Option<String> {
        self.live
            .with_untracked(|live| live.iter().find(|s| s.id == id).map(|s| s.language.clone()))
    }

    fn active_id(&self) -> Option<String> {
        let id = self.current.get_untracked()?;
        self.live
            .with_untracked(|live| live.iter().any(|s| s.id == id))
            .then_some(id)
    }

    fn draft(&self) -> String {
        let id = self.current.get().unwrap_or_default();
        self.drafts
            .with(|drafts| drafts.get(&id).cloned().unwrap_or_default())
    }

    fn write_draft(&self, code: String) {
        let id = self.current.get_untracked().unwrap_or_default();
        self.drafts.update(|drafts| {
            if code.is_empty() {
                drafts.remove(&id);
            } else {
                drafts.insert(id, code);
            }
        });
    }

    /// Code that `session` was given at its prompt but didn't run: there
    /// again, before whatever else is refused after it.
    fn put_back(&self, session: String, code: &str) {
        let mut draft = (self.drafts)
            .with_untracked(|drafts| drafts.get(&session).cloned())
            .unwrap_or_default();
        if !draft.is_empty() {
            draft.push('\n');
        }
        draft.push_str(code);
        if self.current.get_untracked().as_ref() == Some(&session) {
            // With the caret at its end, as it was.
            self.set_input(draft);
        } else {
            self.drafts.update(|drafts| {
                drafts.insert(session, draft);
            });
        }
    }

    fn scroll_to_end(&self) {
        let scroll = self.scroll;
        request_animation_frame(move |_| scroll.scroll_to_end(false));
    }

    /// The signature hint of the prompt stands over the caret's line,
    /// measured afresh: the editor's own idea of where it is in the window
    /// lags when the transcript around it scrolls, as it does to show a
    /// line Return added (2026-12-03).
    fn place_hint(&self, wb: &Workbench) {
        let hint = wb.language.signature.clone();
        if !hint.is_consoles() {
            return;
        }
        let Some(api) = self.editor.api::<EditorApi>() else {
            return;
        };
        let (Some(caret), Some(line)) = (
            api.caret_bounds().map(|b| b.page_bounds),
            api.selections().first().map(|s| s.head.line),
        ) else {
            return;
        };
        let row = self.prompt_row;
        in_window(wb.bottom.owner, async move {
            let Some(at) = row.measure().await else {
                return;
            };
            let top = at.page.y + px(line as f32 * look::code_line());
            hint.move_to(Bounds::new(
                point(caret.origin.x, top),
                size(caret.size.width, px(look::code_line())),
            ));
        });
    }

    /// Code run from the minimized Console's prompt line opens the pane, so
    /// its output and errors show (the line has no room for them); runs
    /// from scripts and notebooks leave the Console as it is.
    fn show_output(&self, wb: &Workbench) {
        if untracked(|| wb.layout.console_folded()) {
            wb.layout.reveal(crate::layout::Panel::Console);
        }
    }

    /// Submits typed code or the response to a kernel's outstanding question.
    pub fn submit(&self, wb: &Workbench, value: String) {
        if !require_trust(wb, "run R or Python") {
            return;
        }
        let (Some(daemon), Some(session)) = (wb.daemon(), self.active_id()) else {
            self.error
                .set(Some("Choose a kernel to run code in the Console.".into()));
            self.show_output(wb);
            return;
        };
        let asking = self
            .active()
            .and_then(|t| t.question.get_untracked())
            .is_some();
        if !asking && value.trim().is_empty() {
            return;
        }
        if !asking
            && let Some(language) = self.language_of(&session)
            && let Some(request) = crate::panes::side::help::console_help(&value, &language)
        {
            self.write_draft(String::new());
            self.close_popups(wb);
            wb.side.help.ask(wb, request);
            return;
        }
        self.error.set(None);
        self.history_menu.set(false);
        self.walk.borrow_mut().take();
        self.write_draft(String::new());
        self.show_output(wb);
        // The emptied input has no call left for a signature hint, nor a
        // word for the completion list.
        self.close_popups(wb);
        let console = self.clone();
        let sent = (session.clone(), value.clone());
        let state = wb.bottom.clone();
        let epoch = state.epoch();
        in_window(state.owner, async move {
            let result = if asking {
                daemon
                    .call_in_order::<Value>(Call::Input { session, value })
                    .await
                    .map(|_| ())
            } else {
                daemon
                    .call_in_order::<RunStarted>(Call::Execute {
                        session,
                        code: value,
                        cell: None,
                        quiet: false,
                        by: None,
                        quarto_text: None,
                        chunk_lines: None,
                    })
                    .await
                    .map(|_| ())
            };
            if let Err(err) = result
                && state.epoch() == epoch
            {
                let not_run = crate::quick::not_run(&err);
                if not_run.is_some() {
                    console.put_back(sent.0, &sent.1);
                }
                let why = not_run.unwrap_or_else(|| format!("{err:#}"));
                console.error.set(Some(why));
            }
        });
    }

    /// Typing that landed in old output goes to the prompt, or to the
    /// answer the kernel waits for, focused there, and the prompt comes
    /// back into view (Juanjose, 2026-12-03: keys go to the prompt after
    /// scrolling up, as in RStudio). Copying and the keys that move or
    /// extend a selection stay with the old output.
    fn type_at_prompt(&self, text: &str) {
        let asking = untracked(|| {
            self.active()
                .is_some_and(|t| t.question.with(Option::is_some))
        });
        if asking {
            self.password.focus();
            self.password.insert_text(text);
        } else if let Some(api) = self.editor.api::<EditorApi>() {
            api.focus();
            api.insert(text.to_owned());
        }
        self.scroll_to_end();
    }

    /// The check aid's `console-scroll`: the transcript at `y` points from
    /// its top.
    pub(super) fn check_scroll(&self, y: f32) {
        let over = untracked(head_over);
        self.scroll.scroll_to(point(px(0.0), px(y - over)), false);
    }

    /// The check aid's `console-draft`: the draft, and whether the prompt
    /// has the keyboard.
    pub(super) fn check_draft(&self) -> String {
        format!(
            "draft: {:?} focused: {}",
            untracked(|| self.draft()),
            self.focused.get_untracked()
        )
    }

    /// Whether the shown session is running code (tracked): the working
    /// spinner stands in the prompt's place.
    fn busy(&self) -> bool {
        self.running().busy()
    }

    /// What the shown session runs (tracked): for the prompt's spinner and
    /// time, and the Console tab's while the Terminal or Jobs is in front
    /// (Juanjose, 2026-12-07, Q926).
    pub fn running(&self) -> Running {
        self.active()
            .map_or(Running::Idle, |t| t.runs.with(|runs| Running::of(runs)))
    }

    /// The prompt's right end once code ended: the last run's "took 1m
    /// 56s" or "failed after 12s" (`failed`), until something is typed
    /// (tracked).
    fn took(&self) -> Option<(String, bool)> {
        let t = self.active()?;
        let id = t.took.get()?;
        t.runs.with(|runs| {
            runs.iter()
                .find(|run| run.id == id)
                .and_then(Run::end_words)
        })
    }

    /// Something typed at the prompt: the last run's time there goes.
    fn typed(&self) {
        if let Some(t) = self.active() {
            t.took.set(None);
        }
    }

    /// Enter at the prompt (Juanjose, 2026-12-03): finished code runs;
    /// code the kernel finds unfinished gets a new line, marked `+` (`...`
    /// in Python), as R's console does. While the kernel is busy, the
    /// session's own R or Python, started apart and running nothing, says
    /// (Juanjose, 2026-12-17, Q1458 B): unfinished code never runs because
    /// R was busy, and finished code typed while code runs is queued.
    pub(super) fn enter(&self, wb: &Workbench) {
        let Some(api) = self.editor.api::<EditorApi>() else {
            return;
        };
        // A template's blanks (2026-12-04): the open list takes Return;
        // a blank nobody typed into is selected and nothing runs.
        if api.snippet_walk().is_some() {
            if api.completion_open() {
                api.accept_completion();
                return;
            }
            if crate::editor::language::blanks::select_untouched(&api) {
                return;
            }
        }
        let code = api.value();
        let session = self.active_id().filter(|_| !code.trim().is_empty());
        let kernel = untracked(|| self.active());
        // Code runs: the kernel can't answer before it ends, so the checker
        // does at once.
        let running = untracked(|| self.busy());
        let mut asked = Box::pin(ask_complete(
            wb.daemon(),
            session.clone(),
            code.clone(),
            kernel,
            running,
        ));
        let turn = self.enters.get() + 1;
        self.enters.set(turn);
        let waker = std::task::Waker::noop();
        let mut now = std::task::Context::from_waker(waker);
        if let std::task::Poll::Ready(finished) = asked.as_mut().poll(&mut now) {
            self.after_enter(wb, code, finished);
            return;
        }
        let (wb, console) = (wb.clone(), self.clone());
        in_window(wb.bottom.owner, async move {
            let mut finished = asked.await;
            if finished == Finished::Wait
                && let (Some(daemon), Some(session)) = (wb.daemon(), session)
            {
                finished = console.wait_for_kernel(daemon, session, &code, turn).await;
            }
            // Enter again, or typed on, while the kernel was asked: the
            // later Enter acts, and this answer was for other code.
            if console.current_enter(turn, &code) {
                console.after_enter(&wb, code, finished);
            }
        });
    }

    /// Whether Enter `turn`, with `code`, still counts: no later Enter, and
    /// nothing typed since.
    fn current_enter(&self, turn: u64, code: &str) -> bool {
        self.enters.get() == turn && untracked(|| self.draft()) == code
    }

    /// No checker could answer while the kernel was busy (none found for
    /// its R or Python, or it failed): Enter waits for the kernel itself as
    /// long as that is busy, the running mark in the prompt's place; once
    /// code runs, the draft is queued, as before (Juanjose, 2026-12-17,
    /// Q1458 B, by its option A).
    async fn wait_for_kernel(
        &self,
        daemon: Rc<crate::daemon::Daemon>,
        session: String,
        code: &str,
        turn: u64,
    ) -> Finished {
        self.waiting.set(Some(turn));
        let finished = loop {
            if !self.current_enter(turn, code) || untracked(|| self.busy()) {
                break Finished::Yes;
            }
            timer(SETTLE_STEP).await;
            let reply = daemon
                .call::<IsCompleteReply>(Call::IsComplete {
                    session: session.clone(),
                    code: code.to_owned(),
                    checked: true,
                })
                .await;
            match reply {
                Ok(IsCompleteReply::Busy) => continue,
                reply => break reply.map_or(Finished::Yes, finished),
            }
        };
        if self.waiting.get_untracked() == Some(turn) {
            self.waiting.set(None);
        }
        finished
    }

    fn after_enter(&self, wb: &Workbench, code: String, finished: Finished) {
        match finished {
            Finished::No { indent } => {
                let Some(api) = self.editor.api::<EditorApi>() else {
                    return;
                };
                let end = editor_position(&code, code.chars().count());
                api.set_selections(vec![EditorSelection::new(end, end)]);
                match indent {
                    Some(indent) => api.insert(format!("\n{indent}")),
                    None => api.run(EditorCommand::Newline),
                }
            }
            // Never `Wait` here: Enter waited for the kernel first.
            Finished::Yes | Finished::Wait => self.submit(wb, code),
        }
    }

    pub(super) fn stop(&self, wb: &Workbench, restart: bool) {
        let (Some(daemon), Some(session)) = (wb.daemon(), self.active_id()) else {
            return;
        };
        // What the hint and the list describe is the kernel's.
        self.close_popups(wb);
        let kernel = self.session_info(&session).map(|s| s.kernel);
        let done = daemon.call_in_order::<Value>(Call::Shutdown {
            session: session.clone(),
        });
        let (wb, console, epoch) = (wb.clone(), self.clone(), wb.bottom.epoch());
        in_window(wb.bottom.owner, async move {
            let stopped = done.await;
            if wb.bottom.epoch() != epoch {
                return;
            }
            if let Err(err) = stopped {
                console
                    .error
                    .set(Some(format!("Could not shut down the kernel: {err:#}")));
                return;
            }
            console.live.update(|rows| rows.retain(|s| s.id != session));
            if restart && let Some(kernel) = kernel {
                console.start_chosen(&wb, kernel);
            }
        });
    }

    fn history(&self) -> Vec<String> {
        let Some(t) = self.active() else {
            return Vec::new();
        };
        let mut history: Vec<_> = t.runs.with(|runs| {
            runs.iter()
                .rev()
                .filter(|r| r.cell.is_none() && r.by.is_none())
                .map(|r| r.code.clone())
                .collect()
        });
        history.dedup();
        history
    }

    pub fn recall(&self, older: bool) {
        let codes = self.history();
        let current = self.draft();
        let mut walk = self.walk.borrow_mut();
        let next = match (older, &*walk) {
            (true, None) if !codes.is_empty() => Some((0, current.clone())),
            (true, Some((i, draft))) => {
                Some(((i + 1).min(codes.len().saturating_sub(1)), draft.clone()))
            }
            (false, Some((i, draft))) if *i > 0 => Some((i - 1, draft.clone())),
            _ => None,
        };
        let wanted = next
            .as_ref()
            .and_then(|(i, _)| codes.get(*i).cloned())
            .or_else(|| walk.as_ref().map(|(_, draft)| draft.clone()));
        *walk = next;
        drop(walk);
        if let Some(code) = wanted {
            self.set_input(code);
        }
    }

    /// The signature hint and the completion list close: what they
    /// describe went (a kernel stopped, restarted or swapped, the Console
    /// cleared).
    fn close_popups(&self, wb: &Workbench) {
        wb.language.signature.hide();
        if let Some(api) = self.editor.api::<EditorApi>() {
            api.hide_completions();
        }
    }

    fn set_input(&self, code: String) {
        self.write_draft(code.clone());
        if let Some(api) = self.editor.api::<EditorApi>() {
            api.hide_completions();
            let position = editor_position(&code, code.chars().count());
            api.set_value(code);
            api.set_selections(vec![EditorSelection::new(position, position)]);
        }
    }
}

async fn read_pending_prefix(
    daemon: &crate::daemon::Daemon,
    transcript: &Transcript,
    session: &str,
    since: i64,
    runs: &[Run],
) {
    let pending: Vec<_> = runs
        .iter()
        .filter(|run| run.pending)
        .map(|run| &run.id)
        .collect();
    let mut from = 0;
    while from < since {
        let Ok(page) = daemon
            .call::<HistoryPage>(Call::History {
                session: session.into(),
                since_seq: from,
                limit: Some(1000),
            })
            .await
        else {
            break;
        };
        if page.next_seq <= from {
            break;
        }
        for event in page
            .events
            .into_iter()
            .take_while(|event| event.seq <= since)
        {
            let Some(id) = event.run.as_ref().filter(|id| pending.contains(id)) else {
                continue;
            };
            match event.msg_type.as_str() {
                EVENT_INPUT_REQUEST => {
                    transcript.question.set(Some(question(&event)));
                }
                EVENT_INPUT_REPLY => {
                    transcript.question.set(None);
                }
                typ if is_output(typ) => {
                    transcript
                        .events
                        .borrow_mut()
                        .collected
                        .entry(id.clone())
                        .or_default()
                        .insert(event.seq, (event.msg_type, event.content));
                }
                _ => {}
            }
        }
        from = page.next_seq;
    }
}

/// Whether the kernel of `session` finds `code` finished: Jupyter's
/// is-complete request, through the daemon, which answers "unknown" when
/// the kernel is busy or takes longer than a second. With no session or
/// daemon to ask, or no answer, it is finished and Enter runs it.
///
/// Right after a run the kernel is busy a moment longer with the app's own
/// work (the Variables list's read): the question waits for that, and is
/// asked again after an "unknown" while it lasts, up to [`SETTLE`] after
/// Enter. Then, the kernel still busy, it is asked `checked`: the
/// session's own R or Python, started apart and running nothing, answers
/// (Juanjose, 2026-12-17, Q1458 B), and "busy" when none can. While code
/// runs (`running`) it is asked `checked` at once. Unfinished code would
/// otherwise run, and R would show an error.
async fn ask_complete(
    daemon: Option<Rc<crate::daemon::Daemon>>,
    session: Option<String>,
    code: String,
    kernel: Option<Transcript>,
    running: bool,
) -> Finished {
    let (Some(daemon), Some(session)) = (daemon, session) else {
        return Finished::Yes;
    };
    let ask = |checked| {
        daemon.call::<IsCompleteReply>(Call::IsComplete {
            session: session.clone(),
            code: code.clone(),
            checked,
        })
    };
    if running {
        return ask(true).await.map_or(Finished::Yes, finished);
    }
    let until = Instant::now() + SETTLE;
    let settling = || kernel.as_ref().is_some_and(Transcript::settling) && Instant::now() < until;
    let mut again = true;
    loop {
        while settling() {
            timer(SETTLE_STEP).await;
        }
        let reply = ask(false).await;
        if matches!(reply, Ok(IsCompleteReply::Unknown)) {
            // A read that began just as the question went may not have
            // been seen yet: one more try.
            if Instant::now() < until && (std::mem::take(&mut again) || settling()) {
                timer(SETTLE_STEP).await;
                continue;
            }
            return ask(true).await.map_or(Finished::Yes, finished);
        }
        return reply.map_or(Finished::Yes, finished);
    }
}

/// What Enter does with the draft, by the kernel's answer to Jupyter's
/// is-complete request.
#[derive(Clone, Debug, PartialEq)]
enum Finished {
    /// It runs.
    Yes,
    /// A new line, with the kernel's indent when it gave one.
    No { indent: Option<String> },
    /// The kernel is busy and nothing else could say: Enter waits for it
    /// (`Console::wait_for_kernel`).
    Wait,
}

/// The kernel's answer: only "incomplete" adds a line; "complete",
/// "invalid" (the kernel shows the error) and "unknown" run, and "busy"
/// waits. The kernel's indent is used when it is spaces or tabs: Ark gives
/// R's `+` there, which would have been typed into the code.
fn finished(reply: IsCompleteReply) -> Finished {
    match reply {
        IsCompleteReply::Incomplete { indent } => Finished::No {
            indent: indent.filter(|i| !i.is_empty() && i.chars().all(|c| c == ' ' || c == '\t')),
        },
        IsCompleteReply::Complete | IsCompleteReply::Invalid | IsCompleteReply::Unknown => {
            Finished::Yes
        }
        IsCompleteReply::Busy => Finished::Wait,
    }
}

fn editor_position(code: &str, offset: usize) -> EditorPosition {
    let (mut line, mut column) = (0, 0);
    for c in code.chars().take(offset) {
        if c == '\n' {
            line += 1;
            column = 0;
        } else {
            column += c.len_utf16() as u32;
        }
    }
    EditorPosition::new(line, column)
}

/// The kernel an empty Variables pane or Console offers to start (Juanjose,
/// 2026-11-26, question 4 of `docs/design/look-refresh-plan.md`): the
/// project's own for the open document's language, else the project's R,
/// else its Python, else the kernel the Console used last in this project;
/// only an installed kernel. `None`: only Choose Kernel… is offered.
pub fn offered_kernel(
    open_language: Option<&str>,
    project_r: Option<&str>,
    project_python: Option<&str>,
    last: Option<&str>,
    installed: &[sandhill_proto::KernelspecInfo],
) -> Option<sandhill_proto::KernelspecInfo> {
    let of_language = match open_language.map(str::to_ascii_lowercase).as_deref() {
        Some("r") => project_r,
        Some("python") => project_python,
        _ => None,
    };
    [of_language, project_r, project_python, last]
        .into_iter()
        .flatten()
        .find_map(|name| installed.iter().find(|k| k.name == name).cloned())
}

/// The next step in an empty Variables pane or Console: Start and the
/// offered kernel's name (when there is one), and Choose Kernel…, which
/// opens the Console's picker.
pub fn kernel_offer(wb: &Workbench) -> Vec<AnyElement> {
    let start = wb.clone();
    // Project settings and installed kernels can arrive after the pane opens.
    let start = dynamic(move || {
        let open_language = start
            .notebook
            .with(|n| n.as_ref().and_then(|n| n.language.clone()));
        let kernel = start.kernels.with(|installed| {
            offered_kernel(
                open_language.as_deref(),
                start.project_kernel(Some("r")).as_deref(),
                start.project_kernel(Some("python")).as_deref(),
                start.console_kernel().as_deref(),
                installed,
            )
        })?;
        let lead = crate::panes::kernels::language_icon(&kernel.language.to_ascii_lowercase())
            .map(|l| crate::icons::picture(l, look::icon).into_element());
        let wb = start.clone();
        let name = kernel.name;
        Some(
            crate::window::button_with(lead, &format!("Start {}", kernel.display_name), false)
                .test_id("start-offered-kernel")
                .on_press(move || {
                    wb.bottom.choose(&wb, super::Tab::Console);
                    wb.layout.reveal_middle();
                    wb.bottom.console.start_chosen(&wb, name.clone());
                }),
        )
    });
    let wb = wb.clone();
    vec![
        start,
        crate::window::button("Choose Kernel…", false)
            .test_id("choose-kernel")
            .on_press(move || {
                wb.layout.reveal_middle();
                wb.layout.show_console.set(true);
                wb.bottom.choose(&wb, super::Tab::Console);
                wb.bottom.console.popup.set(true);
            })
            .into_element(),
    ]
}

/// Where the Console's input sits for completion, as today's app had it
/// (`providers.rs`, `console: true`): a one-cell document of its own
/// (`.sandhill/console`). With Ark, Ark's language server answers, seeing
/// the live session (Ark answers the kernel's own completion request with
/// nothing, which left the list empty); other kernels (Python, IRkernel)
/// answer themselves.
fn completion_source(wb: &Workbench) -> Option<crate::editor::language::Source> {
    let console = &wb.bottom.console;
    let project = wb.project_path()?;
    let id = console.active_id()?;
    let info = console.session_info(&id)?;
    let language = crate::editor::language::code_language(&info.language)?.to_string();
    let text = console
        .editor
        .api::<EditorApi>()
        .map(|api| api.value())
        .unwrap_or_else(|| untracked(|| console.draft()));
    let (lsp_session, kernel_session) = console_sessions(&info.kernel, &language, id);
    Some(crate::editor::language::Source {
        path: format!("{project}/.sandhill/console"),
        project,
        language,
        script: false,
        cells: vec![(0, text)],
        cell: 0,
        start: None,
        lsp_session,
        kernel_session,
        revision: 0,
    })
}

/// Who answers the Console's completion for kernel `kernel` (its spec's
/// name) in `language`: Ark's language server for Ark, else the kernel.
fn console_sessions(
    kernel: &str,
    language: &str,
    session: String,
) -> (Option<String>, Option<String>) {
    if language == "r" && kernel.to_ascii_lowercase().contains("ark") {
        (Some(session), None)
    } else {
        (None, Some(session))
    }
}

pub(super) fn tools(wb: &Workbench) -> View {
    let p = look::palette();
    let console = wb.bottom.console.clone();
    let picker = console.clone();
    let selection = console.clone();
    let kernels = wb.kernels;
    let file = wb.open_file;
    let document = wb.session;
    let project = wb.project;
    let wb = wb.clone();
    let buttons_shown = {
        let c = console.clone();
        computed(move || {
            let active = c.current.get();
            c.live
                .with(|live| live.iter().any(|s| Some(&s.id) == active.as_ref()))
        })
    };
    // Short of room, these give way before the tabs: the kernel picker's
    // name shortens, down to its dot and chevron, then the tabs scroll
    // sideways. As wide as its contents and never narrower than the six
    // buttons and that dot and chevron, so nothing is drawn over the tabs
    // (it was a box of no width whose contents spilled left over them in a
    // narrow window; the title bar thread's picture at 720 points).
    view()
        .flex_grow(1.0)
        .flex_shrink(1000.0)
        .min_w(move || {
            let picker = if project.with(Option::is_some) {
                picker_least()
            } else {
                0.0
            };
            let buttons = if buttons_shown.get() {
                6.0 * look::tab_track()
            } else {
                0.0
            };
            px(picker + buttons)
        })
        .flex_row()
        .items_center()
        .justify_end()
        .child(when(
            move || project.with(Option::is_some),
            move || {
                let popup = picker.popup;
                let active = picker.current;
                let live = picker.live;
                let starting = picker.starting;
                // The bound file, if any, and the kernel's name.
                let label = computed(move || -> (Option<String>, String) {
                    if let Some(starting) = starting.get() {
                        let name = kernels
                            .with(|k| {
                                k.iter()
                                    .find(|k| k.name == starting)
                                    .map(|k| k.display_name.clone())
                            })
                            .unwrap_or(starting);
                        return (None, name);
                    }
                    let Some(id) = active.get() else {
                        return (None, "Choose Kernel".into());
                    };
                    let Some(info) = live.with(|s| s.iter().find(|s| s.id == id).cloned()) else {
                        return (None, "Kernel stopped".into());
                    };
                    let kernel = kernel_name(&info, &kernels.get());
                    let bound = (document.get() == Session::Ready(id))
                        .then(|| file.get())
                        .flatten()
                        .map(|file| file.rsplit('/').next().unwrap_or(&file).to_string());
                    (bound, kernel)
                });
                let words = |words: Text, give_way: f32| {
                    words
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .flex_shrink(give_way)
                        .min_w(px(0.0))
                        .text_size(move || px(look::small()))
                };
                look::capsule(look::tab_track())
                    .px(px(look::TAB_PAD))
                    .gap(px(look::GAP_4))
                    // Short of room its name gives way, the bound file's
                    // first, never its dot and chevron.
                    .flex_shrink(1.0)
                    .min_w(move || px(picker_least()))
                    .overflow_hidden()
                    .test_id("console-kernel")
                    .on_press(move || popup.set(!popup.get_untracked()))
                    .child(dynamic(move || {
                        label
                            .get()
                            .0
                            .map(|name| words(text(format!("{name} ·")), 1000.0))
                    }))
                    .child(words(text(move || label.get().1), 1.0))
                    // Starting: the running mark at the dot's size (Juanjose,
                    // 2026-12-18); then green while live, faint while not.
                    .child(dynamic(move || {
                        if starting.with(Option::is_some) {
                            return look::motion::running_dot(look::GAP_6).flex_shrink_0();
                        }
                        view()
                            .size(px(look::GAP_6))
                            .rounded_full()
                            .flex_shrink_0()
                            .bg(move || {
                                if active.with(|a| {
                                    live.with(|s| s.iter().any(|s| a.as_ref() == Some(&s.id)))
                                }) {
                                    p.ok
                                } else {
                                    p.faint
                                }
                            })
                    }))
                    .child(icon("chevron.down", look::icon_small, p.muted).flex_shrink_0())
            },
        ))
        .child(dynamic(move || {
            if !buttons_shown.get() {
                return view();
            }
            let restart = wb.clone();
            let stop = wb.clone();
            let interrupt = wb.clone();
            let history = selection.history_menu;
            let clear = selection.clone();
            let clear_wb = wb.clone();
            view()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .child(
                    icon_button("refresh", "Restart kernel")
                        .on_press(move || restart.bottom.console.stop(&restart, true)),
                )
                .child(
                    icon_button("power", "Shut down kernel")
                        .on_press(move || stop.bottom.console.stop(&stop, false)),
                )
                .child(
                    icon_button("interrupt", "Interrupt running code").on_press(move || {
                        if let (Some(daemon), Some(session)) =
                            (interrupt.daemon(), interrupt.bottom.console.active_id())
                        {
                            daemon.fire(Call::Interrupt { session });
                        }
                    }),
                )
                .child(
                    icon_button("history", "Console history")
                        .on_press(move || history.set(!history.get_untracked())),
                )
                .child(icon_button("delete", "Clear Console").on_press(move || {
                    clear.close_popups(&clear_wb);
                    if let Some(t) = clear.active() {
                        t.cleared
                            .set(t.runs.with_untracked(|runs| {
                                runs.iter().map(|r| r.id.clone()).collect()
                            }));
                    }
                }))
        }))
}

/// The Console kernel picker at its narrowest: its room either side, its
/// dot and chevron and the gaps between its parts, with no name.
fn picker_least() -> f32 {
    2.0 * look::TAB_PAD + 3.0 * look::GAP_4 + look::GAP_6 + look::icon_small()
}

fn kernel_name(info: &SessionInfo, kernels: &[sandhill_proto::KernelspecInfo]) -> String {
    let spec = kernels.iter().find(|k| k.name == info.kernel);
    sandhill_proto::kernel_label(
        &info.language,
        info.language_version
            .as_deref()
            .or_else(|| spec.and_then(|k| k.version.as_deref())),
        spec.and_then(|k| k.env.as_deref()),
        spec.and_then(|k| k.engine.as_deref()),
    )
}

pub(super) fn pane(wb: &Workbench) -> View {
    let p = look::palette();
    let c = wb.bottom.console.clone();
    let transcript = c.clone();
    let error = c.error;
    let scroll_ref = c.scroll;
    let rows = wb.clone();
    let popup = c.popup;
    let history = c.history_menu;
    let dismiss = KeyOptions {
        when: nsh_core::keymap::When::Always,
        ..Default::default()
    };
    effect(move || {
        if popup.get() || history.get() {
            on_key_with("escape", dismiss, move |_| {
                popup.set(false);
                history.set(false);
            });
        }
    });
    bind_input_keys(wb);
    let current = c.current;
    let starting = c.starting;
    let project = wb.project;
    let empty = computed(move || {
        project.with(Option::is_some)
            && current.with(Option::is_none)
            && starting.with(Option::is_none)
    });
    // Minimized, the prompt line shows alone (Juanjose, 2026-11-29); the
    // kernel and history lists need the pane's room, so it opens for them.
    let layout = wb.layout;
    let minimized = computed(move || layout.console_folded());
    effect(move || {
        if (popup.get() || history.get()) && untracked(|| minimized.get()) {
            layout.reveal(crate::layout::Panel::Console);
        }
    });
    // Opened again, the transcript shows its end: the prompt.
    let reopened = c.clone();
    effect(move || {
        if !minimized.get() {
            reopened.scroll_to_end();
        }
    });
    // A line that comes over the prompt pushes it down: both stay in view.
    let told = c.clone();
    effect(move || {
        if error.with(Option::is_some) {
            told.scroll_to_end();
        }
    });
    // The strip's room over the transcript, which passes under it on Liquid
    // Glass; minimized, the prompt line stands under the strip.
    let over = move || if minimized.get() { 0.0 } else { head_over() };
    let insets = move || EdgeInsets {
        top: px(over()),
        ..EdgeInsets::default()
    };
    let height = signal(0.0);
    // At its end, it stays there as the pane gets lower.
    let place = Rc::new(Cell::new(Place::default()));
    let (moved, laid) = (place.clone(), c.clone());
    let focus = c.editor;
    let runs_focused = signal(false);
    view()
        .size_full()
        .relative()
        // No kernel: what is missing and the next step, centred in the
        // transcript's place above the input (Juanjose, 2026-11-26; idea D).
        .child(when(move || empty.get() && !minimized.get(), {
            let wb = wb.clone();
            move || {
                view()
                    .flex_1()
                    .pt(move || px(head_over()))
                    .test_id("console-empty")
                    // A kernel that couldn't start says why here.
                    .child(dynamic(move || {
                        error.get().map(|e| {
                            note(e, p.err)
                                .mx(px(look::PANE_PAD_X))
                                .mt(px(look::PANE_PAD_Y))
                        })
                    }))
                    .child(look::empty_state(
                        "No kernel running",
                        "Code you run and its output appear here.",
                        kernel_offer(&wb),
                    ))
            }
        }))
        // The prompt sits after the last output and scrolls with it, as in
        // R's console (Juanjose, 2026-12-03: "use the regular console input
        // style instead of a input box."). Minimized, it shows alone.
        .child(
            scroll()
                .flex_1()
                .test_id("console-transcript")
                .style_when(move || empty.get() && !minimized.get(), |s| s.hidden())
                .element_ref(&scroll_ref)
                .content_inset(insets)
                .scrollbar_inset(insets)
                // The prompt's signature hint moves with its line.
                .on_scroll({
                    let wb = wb.clone();
                    move |e: &ScrollEvent| {
                        // From its top, which nsh counts from under the strip.
                        let over = untracked(over);
                        let end = (e.content_size.height - e.size.height).0 + over;
                        moved.set(moved.get().scrolled(e.offset.y.0 + over, end));
                        wb.bottom.console.place_hint(&wb);
                    }
                })
                .on_layout(move |at: &Bounds<Points>| {
                    let now = at.size.height.0;
                    height.set(now);
                    let was = place.get();
                    place.set(Place { height: now, ..was });
                    if was.at_end && now != was.height {
                        laid.scroll_to_end();
                    }
                })
                // Typing after a press in old output goes to the prompt
                // (Juanjose, 2026-12-03, as in RStudio): the press gives
                // the runs the keyboard, so copying and the keys that move
                // a selection act on them, and a typed character moves into
                // the first input in here, the prompt's (or the answer's).
                // That is why the parts come bottom up, laid out in
                // reverse: the prompt is first, under the runs. Room to
                // spare stays below them, as before.
                .child(
                    view()
                        .flex_col_reverse()
                        .justify_end()
                        .capture_keys(KeyCapture::Text)
                        // As high as the room under the strip.
                        .min_h(move || {
                            if over() > 0.0 {
                                Length::from(px((height.get() - over()).max(0.0)))
                            } else {
                                Length::from(relative(1.0))
                            }
                        })
                        .pt(px(look::PANE_PAD_Y))
                        .px(px(look::PANE_PAD_X))
                        .pb(px(look::GAP_6))
                        .style_when(move || minimized.get(), |s| s.pt(px(0.0)).pb(px(0.0)))
                        .gap(px(look::GAP_4))
                        // A press under the prompt puts the caret there.
                        .child(
                            view()
                                .flex_grow(1.0)
                                .min_h(px(look::GAP_6))
                                .test_id("console-under-prompt")
                                .style_when(move || minimized.get(), |s| s.hidden())
                                .on_press(move || {
                                    if let Some(api) = focus.api::<EditorApi>() {
                                        api.focus();
                                    }
                                }),
                        )
                        .child(prompt(wb))
                        // Why the code didn't run, just over the prompt.
                        .child(dynamic(move || {
                            error
                                .get()
                                .filter(|_| !minimized.get())
                                .map(|e| note(e, p.err).px(px(0.0)).py(px(look::GAP_2)))
                        }))
                        .child(
                            view()
                                .test_id("console-runs")
                                .focusable(true)
                                .on_focus(move || runs_focused.set(true))
                                .on_blur(move || runs_focused.set(false))
                                // Space, which would scroll the runs, is
                                // typed at the prompt too, while the runs
                                // themselves have the keyboard: a button in
                                // them reached by Tab keeps its Space.
                                .capture_keys(move || {
                                    if runs_focused.get() {
                                        KeyCapture::keys(
                                            ["space", "shift+space"]
                                                .map(|k| Keystroke::parse_with(k, true).expect(k)),
                                        )
                                    } else {
                                        KeyCapture::None
                                    }
                                })
                                .on_key_down({
                                    let c = c.clone();
                                    move |key: &KeyEvent| {
                                        if key.default_prevented && key.key.as_str() == " " {
                                            c.type_at_prompt(" ");
                                        }
                                    }
                                })
                                .gap(px(look::GAP_4))
                                .style_when(move || minimized.get(), |s| s.hidden())
                                .child(each(
                                    move || {
                                        // General's "Show their runs in the Console", live.
                                        let _ = crate::settings::changed();
                                        let notebook_runs = crate::settings::notebook_console();
                                        transcript
                                            .active()
                                            .map(|t| {
                                                let cleared = t.cleared.get();
                                                t.runs.with(|runs| {
                                                    runs.iter()
                                                        .filter(|r| {
                                                            !cleared.contains(&r.id)
                                                                && (notebook_runs
                                                                    || r.cell.as_ref().is_none_or(
                                                                        |c| !notebook_path(&c.file),
                                                                    ))
                                                        })
                                                        .cloned()
                                                        .collect::<Vec<_>>()
                                                })
                                            })
                                            .unwrap_or_default()
                                    },
                                    |run| run.id.clone(),
                                    move |run, _| run_row(&rows, run),
                                )),
                        ),
                ),
        )
        .child(when(move || popup.get(), {
            let wb = wb.clone();
            move || kernel_popup(&wb)
        }))
        .child(when(move || history.get(), {
            let c = c.clone();
            move || history_popup(&c)
        }))
}

/// Where the transcript stands.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    /// It was last scrolled to its end, and not back from there since.
    at_end: bool,
    /// The points it is scrolled down.
    y: f32,
    /// Its own height.
    height: f32,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            at_end: true,
            y: 0.0,
            height: 0.0,
        }
    }
}

impl Place {
    /// It moved to `y` of `end`. An end that moves on under it (more output,
    /// or a lower pane) takes it away from there no more than it scrolls it.
    /// A slow notch of the wheel glides back in steps of less than half a
    /// point (2026-12-30): they add up.
    fn scrolled(self, y: f32, end: f32) -> Self {
        if end - y <= 2.0 {
            return Self {
                at_end: true,
                y,
                ..self
            };
        }
        let at_end = self.at_end && y >= self.y - 0.5;
        let y = if at_end { y.max(self.y) } else { y };
        Self { at_end, y, ..self }
    }
}

fn notebook_path(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    [".ipynb", ".qmd", ".rmd"]
        .iter()
        .any(|extension| path.ends_with(extension))
}

/// Tab in the Console's input: the completion list at once after a name
/// (with its documentation), else an indent.
pub(crate) fn tab_key(wb: &Workbench) {
    if let Some(api) = wb.bottom.console.editor.api::<EditorApi>() {
        if completion_source(wb).is_some() {
            crate::editor::language::completion::tab(&wb.language, &api);
        } else {
            api.run(EditorCommand::Indent);
        }
    }
}

/// The check aid's typing: `text` put in at the input's caret, focused.
pub(crate) fn check_type(wb: &Workbench, text: &str) -> Result<(), String> {
    let api = wb
        .bottom
        .console
        .editor
        .api::<EditorApi>()
        .ok_or("The Console's input isn't showing.")?;
    api.focus();
    api.insert(text.replace("\\n", "\n"));
    Ok(())
}

fn bind_input_keys(wb: &Workbench) {
    let wb = wb.clone();
    effect(move || {
        let console = &wb.bottom.console;
        let focus = console.focused.get();
        console.focuses.get();
        if !focus
            || wb.bottom.tab.get() != super::Tab::Console
            || console
                .active()
                .is_some_and(|session| session.question.with(Option::is_some))
        {
            return;
        }
        let options = KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        };
        let help = wb.clone();
        on_key_with("f1", options, move |_| {
            if let Some((_, language)) = help.bottom.console.kernel()
                && let Some(api) = help.bottom.console.editor.api::<EditorApi>()
            {
                crate::panes::side::help::at_caret(&help, &api, &language, false);
            }
        });
        // Enter runs finished code and adds a line to unfinished code;
        // Shift+Enter (the editor's own) always adds one.
        let send = wb.clone();
        on_key_with("enter", options, move |_| send.bottom.console.enter(&send));
        // Tab after a name, `$`, `.`, `::`, `(`, `,` or `[` opens the
        // completion list with its documentation at once, as in scripts
        // (today's `complete_on_tab` covered the Console); elsewhere it
        // indents. The list's own Tab, bound while it shows, accepts.
        let tab = wb.clone();
        on_key_with("tab", options, move |_| tab_key(&tab));
        // ⌥- and ⇧⌘M type `<-` and General's pipe with an R kernel, as in
        // scripts (today's app had them in the Console too).
        for (key, assignment) in [("alt+-", true), ("shift+mod+m", false)] {
            let c = console.clone();
            on_key_with(key, options, move |_| {
                let r = c
                    .kernel()
                    .is_some_and(|(_, language)| language.eq_ignore_ascii_case("r"));
                if r && let Some(api) = c.editor.api::<EditorApi>() {
                    crate::editor::keys::type_operator(&api, assignment);
                }
            });
        }
        // Up/Down walk history on one line, leaving multi-line caret
        // navigation alone until a history walk has already begun. The
        // draft is read at the press, not here: read here, it bound these
        // keys again at every keystroke, over the completion list's own
        // Up, Down and Return (bound when the list opens).
        for (key, older) in [("up", true), ("down", false)] {
            let c = console.clone();
            on_key_with(key, options, move |_| {
                if untracked(|| c.draft()).contains('\n') && c.walk.borrow().is_none() {
                    if let Some(api) = c.editor.api::<EditorApi>() {
                        api.run(if older {
                            EditorCommand::MoveUp
                        } else {
                            EditorCommand::MoveDown
                        });
                    }
                } else {
                    c.recall(older);
                }
            });
        }
    });
}

/// The Console's prompt marks for a kernel's language: the first line's and
/// the next lines' (Juanjose, 2026-12-03): Python's own `>>>` and `...`,
/// else R's `>` and `+`. [`mark`] adds the space after each.
fn prompt_marks(language: Option<&str>) -> (&'static str, &'static str) {
    match language.map(str::to_ascii_lowercase).as_deref() {
        Some("python") => (">>>", "..."),
        _ => (">", "+"),
    }
}

/// The marks' letters: the code font at the code size, a code line high,
/// bold and green (Juanjose, 2026-12-03: “Use green bold ">"”).
fn mark_text(words: &'static str) -> Text {
    text(words)
        .font_family(look::mono_family)
        .text_size(move || px(look::code()))
        .line_height(move || px(look::code_line()))
        .font_weight(FontWeight::BOLD)
        .text_color(look::palette().prompt)
        .number_of_lines(1)
        .flex_shrink_0()
}

/// One prompt mark and the space after it, as R's console has: the space is
/// an unseen character of the code font, one character wide at any code
/// font and size (the Mac's text drops a space at a text's end, a no-break
/// one too).
fn mark(words: &'static str) -> View {
    view()
        .flex_row()
        .flex_shrink_0()
        .child(mark_text(words))
        .child(mark_text("0").invisible())
}

/// The marks before code `rows` lines long, one a line: `marks.0` first,
/// then `marks.1`. `busy`: the working spinner stands in the first mark's
/// place (Juanjose, 2026-12-07, Q926, replacing the still busy dot of
/// 2026-12-03), which keeps its width.
fn marks_column(marks: (&'static str, &'static str), rows: usize, busy: bool) -> View {
    let mut column = view().flex_shrink_0().test_id("console-prompt-marks");
    for row in 0..rows.max(1) {
        column = column.child(if row > 0 {
            mark(marks.1).into_element()
        } else if busy {
            view()
                .relative()
                .test_id("console-busy")
                .child(mark(marks.0).invisible())
                .child(
                    view()
                        .absolute()
                        .inset_0()
                        .flex_row()
                        .items_center()
                        .pl(px(1.0))
                        .child(look::motion::spinner(look::icon_prompt)),
                )
                .into_element()
        } else {
            mark(marks.0).test_id("console-prompt-mark").into_element()
        });
    }
    column
}

/// The prompt line's right end (Juanjose, 2026-12-07, Q926): "running 48s"
/// in the running green (cyan until 2026-12-18) from 1 second into a run,
/// counted on the one clock
/// (Juanjose, 2026-12-13, Q1294; `look::motion::time_since`; none for the
/// Guide's runs, whose footer has it), then "took 1m 56s" in
/// grey, or "failed after 12s" in red, until something is typed. It shows
/// minimized too, where the prompt line is all that is left.
fn prompt_end(console: &Console) -> View {
    let p = look::palette();
    let c = console.clone();
    let words = |t: Text| {
        t.text_size(move || px(look::small()))
            .line_height(move || px(look::code_line()))
            .number_of_lines(1)
            .flex_shrink_0()
            .pl(px(look::GAP_12))
            .test_id("console-prompt-time")
    };
    // Memos, so the output streaming in doesn't draw them again.
    let running = {
        let c = c.clone();
        computed(move || c.running())
    };
    let took = computed(move || c.took());
    view().flex_shrink_0().child(dynamic(move || {
        let running = running.get();
        if let Some(since) = running.since() {
            return Some(words(
                look::motion::time_since(move || Some(since), |t| format!("running {t}"))
                    .text_color(p.running),
            ));
        }
        if running.busy() {
            return None;
        }
        took.get().map(|(said, failed)| {
            words(text(said).tabular_nums()).text_color(if failed { p.err } else { p.muted })
        })
    }))
}

fn prompt(wb: &Workbench) -> View {
    let p = look::palette();
    let c = wb.bottom.console.clone();
    let event = wb.clone();
    let changed = c.clone();
    let draft = c.clone();
    let ask = c.clone();
    let current = c.current;
    let live = c.live;
    let focused = c.focused;
    let focuses = c.focuses;
    let questions = wb.clone();
    let question = computed(move || ask.active().and_then(|session| session.question.get()));
    let row = c.prompt_row;
    // A signature hint shown for the prompt goes over its line as measured
    // now (see `place_hint`).
    let (hinted, placing) = (wb.clone(), c.clone());
    effect(move || {
        if hinted.language.signature.shown.with(Option::is_some) {
            untracked(|| placing.place_hint(&hinted));
        }
    });
    let placeholder = wb.project;
    let layout = wb.layout;
    // Minimized, the pane is its tab bar and this one line (Juanjose,
    // 2026-11-29), its room above and below it.
    let minimized = computed(move || layout.console_folded());
    // Another session (a kernel picked, started or swapped): the hint and
    // the list described the last one's.
    let switched = wb.clone();
    let switching = c.clone();
    let seen = std::cell::RefCell::new(None::<Option<String>>);
    effect(move || {
        let now = current.get();
        let before = seen.borrow_mut().replace(now.clone());
        if before.is_some_and(|before| before != now) {
            untracked(|| switching.close_popups(&switched));
        }
    });
    // The marks: the kernel's language's, one a line of the draft (one
    // line minimized), the busy dot first while code runs.
    let ended = c.clone();
    let marked = c.clone();
    let marks = computed(move || {
        let language = marked.kernel().map(|(_, language)| language);
        let rows = if minimized.get() {
            1
        } else {
            marked.draft().split('\n').count()
        };
        let waiting = marked.waiting.get().is_some();
        (
            prompt_marks(language.as_deref()),
            rows,
            marked.busy() || waiting,
        )
    });
    let mut parts = EditorClasses::default();
    // No box: the code follows its mark, as the runs' above do.
    parts.content = Some("bg-transparent pl-0".into());
    view()
        .flex_row()
        .items_start()
        .flex_shrink_0()
        .test_id("console-input-box")
        .style_when(move || minimized.get(), |s| s.py(px(look::INPUT_PAD_Y)))
        // Code that asks: the kernel's own prompt in the marks' place, the
        // answer typed after it (Juanjose, 2026-11-17; 2026-12-03).
        .child(dynamic(move || {
            question.get().map(|q| {
                text(q.prompt)
                    .font_family(look::mono_family)
                    .text_size(move || px(look::code()))
                    .line_height(move || px(look::code_line()))
                    .text_color(p.text)
                    .number_of_lines(1)
                    .flex_shrink_0()
                    .test_id("console-question")
            })
        }))
        .child(when(
            move || question.get().is_none(),
            move || {
                let changed = changed.clone();
                let draft = draft.clone();
                let coloured = draft.clone();
                let event = event.clone();
                let typing = event.clone();
                let api = draft.editor;
                let input = editor()
                    .component_ref(&draft.editor)
                    .test_id("console-input")
                    .value(move || Some(SharedString::from(draft.draft())))
                    .language(move || {
                        let id = current.get()?;
                        live.with(|s| {
                            s.iter()
                                .find(|s| s.id == id)
                                .map(|s| SharedString::from(s.language.clone()))
                        })
                    })
                    .highlighting(false)
                    .decorations({
                        let draft = coloured;
                        move || {
                            let Some(id) = current.get() else {
                                return Vec::new();
                            };
                            let language = live.with(|s| {
                                s.iter().find(|s| s.id == id).map(|s| s.language.clone())
                            });
                            let mut all = language.map_or_else(Vec::new, |l| {
                                crate::editor::colour_now(&l, &draft.draft())
                            });
                            // A template's blanks still waiting.
                            all.extend(crate::editor::language::blanks::marks(api));
                            all
                        }
                    })
                    .placeholder(move || {
                        Some(SharedString::from(if placeholder.with(Option::is_none) {
                            "Open a project to use the Console."
                        } else {
                            ""
                        }))
                    })
                    .line_numbers(false)
                    .folding(false)
                    .active_line(false)
                    .indent_guides(false)
                    .font_family(|| Some(look::mono_family()))
                    .font_size(move || px(look::code()))
                    .line_height(move || px(look::code_line()))
                    // It grows with its lines (Juanjose, 2026-12-03: the
                    // drag to make it taller went); minimized, one line.
                    .min_rows(Some(1))
                    .max_rows(move || minimized.get().then_some(1))
                    .flex_1()
                    .min_w(px(0.0))
                    .classes(parts.clone())
                    .on_focus(move || {
                        focused.set(true);
                        // After the editor binds its own keys for the
                        // focus (Return there is a new line), as the
                        // project's editors do.
                        spawn(async move {
                            timer(std::time::Duration::ZERO).await;
                            focuses.update(|n| *n += 1);
                        });
                    })
                    .on_blur(move || focused.set(false))
                    .on_change(move |change: &nsh_base::editor::EditorChange| {
                        let value = &change.value;
                        if changed.draft() != value.as_str() {
                            changed.walk.borrow_mut().take();
                            changed.typed();
                            changed.write_draft(value.to_string());
                            // Typing brings the prompt back into view, and
                            // its signature hint with it (after the scroll).
                            changed.scroll_to_end();
                            let (placing, at) = (changed.clone(), typing.clone());
                            request_animation_frame(move |_| placing.place_hint(&at));
                            // The documentation beside the list waits for
                            // a pause in typing, as in scripts.
                            typing.language.docs.typing();
                        }
                    });
                let input =
                    crate::editor::language::completion::complete_console(&event, input, api, {
                        let wb = event.clone();
                        move || completion_source(&wb)
                    });
                let input = crate::editor::edit_menu::follow(&event, input, api, false);
                view()
                    .flex_row()
                    .items_start()
                    .flex_1()
                    .min_w(px(0.0))
                    .element_ref(&row)
                    .child(dynamic(move || {
                        let (marks, rows, busy) = marks.get();
                        marks_column(marks, rows, busy)
                    }))
                    .child(input)
                    .child(prompt_end(&ended))
            },
        ))
        .child(when(
            move || question.get().is_some(),
            move || {
                let wb = questions.clone();
                input()
                    .element_ref(&wb.bottom.console.password)
                    .test_id("console-answer")
                    .masked(move || question.get().is_some_and(|q| q.password))
                    .font_family(look::mono_family)
                    .text_size(move || px(look::code()))
                    .h(move || px(look::code_line()))
                    .flex_1()
                    .min_w(px(0.0))
                    .on_submit(move |answer: &str| wb.bottom.console.submit(&wb, answer.into()))
            },
        ))
}

fn popup_shell(open: Signal<bool>, contents: View) -> View {
    view()
        .absolute()
        .inset_0()
        .child(
            view()
                .absolute()
                .inset_0()
                .on_press(move || open.set(false)),
        )
        .child(
            // The shared floating menu (Juanjose, 2026-11-26; it was a whole
            // pane's look, the height of the Console).
            look::menu()
                .absolute()
                .top(move || px(head_over()))
                .right(px(look::GAP_4))
                .w(px(320.0))
                .max_w(relative(0.95))
                .on_press(|| {})
                .child(scroll().max_h(px(360.0)).child(contents)),
        )
}

fn popup_row(label: String) -> View {
    let p = look::palette();
    view()
        .flex_row()
        .items_center()
        .min_h(move || px(look::menu_row_h()))
        .px(px(look::GAP_6))
        .gap(px(look::GAP_6))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
        .child(
            text(label)
                .number_of_lines(1)
                .text_size(move || px(look::label())),
        )
}

/// The Console's kernel picker, the one picker's pieces
/// (`panes::kernels::picker`): the running sessions, then new kernels by
/// language, then IRkernel for an R without it.
fn kernel_popup(wb: &Workbench) -> View {
    use crate::panes::kernels::{grouped, irkernel_offer, picker};
    let p = look::palette();
    let console = &wb.bottom.console;
    let live = console.live;
    let current = console.current;
    let open = console.popup;
    let kernels = wb.kernels;
    let device = wb.kernels_pane.sessions;
    let offers = wb.packages.irkernel.list;
    // The R installations without IRkernel, read again as it opens.
    crate::panes::packages::irkernel::load(wb);
    let wb = wb.clone();
    popup_shell(
        open,
        view()
            .test_id("console-kernel-menu")
            .child(dynamic(move || {
                let mut content = view().gap(px(look::GAP_2));
                let kernels = kernels.get();
                let active = current.get();
                // Every running session on the device (today's kernel_menu.rs):
                // the project's and the others the daemon lists, the bound
                // file's first, each named by its open file, else "Console".
                let mut sessions = live.get();
                sessions.extend(device.get());
                sessions.retain(|s| s.status == SessionStatus::Running);
                let mut seen = std::collections::HashSet::new();
                sessions.retain(|s| seen.insert(s.id.clone()));
                let bound = wb.open_file.get();
                sessions.sort_by_key(|s| {
                    let file = wb.session_file(&s.id);
                    (file.is_none() || file != bound, s.created_ms)
                });
                let mut first = true;
                if !sessions.is_empty() {
                    content = content.child(picker::heading("Live sessions", None, true));
                    first = false;
                }
                for s in sessions {
                    let wb2 = wb.clone();
                    let id = s.id.clone();
                    let file = wb
                        .session_file(&s.id)
                        .map(|f| f.rsplit('/').next().unwrap_or(&f).to_string())
                        .unwrap_or_else(|| "Console".into());
                    let language = kernels
                        .iter()
                        .find(|k| k.name == s.kernel)
                        .map(|k| k.language.clone())
                        .unwrap_or_default();
                    content = content.child(picker::row(
                        picker::Row {
                            language,
                            name: format!("{file} · {}", kernel_name(&s, &kernels)),
                            dot: Some(p.ok),
                            working: s.pending_runs > 0,
                            picked: Some(&s.id) == active.as_ref(),
                            test_id: format!("live-session-{}", s.id),
                            ..Default::default()
                        },
                        move || wb2.bottom.console.select(&wb2, id.clone()),
                    ));
                }
                // New kernels, by language: picking one starts it (no Start
                // button).
                let groups = grouped(&kernels, None);
                let offers = offers.get();
                for (title, group) in &groups {
                    content = content.child(picker::heading(
                        &format!("New {title} kernel"),
                        group.first().map(|k| k.language.as_str()),
                        first,
                    ));
                    first = false;
                    for k in group {
                        let (wb, name) = (wb.clone(), k.name.clone());
                        content = content.child(picker::row(
                            picker::Row {
                                language: k.language.clone(),
                                name: k.display_name.clone(),
                                detail: k
                                    .env
                                    .clone()
                                    .filter(|env| !k.display_name.contains(env.as_str())),
                                test_id: format!("kernel-{}", k.name),
                                ..Default::default()
                            },
                            move || wb.bottom.console.start_chosen(&wb, name.clone()),
                        ));
                    }
                }
                if !offers.is_empty() {
                    if !first {
                        content = content.child(look::menu_separator());
                    }
                    for offer in offers.iter().cloned() {
                        content = content.child(irkernel_offer(&wb, offer, |w| {
                            w.bottom.console.popup.set(false)
                        }));
                    }
                }
                if groups.is_empty() && offers.is_empty() {
                    content = content.child(picker::empty(&wb.host, move || open.set(false)));
                }
                content
            })),
    )
}

fn history_popup(console: &Console) -> View {
    let c = console.clone();
    popup_shell(
        c.history_menu,
        view().p(px(look::GAP_4)).child(dynamic(move || {
            let mut rows = view();
            let history = c.history();
            if history.is_empty() {
                rows = rows.child(note("No commands yet.", look::palette().muted));
            }
            for code in history {
                let c = c.clone();
                rows = rows.child(popup_row(code.clone()).on_press(move || {
                    c.history_menu.set(false);
                    c.set_input(code.clone());
                    if let Some(api) = c.editor.api::<EditorApi>() {
                        api.focus();
                    }
                }));
            }
            rows
        })),
    )
}

fn run_row(wb: &Workbench, row: ReadSignal<Run>) -> View {
    let run = row.get_untracked();
    let p = look::palette();
    let c = wb.bottom.console.clone();
    let pictures = wb.pictures;
    let pages = wb.pages;
    let copy = run.code.clone();
    let cell = run.cell.clone();
    let editor_ref = component_ref::<Editor>();
    let output_wb = wb.clone();
    let run_id = run.id.clone();
    let lines = run.code.lines().count().max(1);
    // Where it came from, at its first line's end: an agent, else its
    // script's or notebook's name; typed here, nothing (Juanjose,
    // 2026-12-03; the `[n]` count went).
    let from = run.by.clone().or_else(|| {
        run.cell
            .as_ref()
            .and_then(|c| c.file.rsplit('/').next().map(str::to_owned))
    });
    let sourced = from.is_some();
    let marked = c.clone();
    let marks = computed(move || prompt_marks(marked.kernel().map(|(_, l)| l).as_deref()));
    // A run's code takes presses, selection and copying; what is typed in
    // it goes to the prompt.
    let typed = c.clone();
    provide_context(EditorReadOnlyTyping::new(move |text| {
        typed.type_at_prompt(text)
    }));
    let mut parts = EditorClasses::default();
    parts.content = Some("pl-0".into());
    view()
        .gap(px(look::GAP_2))
        .child(
            view()
                .flex_row()
                .items_start()
                .child(dynamic(move || marks_column(marks.get(), lines, false)))
                .child(crate::editor::edit_menu::follow(
                    wb,
                    editor()
                        .component_ref(&editor_ref)
                        .default_value(Some(SharedString::from(run.code.clone())))
                        .language(move || {
                            let id = c.current.get()?;
                            c.live.with(|s| {
                                s.iter()
                                    .find(|s| s.id == id)
                                    .map(|s| SharedString::from(s.language.clone()))
                            })
                        })
                        .highlighting(false)
                        .decorations({
                            let code = run.code.clone();
                            move || {
                                let Some(id) = c.current.get() else {
                                    return Vec::new();
                                };
                                let language = c.live.with(|s| {
                                    s.iter().find(|s| s.id == id).map(|s| s.language.clone())
                                });
                                language
                                    .map_or_else(Vec::new, |l| crate::editor::colour_now(&l, &code))
                            }
                        })
                        .read_only(true)
                        .line_numbers(false)
                        .folding(false)
                        .active_line(false)
                        .indent_guides(false)
                        .min_rows(Some(1))
                        .max_rows(Some(lines as u32))
                        .flex_1()
                        .min_w(px(0.0))
                        .classes(parts)
                        .font_family(|| Some(look::mono_family()))
                        .font_size(move || px(look::code()))
                        .line_height(move || px(look::code_line()))
                        .on_context_menu(move |_: &EditorContextMenuEvent| {
                            let selected = editor_ref.api::<EditorApi>().and_then(|api| {
                                let selection = api.selections().pop()?;
                                let a = byte_at(&copy, selection.anchor);
                                let b = byte_at(&copy, selection.head);
                                (a != b).then(|| copy[a.min(b)..a.max(b)].to_string())
                            });
                            drop(set_clipboard_text(selected.unwrap_or_else(|| copy.clone())));
                        }),
                    editor_ref,
                    true,
                ))
                .child(dynamic(move || {
                    from.clone().map(|from| {
                        text(from)
                            .text_color(p.muted)
                            .text_size(move || px(look::small()))
                            .line_height(move || px(look::code_line()))
                            .number_of_lines(1)
                            .flex_shrink_0()
                            .pl(px(look::GAP_12))
                            .test_id("console-run-source")
                    })
                }))
                // "· took 1m 56s" after its source once it ended, or
                // "failed after 12s" in red (Juanjose, 2026-12-07, Q926).
                .child(dynamic(move || {
                    row.with(Run::end_words).map(|(said, failed)| {
                        text(if sourced { format!("· {said}") } else { said })
                            .text_color(if failed { p.err } else { p.muted })
                            .text_size(move || px(look::small()))
                            .line_height(move || px(look::code_line()))
                            .number_of_lines(1)
                            .flex_shrink_0()
                            .tabular_nums()
                            .pl(px(if sourced { look::GAP_4 } else { look::GAP_12 }))
                            .test_id("console-run-took")
                    })
                })),
        )
        .child(each(
            move || row.with(|r| r.outputs.iter().cloned().enumerate().collect::<Vec<_>>()),
            |(index, _)| *index,
            move |output, _| {
                let wb = output_wb.clone();
                let run = run_id.clone();
                let cell = cell.clone();
                dynamic(move || {
                    // Web pages show in the Viewer, or under their cell.
                    let shown = match notebook::show(&output.get().1) {
                        notebook::Shown::Page(_) if for_viewer(cell.as_ref()) => {
                            notebook::Shown::Note("A web page: see the Viewer.".into())
                        }
                        notebook::Shown::Page(_) => {
                            notebook::Shown::Note("A web page: shown under its cell.".into())
                        }
                        shown => shown,
                    };
                    if let notebook::Shown::Plot { mime, value, .. } = &shown
                        && let Some((session, _)) = wb.bottom.console.kernel()
                    {
                        let key = notebook::image_key(value);
                        let copy = (
                            wb.clone(),
                            crate::plot_window::Item::picture(
                                &session,
                                &run,
                                mime,
                                value.clone(),
                                None,
                            ),
                        );
                        let zoom = (wb.clone(), session, run.clone(), key);
                        return view()
                            .child(crate::cells::render_output(shown, pictures, pages))
                            .child(
                                view()
                                    .flex_row()
                                    .gap(px(look::GAP_4))
                                    .child(
                                        icon_button("zoom", "Zoom plot")
                                            .test_id("console-zoom-plot")
                                            .on_press(move || {
                                                zoom.0.plot_window.zoom_output(
                                                    &zoom.0,
                                                    &zoom.1,
                                                    zoom.2.clone(),
                                                    zoom.3.clone(),
                                                );
                                            }),
                                    )
                                    // Copy beside Zoom, where Send plot to
                                    // Plots was (Juanjose, 2026-12-07,
                                    // question 847).
                                    .child(
                                        icon_button("edit.copy", "Copy plot")
                                            .test_id("console-copy-plot")
                                            .on_press(move || {
                                                crate::plot_window::copy(&copy.0, copy.1.clone())
                                            }),
                                    ),
                            )
                            .into_element();
                    }
                    crate::cells::render_output(shown, pictures, pages)
                })
            },
        ))
        // Install for a missing package, or the lock's note.
        .child(crate::missing_packages::console_error(
            wb,
            &run.id,
            wb.bottom.console.shown_session(),
            move || row.with(|r| (!r.pending, r.outputs.clone())),
        ))
}

/// Whether a run's web pages go to the Viewer: the Console's own runs and
/// scripts', not a notebook cell's.
fn for_viewer(cell: Option<&CellRef>) -> bool {
    cell.is_none_or(|c| crate::panes::viewer::is_script(&c.file))
}

fn byte_at(code: &str, pos: EditorPosition) -> usize {
    let mut offset = 0;
    for (line, source) in code.split_inclusive('\n').enumerate() {
        if line == pos.line as usize {
            let mut column = 0;
            for c in source.chars() {
                column += c.len_utf16() as u32;
                if column > pos.column || c == '\n' {
                    return offset;
                }
                offset += c.len_utf8();
            }
            return offset;
        }
        offset += source.len();
    }
    offset
}

/// What floats over this pane: the Console panel's header, with its tabs.
fn head_over() -> f32 {
    crate::panes::bar_over(crate::panes::Tab::Console(
        crate::layout::ConsoleTab::Console,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandhill_proto::KernelspecInfo;

    /// A lower pane or more output takes nobody away from the end; only
    /// scrolling back does, until the end is reached again.
    #[test]
    fn the_transcript_leaves_its_end_only_when_scrolled_back() {
        let ends = |steps: &[(f32, f32)]| {
            let to = |place: Place, &(y, end): &(f32, f32)| place.scrolled(y, end);
            steps.iter().fold(Place::default(), to).at_end
        };
        for (steps, at_end) in [
            (&[(0.0, 0.0)][..], true),
            (&[(300.0, 300.0), (300.0, 500.0)], true),
            (&[(300.0, 300.0), (200.0, 300.0)], false),
            (&[(300.0, 300.0), (200.0, 300.0), (200.0, 500.0)], false),
            (&[(300.0, 300.0), (200.0, 300.0), (250.0, 300.0)], false),
            (&[(300.0, 300.0), (200.0, 300.0), (299.0, 300.0)], true),
            // Cleared, or higher: the end comes to it.
            (&[(300.0, 300.0), (0.0, 0.0)], true),
        ] {
            assert_eq!(ends(steps), at_end, "{steps:?}");
        }
        // Slow notches, a tenth of a point each frame.
        let slow: Vec<_> = (0..50).map(|n| (300.0 - n as f32 / 10.0, 300.0)).collect();
        assert!(!ends(&slow));
    }

    fn spec(name: &str, language: &str) -> KernelspecInfo {
        KernelspecInfo {
            name: name.into(),
            display_name: format!("{name} label"),
            language: language.into(),
            env: None,
            version: None,
            engine: None,
        }
    }

    #[test]
    fn an_empty_pane_offers_the_projects_kernel_else_the_last_one() {
        let installed = [spec("ark", "R"), spec("python3", "python"), spec("ir", "R")];
        let name =
            |open, r, py, last| offered_kernel(open, r, py, last, &installed).map(|k| k.name);
        // The project's own for the open document's language.
        assert_eq!(
            name(Some("python"), Some("ark"), Some("python3"), None).as_deref(),
            Some("python3")
        );
        // Else its R, else its Python.
        assert_eq!(
            name(None, Some("ark"), Some("python3"), None).as_deref(),
            Some("ark")
        );
        assert_eq!(
            name(Some("markdown"), None, Some("python3"), Some("ir")).as_deref(),
            Some("python3")
        );
        // Else the kernel the Console used last here.
        assert_eq!(name(None, None, None, Some("ir")).as_deref(), Some("ir"));
        // Only installed kernels; with none, only Choose Kernel….
        assert_eq!(
            name(None, Some("gone"), None, Some("ir")).as_deref(),
            Some("ir")
        );
        assert_eq!(name(None, None, None, Some("gone")), None);
        assert_eq!(name(None, None, None, None), None);
    }

    fn run(by: Option<&str>, started: i64, finished: Option<i64>, status: Option<&str>) -> Run {
        Run {
            id: format!("run-{started}"),
            code: "x".into(),
            cell: None,
            by: by.map(str::to_owned),
            outputs: Vec::new(),
            pending: finished.is_none(),
            started_ms: Some(started),
            finished_ms: finished,
            status: status.map(str::to_owned),
        }
    }

    /// The prompt's running mark and time follow the oldest run still
    /// going; the Guide's runs show the mark but have no time (Q926).
    #[test]
    fn the_prompt_times_the_oldest_run_that_isnt_the_guides() {
        assert_eq!(Running::of(&[]), Running::Idle);
        let done = run(None, 1_000, Some(2_000), Some("ok"));
        assert_eq!(Running::of(std::slice::from_ref(&done)), Running::Idle);
        let first = run(None, 5_000, None, None);
        let queued = run(None, 6_000, None, None);
        assert_eq!(
            Running::of(&[done.clone(), first, queued.clone()]),
            Running::Since(5_000)
        );
        let guide = run(Some(GUIDE_SOURCE), 4_000, None, None);
        assert_eq!(Running::of(std::slice::from_ref(&guide)), Running::Guide);
        assert!(Running::Guide.busy() && Running::Guide.since().is_none());
        assert_eq!(Running::of(&[guide, queued]), Running::Since(6_000));
        assert!(!Running::Idle.busy());
    }

    /// The end, in the cells' words: "took" in grey for a run of 3 seconds
    /// or more, "failed after" in red for any failed run (Juanjose,
    /// 2026-12-07, Q932), nothing for the Guide's.
    #[test]
    fn a_run_says_how_long_it_took() {
        let ok = run(None, 0, Some(116_000), Some("ok"));
        assert_eq!(ok.end_words(), Some(("took 1m 56s".into(), false)));
        let failed = run(Some("analysis.R"), 0, Some(12_000), Some("error"));
        assert_eq!(failed.end_words(), Some(("failed after 12s".into(), true)));
        let stopped = run(None, 0, Some(4_000), Some("aborted"));
        assert_eq!(stopped.end_words().unwrap().0, "failed after 4.0s");
        // A quick run that ended well says nothing; one that failed does.
        let quick = run(None, 0, Some(400), Some("ok"));
        assert_eq!(quick.end_words(), None);
        let just_under = run(None, 0, Some(2_999), Some("ok"));
        assert_eq!(just_under.end_words(), None);
        let three = run(None, 0, Some(3_000), Some("ok"));
        assert_eq!(three.end_words(), Some(("took 3.0s".into(), false)));
        let quick_failure = run(None, 0, Some(400), Some("error"));
        assert_eq!(
            quick_failure.end_words(),
            Some(("failed after 0.4s".into(), true))
        );
        let guide = run(Some(GUIDE_SOURCE), 0, Some(116_000), Some("ok"));
        assert_eq!(guide.end_words(), None);
        let going = run(None, 0, None, None);
        assert_eq!(going.end_words(), None);
    }

    proptest::proptest! {
        /// Q932: "took" only from 3 seconds, "failed after" always, both
        /// in the settled time format.
        #[test]
        fn took_waits_three_seconds_and_failures_always_say(
            took in proptest::prop_oneof![0..10_000_i64, 2_900..3_100_i64, 0..i64::MAX / 2],
            status in proptest::sample::select(vec!["ok", "error", "aborted"]),
        ) {
            let ended = run(None, 0, Some(took), Some(status));
            let words = crate::units::duration(took);
            let expected = match status {
                "ok" => (took >= look::motion::TOOK_AFTER_MS)
                    .then(|| (format!("took {words}"), false)),
                _ => Some((format!("failed after {words}"), true)),
            };
            proptest::prop_assert_eq!(ended.end_words(), expected);
        }
    }

    #[test]
    fn the_prompt_is_rs_or_pythons_own() {
        // Juanjose, 2026-12-03: `>` and `+` in R, `>>>` and `...` in Python,
        // `mark` adds the space after each.
        assert_eq!(prompt_marks(Some("R")), (">", "+"));
        assert_eq!(prompt_marks(Some("python")), (">>>", "..."));
        assert_eq!(prompt_marks(Some("Python")), (">>>", "..."));
        assert_eq!(prompt_marks(None), (">", "+"));
        // The marks of one language are as wide as each other.
        for (first, next) in [prompt_marks(Some("r")), prompt_marks(Some("python"))] {
            assert_eq!(first.chars().count(), next.chars().count());
        }
    }

    #[test]
    fn only_unfinished_code_gets_a_new_line() {
        use IsCompleteReply::*;
        assert_eq!(finished(Complete), Finished::Yes);
        // The kernel shows the error.
        assert_eq!(finished(Invalid), Finished::Yes);
        // The kernel says it doesn't know.
        assert_eq!(finished(Unknown), Finished::Yes);
        // The kernel busy, and no checker could say: Enter waits for it.
        assert_eq!(finished(Busy), Finished::Wait);
        assert_eq!(
            finished(Incomplete {
                indent: Some("    ".into())
            }),
            Finished::No {
                indent: Some("    ".into())
            }
        );
        // No indent, an empty one or Ark's `+`: the editor's own new line.
        for indent in [
            None,
            Some(String::new()),
            Some("+".into()),
            Some("+ ".into()),
        ] {
            assert_eq!(
                finished(Incomplete { indent }),
                Finished::No { indent: None }
            );
        }
    }

    #[test]
    fn the_console_completes_through_arks_server_or_the_kernel() {
        assert_eq!(
            console_sessions("ark", "r", "s".into()),
            (Some("s".into()), None)
        );
        assert_eq!(
            console_sessions("ir-4.6.2", "r", "s".into()),
            (None, Some("s".into()))
        );
        assert_eq!(
            console_sessions("python3", "python", "s".into()),
            (None, Some("s".into()))
        );
    }
}
