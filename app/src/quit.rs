//! The question asked before Sandhill quits (`docs/decisions/devices.md`,
//! "Quitting and closing"; `app/src/shell/app_window/quit.rs`): a 380 px
//! card, the crane and "Quit Sandhill?" on one row, one sentence naming the
//! connected devices, then full-width buttons stacked: Keep Running and Quit
//! (default, Return), Stop All and Quit, Cancel (Escape). Edited documents
//! are saved first; a failure keeps the app open. An edit to a linked data
//! file asks first (Juanjose, 2026-12-05, `docs/decisions/devices.md`, the
//! analysis links entry): its project comes to the front and its "Save
//! changes to the original?" card shows in the quit card's place, one file
//! at a time (`crate::linked_save`). Save Original writes it and the quit
//! goes on; Cancel, Escape or a refused Save Original stops the quit and
//! the edit stays unsaved. A stop failure shows one red line, each
//! device's reason behind Show details, and Force Stop and Quit in place
//! of Stop All.
//!
//! While a Guide's step runs, the card names it: it goes on too, or can't
//! (Juanjose, 2026-12-23, `docs/design/done/guide-background-plan.md`). Each
//! open project then closes as its × closes it, and Sandhill leaves once
//! the background program has answered ([`waits_for`]), or after [`LEAVE`].
//!
//! nsh asks the app before ⌘Q and the Quit item quit while a listener is
//! registered (`on_quit_request`); the app then quits with `quit()`.

use std::rc::Rc;
use std::time::Duration;

use nsh_core::element::desktop;
use nsh_core::prelude::*;
use sandhill_proto::Call;

use crate::daemon::Daemon;
use crate::look::motion::Moves as _;
use crate::look::{self, Floats as _, palette};
use crate::shell::Shell;
use crate::welcome::{self, host_label};
use crate::workbench::{Saved, Workbench};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Asking,
    Saving,
    Stopping,
    StopFailed,
    /// Answered: the projects close, then Sandhill quits.
    Leaving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Keep,
    Stop,
    Cancel,
    Force,
}

impl Phase {
    /// Which answers the card takes now: never a stop before saving, and
    /// Force only after a stop failed.
    pub fn accepts(self, answer: Answer, has_targets: bool) -> bool {
        match answer {
            Answer::Keep => matches!(self, Self::Asking | Self::StopFailed),
            Answer::Stop => self == Self::Asking && has_targets,
            Answer::Force => self == Self::StopFailed && has_targets,
            Answer::Cancel => matches!(self, Self::Asking | Self::Saving | Self::StopFailed),
        }
    }
}

/// "Lab Desk", "Lab Desk and lab", "a, b and c"; `None` for none.
pub fn device_list(mut names: Vec<String>) -> Option<String> {
    let last = names.pop()?;
    Some(if names.is_empty() {
        last
    } else {
        format!("{} and {last}", names.join(", "))
    })
}

/// The card's sentences on the steps that run, each "Quality check in
/// PBMC", and whether it goes on: those that do, then those that can't.
fn steps_after(steps: Vec<(String, bool)>) -> Option<String> {
    let (on, stop): (Vec<_>, Vec<_>) = steps.into_iter().partition(|(_, goes_on)| *goes_on);
    let named = |steps: Vec<(String, bool)>, one: &str, more: &str| {
        let end = if steps.len() == 1 { one } else { more };
        let steps = steps.into_iter().map(|(step, _)| step).collect();
        device_list(steps).map(|steps| format!("{steps} {end}"))
    };
    let on = named(on, "goes on too.", "go on too.");
    let stop = named(
        stop,
        "can’t: it stops, and will need to run again.",
        "can’t: they stop, and will need to run again.",
    );
    let said: Vec<_> = [on, stop].into_iter().flatten().collect();
    (!said.is_empty()).then(|| said.join(" "))
}

/// What runs in the open projects' own R or Python, and whether it goes on
/// (tracked).
fn steps_at_work() -> Vec<(String, bool)> {
    let running = |wb: Workbench| {
        let work = wb.quick_at_work()?;
        let name = format!("{} in {}", work.name, wb.closing_name());
        Some((name, work.goes_on))
    };
    open_workbenches().into_iter().filter_map(running).collect()
}

fn target_label(host: &str) -> String {
    let name = host_label(host);
    if host == sandhill_link::LOCAL {
        format!("Local: {name}")
    } else if name == host {
        format!("Remote: {host}")
    } else {
        format!("Remote: {name} ({host})")
    }
}

/// Each connected device's link, by host.
type Links = Rc<std::cell::RefCell<Vec<(String, Rc<Daemon>)>>>;

/// The question's state, one for the app.
#[derive(Clone)]
struct State {
    phase: Signal<Phase>,
    attempt: Signal<u64>,
    /// Connected devices, by host.
    targets: Signal<Vec<String>>,
    daemons: Links,
    error: Signal<Option<String>>,
    details: Signal<Option<String>>,
    show_details: Signal<bool>,
}

fn state() -> State {
    thread_local! {
        static STATE: State = Owner::detached().run(|| State {
            phase: signal(Phase::Idle),
            attempt: signal(0),
            targets: signal(Vec::new()),
            daemons: Rc::default(),
            error: signal(None),
            details: signal(None),
            show_details: signal(false),
        });
    }
    STATE.with(Clone::clone)
}

/// Whether the question is up (or its answer running).
pub fn active() -> bool {
    state().phase.get_untracked() != Phase::Idle
}

/// Makes ⌘Q and the Quit item ask first, for as long as the window that
/// calls it is open (Welcome and the main window both do).
pub fn install() {
    desktop::on_quit_request(request);
}

fn open_workbenches() -> Vec<Workbench> {
    let Some(shell) = Shell::current_shell() else {
        return Vec::new();
    };
    shell.entries.with_untracked(|entries| {
        entries
            .iter()
            .filter_map(|entry| shell.workbench(entry.id))
            .collect()
    })
}

/// Every connected device, the app's list's links (`crate::devices`) and
/// the main window's, once each.
fn connected() -> Vec<(String, Rc<Daemon>)> {
    let projects = open_workbenches()
        .into_iter()
        .filter_map(|wb| wb.daemon().map(|daemon| (wb.host.clone(), daemon)))
        .collect();
    every_device(crate::devices::devices().connected_daemons(), projects)
}

/// The list's links, then the projects' for devices the list has none
/// to: each device once, by the first link found for it.
pub fn every_device<T>(list: Vec<(String, T)>, projects: Vec<(String, T)>) -> Vec<(String, T)> {
    let mut out: Vec<(String, T)> = Vec::new();
    for (host, link) in list.into_iter().chain(projects) {
        if !out.iter().any(|(h, _)| *h == host) {
            out.push((host, link));
        }
    }
    out
}

/// Asks before quitting (⌘Q, the Quit item, closing Welcome with no main
/// window open).
pub fn request() {
    let s = state();
    if s.phase.get_untracked() != Phase::Idle {
        return;
    }
    // An explored table with something made and not kept asks first
    // (Juanjose, 2026-11-19), shown in front.
    let open = open_workbenches();
    if let Some(wb) = open.iter().find(|wb| wb.quick_would_ask()) {
        if let Some(shell) = Shell::current_shell()
            && let Some(id) = shell.id_of(wb)
        {
            shell.show(id);
            // What it still runs is named first, as its × does.
            if untracked(|| wb.quick_at_work()).is_some() {
                shell.close(id);
                return;
            }
        }
        wb.quick_close_requested();
        return;
    }
    let targets = connected();
    s.daemons.replace(targets.clone());
    batch(|| {
        s.targets.set(targets.into_iter().map(|(h, _)| h).collect());
        s.error.set(None);
        s.details.set(None);
        s.show_details.set(false);
        s.phase.set(Phase::Asking);
    });
    // In the main window when it is open, else in Welcome (stage 1 of
    // `docs/design/done/welcome-back-plan.md`; always the main window from
    // 2026-12-01 to 2026-12-06).
    if !crate::shell::focus_main() {
        crate::welcome::show();
    }
}

thread_local! {
    /// The app is quitting: the main window's projects are not saved as it
    /// closes, so Recent can remember them (today's `Windows.quitting`).
    static QUITTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the app is quitting.
pub fn quitting() -> bool {
    QUITTING.with(std::cell::Cell::get)
}

type Leaving = std::pin::Pin<Box<dyn Future<Output = ()>>>;

thread_local! {
    /// What quitting waits for.
    static LEAVING: std::cell::RefCell<Vec<Leaving>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// How long quitting waits for the background program at most: it gives a
/// step 4 s to stop, and then its R a few more to end.
const LEAVE: Duration = Duration::from_secs(15);

/// Quitting waits until `done`: a project that closes, its window perhaps
/// gone by then, tells the background program first.
pub(crate) fn waits_for(done: impl Future<Output = ()> + 'static) {
    LEAVING.with_borrow_mut(|leaving| leaving.push(Box::pin(done)));
}

/// Waits for what [`waits_for`] was given, [`LEAVE`] at most.
async fn settled() {
    let leaving = LEAVING.take();
    let all = async {
        for done in leaving {
            done.await;
        }
    };
    tokio::select! {
        () = all => {}
        () = timer(LEAVE) => tracing::warn!("quitting before the background program answered"),
    }
}

async fn finish(s: &State) {
    QUITTING.with(|q| q.set(true));
    s.phase.set(Phase::Leaving);
    // Projects with a Guide or an explored table close it; the others
    // ignore this.
    for wb in open_workbenches() {
        wb.quick_close_requested();
        wb.pages_close();
    }
    settled().await;
    s.phase.set(Phase::Idle);
    desktop::quit();
}

/// The card's answers.
pub fn answer(answer: Answer) {
    let s = state();
    let phase = s.phase.get_untracked();
    if !phase.accepts(answer, !s.targets.with_untracked(Vec::is_empty)) {
        return;
    }
    if answer == Answer::Cancel {
        stop(&s);
        return;
    }
    if matches!(answer, Answer::Stop | Answer::Force)
        && let Some(host) = s.targets.get_untracked().into_iter().find(|h| {
            crate::devices::devices()
                .machine(h)
                .is_some_and(|m| m.link == welcome::Link::Connecting)
        })
    {
        s.error.set(Some(format!(
            "{} is still connecting. Wait for it, or keep it running.",
            host_label(&host)
        )));
        return;
    }
    let attempt = s.attempt.get_untracked() + 1;
    batch(|| {
        s.attempt.set(attempt);
        s.phase.set(Phase::Saving);
        s.error.set(None);
        s.details.set(None);
    });
    // The button is replaced as the card changes phase. Run the quit
    // attempt for the app's lifetime so that redraw cannot cancel it.
    Owner::detached().run(|| spawn(complete(s, attempt, answer)));
}

async fn complete(s: State, attempt: u64, answer: Answer) {
    let still_saving =
        || s.phase.get_untracked() == Phase::Saving && s.attempt.get_untracked() == attempt;
    if !still_saving() {
        return;
    }
    let open = open_workbenches();
    for wb in &open {
        if !wb.any_unsaved() {
            continue;
        }
        // A linked data file asks first, in its project: brought to the
        // front, where its card shows in the quit card's place (`card`).
        if let Some(shell) = Shell::current_shell()
            && let Some(id) = shell.id_of(wb)
        {
            shell.show(id);
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        let quit = s.clone();
        wb.save_all_asking(move |saved| {
            // Stopped as the linked card closes, so the quit card never
            // shows again between them.
            if saved == Saved::Kept
                && quit.phase.get_untracked() == Phase::Saving
                && quit.attempt.get_untracked() == attempt
            {
                stop(&quit);
            }
            let _ = tx.send(saved);
        });
        let saved = saved_within(wb, rx).await;
        if !still_saving() {
            return;
        }
        match saved {
            Saved::Written => {}
            // Cancel on a linked file's card, or Save Original refused
            // (the project says why): the quit stops, the edit unsaved.
            Saved::Kept => return stop(&s),
            Saved::Failed => return save_failed(&s),
        }
    }
    if open.iter().any(|wb| wb.any_unsaved()) {
        save_failed(&s);
        return;
    }
    if answer == Answer::Keep {
        finish(&s).await;
        return;
    }
    s.phase.set(Phase::Stopping);
    // The background program takes nothing more once it stops everything:
    // the step that runs is kept as stopped and its agent told before.
    for wb in &open {
        if wb.has_quick()
            && let Some(daemon) = wb.daemon()
        {
            wb.quick_leave();
            let told = daemon.call_in_order::<serde_json::Value>(Call::Ping);
            waits_for(async move {
                let _ = told.await;
            });
        }
    }
    settled().await;
    let daemons = s.daemons.borrow().clone();
    let mut failures = Vec::new();
    for (host, daemon) in daemons {
        let result = daemon
            .call_within::<serde_json::Value>(
                Call::StopResources {
                    force: answer == Answer::Force,
                },
                Duration::from_secs(60),
            )
            .await;
        match result {
            Ok(value) if welcome::resources_stopped(&value) => {
                if let Err(error) = daemon.stop_confirmed().await {
                    failures.push(format!(
                        "{}: resources stopped, but daemon stop was not confirmed: {error:#}",
                        target_label(&host)
                    ));
                }
            }
            Ok(value) => failures.push(format!(
                "{}: {}",
                target_label(&host),
                welcome::stop_failure(&value)
            )),
            Err(error) => failures.push(format!(
                "{}: resource stop was not confirmed: {error:#}",
                target_label(&host)
            )),
        }
    }
    if failures.is_empty() {
        finish(&s).await;
    } else {
        for wb in &open {
            wb.quick_stays();
        }
        batch(|| {
            s.phase.set(Phase::StopFailed);
            s.error
                .set(Some("Some background work could not be stopped.".into()));
            s.details.set(Some(failures.join("\n")));
        });
    }
}

/// What a project's saves said, waited for a minute at most. The time a
/// linked data file's card waits for the person does not count; writing
/// what they answered does.
async fn saved_within(wb: &Workbench, mut rx: tokio::sync::oneshot::Receiver<Saved>) -> Saved {
    let tick = Duration::from_secs(1);
    let mut waited = Duration::ZERO;
    loop {
        tokio::select! {
            result = &mut rx => return result.unwrap_or(Saved::Failed),
            _ = timer(tick) => {
                if wb.linked.asking() && !wb.saving.get_untracked() {
                    waited = Duration::ZERO;
                } else {
                    waited += tick;
                    if waited >= Duration::from_secs(60) {
                        return Saved::Failed;
                    }
                }
            }
        }
    }
}

/// The quit called off: the card closes and nothing quits.
fn stop(s: &State) {
    desktop::cancel_quit_request();
    batch(|| {
        s.phase.set(Phase::Idle);
        s.error.set(None);
        s.details.set(None);
    });
}

fn save_failed(s: &State) {
    batch(|| {
        s.phase.set(Phase::Asking);
        s.error.set(Some(
            "Some edited documents could not be saved, so nothing was stopped.".into(),
        ));
    });
}

/// The card over a window: `here` says whether this window shows it (the
/// main window when open, else Welcome). While a project's linked data
/// file card shows (quitting saves it), that card is in its place: one
/// card at a time, Escape its alone. Welcome shows the card only with no
/// main window open, and then no project, nor any linked file, is open.
pub fn card(here: impl Fn() -> bool + 'static) -> AnyElement {
    let s = state();
    let phase = s.phase;
    when(
        move || phase.get() != Phase::Idle && here() && !linked_card_shows(),
        move || card_view(&s),
    )
    .into_element()
}

/// Whether an open project's "Save changes to the original?" card shows.
fn linked_card_shows() -> bool {
    open_workbenches()
        .iter()
        .any(|wb| wb.linked.shown.with(Option::is_some))
}

fn card_view(s: &State) -> View {
    let p = palette();
    look::on_escape(|| answer(Answer::Cancel));
    on_key("enter", |_| answer(Answer::Keep));
    // Space answers Keep too.
    on_key("space", |_| answer(Answer::Keep));
    let phase = s.phase;
    let (targets, error, details, show_details) = (s.targets, s.error, s.details, s.show_details);
    // Its own value, so that a step's progress doesn't draw the buttons
    // anew; and kept while the answer runs, when the steps have stopped.
    let last = std::cell::RefCell::new(None);
    let named = computed(move || {
        if matches!(phase.get(), Phase::Asking | Phase::StopFailed) {
            last.replace(steps_after(steps_at_work()));
        }
        last.borrow().clone()
    });
    let wide = |label: &str, kind: welcome::widgets::Kind, on: bool, act: Answer| {
        welcome::widgets::enabled(
            welcome::widgets::button(label, None, kind, welcome::widgets::Size::Card)
                .w_full()
                .test_id(&format!("quit-{}", label.to_lowercase().replace(' ', "-")))
                .on_press(move || answer(act)),
            on,
        )
    };
    view()
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .bg(p.scrim)
        .on_press(|| answer(Answer::Cancel))
        // The card rises once as it opens; a new phase changes it in place.
        .child(view().rises_in().child(dynamic(move || {
            let phase_now = phase.get();
            let names: Vec<String> = targets.get().iter().map(|h| host_label(h)).collect();
            let devices = device_list(names);
            let asking = matches!(phase_now, Phase::Asking | Phase::StopFailed);
            let can_stop = phase_now == Phase::Asking && devices.is_some();
            let failed = phase_now == Phase::StopFailed && devices.is_some();
            let status = match phase_now {
                Phase::Saving => "Saving edited documents…",
                Phase::Stopping => "Stopping background work…",
                Phase::Leaving => "Quitting…",
                _ => "Quit Sandhill?",
            };
            let named = named
                .get()
                .map_or(String::new(), |named| format!(" {named}"));
            let message = match &devices {
                Some(d) => {
                    format!(
                        "Kernels, agents and jobs on {d} can keep running after Sandhill quits.{named}"
                    )
                }
                None => "Nothing is running in the background.".into(),
            };
            let mut card = view()
                .w(px(look::CARD_WIDTH))
                .max_w(relative(0.95))
                .p(px(look::CARD_PAD))
                .gap(px(look::GAP_12))
                .on_float()
                .test_id("quit-card")
                .on_press(|| {})
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(look::GAP_8))
                        .child(image(welcome::brand_icon()).size(px(40.0)).flex_none())
                        .child(
                            text(status)
                                .text_size(move || px(look::title()))
                                .line_height(look::title_line())
                                .font_weight(FontWeight::SEMIBOLD),
                        ),
                )
                .child(text(message).text_color(p.muted));
            if let Some(e) = error.get() {
                let shown = show_details.get();
                let mut block = view().gap(px(look::GAP_4)).child(text(e).text_color(p.err));
                if let Some(d) = details.get() {
                    block = block.child(
                        look::link(
                            text(if shown {
                                "Hide details"
                            } else {
                                "Show details"
                            })
                            .text_size(move || px(look::small())),
                        )
                        .test_id("quit-details")
                        .on_press(move || show_details.update(|v| *v = !*v)),
                    );
                    if shown {
                        block = block.child(
                            text(d)
                                .text_size(move || px(look::small()))
                                .text_color(p.muted),
                        );
                    }
                }
                card = card.child(block);
            }
            let mut buttons = view().gap(px(look::GAP_8)).child(wide(
                if devices.is_some() {
                    "Keep Running and Quit"
                } else {
                    "Quit"
                },
                welcome::widgets::Kind::Primary,
                asking,
                Answer::Keep,
            ));
            if failed {
                let size = welcome::widgets::Size::Card;
                buttons = buttons.child(
                    welcome::widgets::red_button("Force Stop and Quit", size, true, || {
                        answer(Answer::Force)
                    })
                    .w_full()
                    .test_id("quit-force-stop-and-quit"),
                );
            } else if devices.is_some() {
                buttons = buttons.child(wide(
                    "Stop All and Quit",
                    welcome::widgets::Kind::Plain,
                    can_stop,
                    Answer::Stop,
                ));
            }
            buttons = buttons.child(wide(
                "Cancel",
                welcome::widgets::Kind::Plain,
                phase_now.accepts(Answer::Cancel, can_stop),
                Answer::Cancel,
            ));
            card.child(buttons)
        })))
}

#[cfg(test)]
mod tests {
    use super::{Answer, Phase, device_list, every_device, steps_after};

    #[test]
    fn the_question_finds_every_connected_device_once() {
        // The list of devices links This Mac and lab; a project in the main
        // window is on lab too (its own link), another on cluster, which
        // the list hasn't linked (Connect automatically off).
        let list = vec![("local".to_string(), "list"), ("lab".to_string(), "list")];
        let projects = vec![
            ("lab".to_string(), "project"),
            ("cluster".to_string(), "project"),
            ("cluster".to_string(), "project 2"),
        ];
        assert_eq!(
            every_device(list, projects),
            [
                ("local".to_string(), "list"),
                ("lab".to_string(), "list"),
                ("cluster".to_string(), "project"),
            ]
        );
        // With Welcome never opened, only the projects' links.
        assert_eq!(
            every_device(Vec::new(), vec![("lab".to_string(), 1)]),
            [("lab".to_string(), 1)]
        );
    }

    #[test]
    fn quit_gate_rejects_stopping_before_save_or_after_a_stop_failure() {
        assert!(Phase::Asking.accepts(Answer::Stop, true));
        assert!(!Phase::Asking.accepts(Answer::Stop, false));
        for phase in [
            Phase::Idle,
            Phase::Saving,
            Phase::Stopping,
            Phase::StopFailed,
            Phase::Leaving,
        ] {
            assert!(!phase.accepts(Answer::Stop, true));
        }
        // Nothing calls it off, or answers twice, while the projects close.
        for answer in [Answer::Keep, Answer::Cancel, Answer::Force] {
            assert!(!Phase::Leaving.accepts(answer, true));
        }
        assert!(Phase::StopFailed.accepts(Answer::Keep, true));
        assert!(Phase::StopFailed.accepts(Answer::Force, true));
        assert!(!Phase::Asking.accepts(Answer::Force, true));
        assert!(!Phase::StopFailed.accepts(Answer::Force, false));
        assert!(Phase::Saving.accepts(Answer::Cancel, true));
        assert!(!Phase::Stopping.accepts(Answer::Cancel, true));
    }

    #[test]
    fn the_steps_that_run_are_named_by_what_becomes_of_them() {
        let said = |steps: &[(&str, bool)]| {
            let steps = steps.iter().map(|(step, on)| (step.to_string(), *on));
            steps_after(steps.collect()).unwrap_or_default()
        };
        let (quality, clusters) = ("Quality check in PBMC", "Clusters in Kang");
        let plot = "Making the volcano plot in de_results";
        assert_eq!(said(&[]), "");
        assert_eq!(
            said(&[(quality, true)]),
            "Quality check in PBMC goes on too."
        );
        assert_eq!(
            said(&[(plot, false)]),
            "Making the volcano plot in de_results can’t: it stops, and will need to run again."
        );
        assert_eq!(
            said(&[(quality, false), (plot, false)]),
            "Quality check in PBMC and Making the volcano plot in de_results can’t: they stop, \
             and will need to run again."
        );
        assert_eq!(
            said(&[(quality, true), (plot, false), (clusters, true)]),
            "Quality check in PBMC and Clusters in Kang go on too. Making the volcano plot in \
             de_results can’t: it stops, and will need to run again."
        );
    }

    #[test]
    fn devices_are_named_in_one_sentence() {
        assert_eq!(device_list(vec![]), None);
        assert_eq!(device_list(vec!["a".into()]).as_deref(), Some("a"));
        assert_eq!(
            device_list(vec!["a".into(), "b".into(), "c".into()]).as_deref(),
            Some("a, b and c")
        );
    }
}
