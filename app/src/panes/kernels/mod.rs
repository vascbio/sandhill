//! Kernels, as today's app has them:
//!
//! - **The running kernels** (`app/src/panes/machine.rs` `render_kernels`),
//!   in the device capsule's menu since Juanjose moved the left column's
//!   Kernels tab there (2026-11-29: "move the kernels tab in the left
//!   column to the device capsule"): the device's running kernels, read
//!   every 5 s while the menu shows. Each row names the kernel and what
//!   uses it ("· qc.ipynb, Console", another open project by its name, or
//!   "· unused"), a dot while it is busy, and a Shut down button that asks
//!   in the row first. One that didn't stop asks Try again or Force stop.
//!   "Shut down N unused sessions" ends this project's idle ones nothing
//!   open uses, after asking (other projects' only by their own rows). A click on a row shows it in its project's Console.
//! - **The document's kernel list** (`app/src/panes/kernel_menu.rs`), under
//!   the kernel capsule of a notebook or script: the installed kernels by
//!   language (R, then Python), the chosen one ticked, each with why it is
//!   recommended (Running, Used last time, Project default, Project
//!   environment, Named by notebook), a kernel that has gone named in red,
//!   and the IRkernel offers for R installations without one.

pub mod picker;

use std::collections::HashMap;
use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{Call, KernelspecInfo, SessionInfo, SessionStatus};
use serde_json::Value;

use crate::icons::{icon, picture};
use crate::look::{self, palette};
use crate::panes::import::session_label;
use crate::welcome::widgets::{Kind, Size, button};
use crate::workbench::{Session, Workbench};

/// How often the device's memory is looked at while the window is open.
const POLL: Duration = Duration::from_secs(5);
/// What `asking` holds while "Shut down the unused sessions" asks.
const UNUSED: &str = "unused";

/// The running kernels' and the kernel list's state, kept in the workbench.
#[derive(Clone)]
pub struct Kernels {
    /// Every session the daemon knows, as last listed.
    pub sessions: Signal<Vec<SessionInfo>>,
    /// The row (a session id, or UNUSED) asking to shut down.
    pub asking: Signal<Option<String>>,
    /// Kernels that didn't stop when asked, with why.
    pub failed: Signal<HashMap<String, String>>,
    /// The document's kernel list is open.
    pub menu: Signal<bool>,
    memory_watching: Signal<bool>,
}

impl Kernels {
    pub fn new() -> Self {
        Self {
            sessions: signal(Vec::new()),
            asking: signal(None),
            failed: signal(HashMap::new()),
            menu: signal(false),
            memory_watching: signal(false),
        }
    }
}

impl Default for Kernels {
    fn default() -> Self {
        Self::new()
    }
}

/// The language's icon (`look::language_icon`).
pub fn language_icon(language: &str) -> Option<&'static str> {
    match language.to_lowercase().as_str() {
        "r" => Some("lang/r"),
        "python" => Some("lang/python"),
        "bash" | "sh" | "shell" => Some("lang/shell"),
        _ => None,
    }
}

/// The groups the list shows, in order, by language.
const GROUPS: [(&str, &str); 2] = [("r", "R"), ("python", "Python")];

/// The kernels the list offers, grouped: R, then Python, then any other
/// language, each in the daemon's order. `only` keeps one language (a
/// script runs in its own).
pub fn grouped<'a>(
    kernels: &'a [KernelspecInfo],
    only: Option<&str>,
) -> Vec<(String, Vec<&'a KernelspecInfo>)> {
    let mut groups: Vec<(String, Vec<&KernelspecInfo>)> = Vec::new();
    for spec in kernels {
        if only.is_some_and(|l| !spec.language.eq_ignore_ascii_case(l)) {
            continue;
        }
        let language = spec.language.to_ascii_lowercase();
        let title = GROUPS
            .iter()
            .find(|(l, _)| *l == language)
            .map_or(spec.language.clone(), |(_, t)| t.to_string());
        match groups.iter_mut().find(|(t, _)| *t == title) {
            Some((_, list)) => list.push(spec),
            None => groups.push((title, vec![spec])),
        }
    }
    let rank = |title: &str| {
        GROUPS
            .iter()
            .position(|(_, t)| *t == title)
            .unwrap_or(GROUPS.len())
    };
    groups.sort_by_key(|(t, _)| rank(t));
    groups
}

/// One explanation per runnable spec, in the same order as recovery.
pub fn recommendation_reason(
    name: &str,
    running: bool,
    remembered: Option<&str>,
    project: Option<&str>,
    project_environment: bool,
    named: Option<&str>,
) -> Option<&'static str> {
    if running {
        Some("Running")
    } else if remembered == Some(name) {
        Some("Used last time")
    } else if project == Some(name) {
        Some("Project default")
    } else if project_environment || name.starts_with("project-") {
        Some("Project environment")
    } else if named == Some(name) {
        Some("Named by notebook")
    } else {
        None
    }
}

// ---- The running kernels --------------------------------------------------

/// Reads the daemon's sessions now.
pub fn refresh(wb: &Workbench) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let listed = daemon.call::<Vec<SessionInfo>>(Call::ListSessions);
    let k = wb.kernels_pane.clone();
    wb.task(async move {
        if let Ok(sessions) = listed.await {
            // A kernel that didn't stop is no longer offered again once it
            // has gone.
            k.failed.update(|f| {
                f.retain(|id, _| {
                    sessions
                        .iter()
                        .any(|s| &s.id == id && s.status != SessionStatus::Ended)
                })
            });
            k.sessions.set(sessions);
        }
    });
}

/// Today's warning (`app/src/panes/machine.rs`, editor-and-kernels.md).
pub const MEMORY_WARNING: &str = "Kernels are using more than 80% of this device's memory. Shut down kernels you no longer need.";

thread_local! {
    /// Per device, whether kernels were over 80% at the last look: the
    /// warning comes once per crossing, for every window together.
    static MEMORY_HIGH: std::cell::RefCell<HashMap<String, bool>> = Default::default();
}

/// Whether running kernels use more than 80% of the device's memory;
/// `None` when the daemon doesn't know the device's memory.
pub fn kernel_memory_high(
    stats: &sandhill_proto::SystemStats,
    sessions: &[SessionInfo],
) -> Option<bool> {
    let total = stats.memory.as_ref()?.total;
    if total == 0 {
        return None;
    }
    let used: u128 = stats
        .sessions
        .iter()
        .filter(|memory| {
            sessions.iter().any(|session| {
                session.id == memory.session && session.status == SessionStatus::Running
            })
        })
        .map(|memory| u128::from(memory.rss))
        .sum();
    Some(over_four_fifths(used, u128::from(total)))
}

fn over_four_fifths(used: u128, total: u128) -> bool {
    used * 5 > total * 4
}

/// Whether `high` on `host` is a new crossing above 80%.
fn crossed(host: &str, high: bool) -> bool {
    MEMORY_HIGH.with(|m| {
        let previous = m
            .borrow_mut()
            .insert(host.to_string(), high)
            .unwrap_or(false);
        high && !previous
    })
}

/// Looks at the device's memory every few seconds while the window is
/// open, warning once each time kernels go over 80% of it.
pub fn watch_memory(wb: &Workbench) {
    if wb.kernels_pane.memory_watching.get_untracked() {
        return;
    }
    wb.kernels_pane.memory_watching.set(true);
    let wb2 = wb.clone();
    wb.task(async move {
        loop {
            timer(POLL).await;
            let Some(daemon) = wb2.daemon() else {
                continue;
            };
            let Ok(sessions) = daemon.call::<Vec<SessionInfo>>(Call::ListSessions).await else {
                continue;
            };
            // The device's sessions, fresh for the Console's list too.
            wb2.kernels_pane.sessions.set(sessions.clone());
            // The device's memory only while kernels run.
            if !sessions.iter().any(|s| s.status == SessionStatus::Running) {
                crossed(&wb2.host, false);
                continue;
            }
            let Ok(stats) = daemon
                .call::<sandhill_proto::SystemStats>(Call::SystemStats { path: None })
                .await
            else {
                continue;
            };
            if let Some(high) = kernel_memory_high(&stats, &sessions)
                && crossed(&wb2.host, high)
            {
                wb2.notice.notice(MEMORY_WARNING);
            }
        }
    });
}

/// The project's kernels that are still running.
fn project_sessions(wb: &Workbench) -> Vec<SessionInfo> {
    let project = wb.project_path();
    wb.kernels_pane.sessions.with(|all| {
        all.iter()
            .filter(|s| s.status != SessionStatus::Ended && s.project == project)
            .cloned()
            .collect()
    })
}

/// What in one project's window uses a session: its shown document, and
/// its Console.
fn used_in(wb: &Workbench, session: &str) -> Vec<String> {
    let mut names = Vec::new();
    if matches!(wb.session.get(), Session::Ready(ref s) if s == session)
        && let Some(nb) = wb.notebook.get()
    {
        names.push(crate::panes::files::names::base_name(&nb.path).to_string());
    }
    if wb
        .bottom
        .console
        .kernel()
        .is_some_and(|(id, _)| id == session)
    {
        names.push("Console".into());
    } else if wb
        .bottom
        .console
        .guide_session()
        .is_some_and(|(id, _)| id == session)
    {
        names.push("Guide".into());
    }
    names
}

/// The other projects open on this window's device, in the order they
/// opened.
fn others_on_device(wb: &Workbench) -> Vec<(u64, Workbench)> {
    let Some(shell) = crate::shell::Shell::current_shell() else {
        return Vec::new();
    };
    let here = shell.id_of(wb);
    shell
        .entries
        .get()
        .into_iter()
        .filter(|e| e.host == wb.host && Some(e.id) != here)
        .filter_map(|e| shell.workbench(e.id).map(|w| (e.id, w)))
        .collect()
}

/// What uses a session (the device menu lists the whole device's): the
/// Guide's step that runs in it, this window's document and Console by name,
/// another open project on the device by the project's name. Empty: nothing
/// uses it.
pub(crate) fn used_by(wb: &Workbench, session: &str) -> Vec<String> {
    let here = wb.project_path();
    let step = crate::step_news::step_in(&crate::devices::devices(), &wb.host, session);
    let mut names = used_in(wb, session);
    for (_, other) in others_on_device(wb) {
        // The step says whose it is.
        let said = step
            .as_ref()
            .is_some_and(|step| other.project_path().as_ref() == Some(&step.project));
        if !said
            && !used_in(&other, session).is_empty()
            && let Some(name) = other.project.with(|p| p.as_ref().map(|p| p.name.clone()))
        {
            names.push(name);
        }
    }
    if let Some(step) = step {
        with_step(&mut names, step, here.as_deref());
    }
    names
}

/// "Quality check" in the place of this project's Guide (Juanjose,
/// 2026-12-23, Q1803 A), and "Quality check in PBMC" of another project's,
/// open or closed.
fn with_step(names: &mut Vec<String>, step: crate::step_news::StepIn, here: Option<&str>) {
    if here == Some(&*step.project) {
        names.retain(|name| name != "Guide");
        names.insert(0, step.words);
    } else {
        names.insert(0, format!("{} in {}", step.words, step.project_name));
    }
}

/// The open project a session belongs to, this window's first: where a
/// press on its row shows it in the Console.
fn owner(wb: &Workbench, s: &SessionInfo) -> Option<(Option<u64>, Workbench)> {
    if s.project.is_some() && s.project == wb.project_path() {
        return Some((None, wb.clone()));
    }
    others_on_device(wb)
        .into_iter()
        .find(|(_, w)| s.project.is_some() && s.project == w.project_path())
        .map(|(id, w)| (Some(id), w))
}

/// Stops sessions for good; the document using one sees its kernel stop.
pub fn shut_down(wb: &Workbench, ids: Vec<String>) {
    wb.kernels_pane.asking.set(None);
    for id in ids {
        end_kernel(wb, id, false);
    }
}

/// Asks the daemon to stop a kernel (or, `force`, makes it): it leaves the
/// list at once. One that doesn't stop comes back with Try again and Force
/// stop, and the window says so, rather than running on unseen.
fn end_kernel(wb: &Workbench, id: String, force: bool) {
    let Some(daemon) = wb.daemon() else {
        return;
    };
    let k = wb.kernels_pane.clone();
    k.sessions.update(|s| s.retain(|s| s.id != id));
    k.failed.update(|f| {
        f.remove(&id);
    });
    let session = id.clone();
    let ended = daemon.call::<Value>(if force {
        Call::ForceStop { session }
    } else {
        Call::Shutdown { session }
    });
    let wb2 = wb.clone();
    wb.task(async move {
        if let Err(err) = ended.await {
            wb2.notice.problem(if force {
                format!("Force stop failed: {err:#}")
            } else {
                "A kernel didn't stop when asked. It is still in the device menu: Try again, or Force stop."
                    .to_string()
            });
            k.failed.update(|f| {
                f.insert(id, format!("{err:#}"));
            });
        }
        refresh(&wb2);
    });
}

/// "Shut down x?" with Cancel and the red verb, in place of a row.
fn ask_row(
    title: String,
    lang: Option<&'static str>,
    labels: (&str, &str),
    ids: (&str, &str),
    cancel: Option<View>,
    no: impl Fn() + 'static,
    yes: impl Fn() + 'static,
) -> View {
    let p = palette();
    view()
        .flex_row()
        .items_center()
        .h(move || px(look::row()))
        .px(px(look::GAP_8))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        // The light neutral tint of a question in its row (the shared
        // rules; it was the error colour's).
        .bg(p.ink(look::ROW_HOVER))
        .child(
            view()
                .w(move || px(look::icon()))
                .flex_none()
                .child(lang.map(|l| picture(l, look::icon))),
        )
        .child(
            // The question reads as its row's name does: the label size.
            text(title)
                .flex_1()
                .min_w(px(0.0))
                .number_of_lines(1)
                .text_size(move || px(look::label())),
        )
        .child(cancel)
        .child(
            button(labels.0, None, Kind::Plain, Size::Row)
                .test_id(ids.0)
                .on_press(no),
        )
        .child(
            button(labels.1, None, Kind::Danger, Size::Row)
                .test_id(ids.1)
                .on_press(yes),
        )
}

/// The device's running kernels, in the device capsule's menu under its
/// Kernels heading (everything the left column's Kernels tab had; Juanjose,
/// 2026-11-29): this project's first, then the device's others, each a
/// [`kernel_row`]; a long list scrolls, about six rows showing. "No kernels
/// running" when there are none; after them, "Shut down N unused sessions"
/// for this project's idle ones nothing open uses ([`unused_sessions`]).
/// `close` closes the menu.
pub(crate) fn running(wb: &Workbench, close: Signal<bool>) -> View {
    let p = palette();
    let note = move |s: &str| {
        view()
            .flex_row()
            .items_center()
            .h(move || px(look::row()))
            .px(px(look::GAP_8))
            .child(
                text(s.to_string())
                    .text_size(move || px(look::small()))
                    .text_color(p.faint),
            )
    };
    let wb = wb.clone();
    let rows_wb = wb.clone();
    let rows = dynamic(move || {
        let wb = &rows_wb;
        let sessions = device_sessions(wb);
        let mut list = view().gap(px(look::GAP_2));
        if sessions.is_empty() {
            return list.child(note("No kernels running"));
        }
        let specs = wb.kernels.get();
        let asking = wb.kernels_pane.asking.get();
        let failed = wb.kernels_pane.failed.get();
        for s in &sessions {
            list = list.child(kernel_row(wb, s, &specs, &asking, &failed, close));
        }
        list
    });
    let unused = dynamic(move || {
        // This project's idle sessions nothing open uses, shut down
        // together; the device's others only by their own rows.
        let project = wb.project_path();
        let unused = unused_sessions(&device_sessions(&wb), project.as_deref(), |id| {
            !used_by(&wb, id).is_empty()
        });
        if unused.is_empty() {
            return None;
        }
        let n = unused.len();
        let k = wb.kernels_pane.clone();
        if k.asking.get().as_deref() == Some(UNUSED) {
            let (wb2, ids) = (wb.clone(), unused.clone());
            let escape = k.asking;
            look::on_escape(move || escape.set(None));
            return Some(ask_row(
                if n == 1 {
                    "Shut down 1 unused session?".into()
                } else {
                    format!("Shut down {n} unused sessions?")
                },
                None,
                ("Cancel", "Shut down"),
                ("ku-cancel", "ku-stop"),
                None,
                move || k.asking.set(None),
                move || shut_down(&wb2, ids.clone()),
            ));
        }
        Some(
            view()
                .flex_row()
                .items_center()
                .h(move || px(look::row()))
                .px(px(look::GAP_8))
                .gap(px(look::GAP_4))
                .rounded(px(look::CONTROL_RADIUS))
                .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
                .test_id("kernels-unused")
                .on_press(move || k.asking.set(Some(UNUSED.into())))
                .child(icon("power", look::icon, p.muted))
                .child(
                    // An action row: the label size.
                    text(if n == 1 {
                        "Shut down the unused session".to_string()
                    } else {
                        format!("Shut down {n} unused sessions")
                    })
                    .text_size(move || px(look::label()))
                    .text_color(p.muted),
                ),
        )
    });
    view()
        .gap(px(look::GAP_2))
        .test_id("kernels")
        .child(
            scroll()
                .max_h(move || px(look::row() * 6.0 + look::GAP_2 * 5.0))
                .child(rows),
        )
        .child(unused)
}

/// The sessions "Shut down N unused sessions" ends: this project's idle
/// ones (nothing running in them) that nothing open uses (`used`), as the
/// left column's Kernels tab had it (Juanjose, 2026-11-29: the sweep stops
/// only this project's idle kernels). Other projects' kernels, those kept
/// running at quit too, are left to their own rows' Shut down.
fn unused_sessions(
    sessions: &[SessionInfo],
    project: Option<&str>,
    used: impl Fn(&str) -> bool,
) -> Vec<String> {
    sessions
        .iter()
        .filter(|s| {
            s.status != SessionStatus::Ended
                && s.project.as_deref() == project
                && s.pending_runs == 0
                && !used(&s.id)
        })
        .map(|s| s.id.clone())
        .collect()
}

/// The device's sessions still running, this window's project's first.
fn device_sessions(wb: &Workbench) -> Vec<SessionInfo> {
    let project = wb.project_path();
    let mut sessions: Vec<SessionInfo> = wb.kernels_pane.sessions.with(|all| {
        all.iter()
            .filter(|s| s.status != SessionStatus::Ended)
            .cloned()
            .collect()
    });
    sessions.sort_by_key(|s| project.is_none() || s.project != project);
    sessions
}

/// One running kernel: its language, its name, a dot while it is busy,
/// what uses it, and Shut down, which asks in the row. One that didn't
/// stop asks Try again or Force stop. A press shows it in its project's
/// Console (bringing that project to the front), closing the menu; a
/// kernel of no open project has nowhere to show.
fn kernel_row(
    wb: &Workbench,
    s: &SessionInfo,
    specs: &[KernelspecInfo],
    asking: &Option<String>,
    failed: &HashMap<String, String>,
    close: Signal<bool>,
) -> View {
    let p = palette();
    let label = session_label(s, specs);
    let lang = language_icon(&s.language);
    let k = wb.kernels_pane.clone();
    if let Some(why) = failed.get(&s.id) {
        let (again, force) = ((wb.clone(), s.id.clone()), (wb.clone(), s.id.clone()));
        let (dismiss, id) = (k.failed, s.id.clone());
        let (escape, escape_id) = (k.failed, s.id.clone());
        look::on_escape(move || {
            escape.update(|f| {
                f.remove(&escape_id);
            })
        });
        // Cancel first, as every question in a row has (it had none): the
        // kernel stays, its row back to normal.
        let cancel = button("Cancel", None, Kind::Plain, Size::Row)
            .test_id("kf-cancel")
            .on_press(move || {
                dismiss.update(|f| {
                    f.remove(&id);
                })
            });
        return ask_row(
            format!("{label} didn't stop"),
            lang,
            ("Try again", "Force stop"),
            ("kf-again", "kf-force"),
            Some(cancel),
            move || end_kernel(&again.0, again.1.clone(), false),
            move || end_kernel(&force.0, force.1.clone(), true),
        )
        .tooltip(look::tip(why));
    }
    if asking.as_deref() == Some(s.id.as_str()) {
        let (wb2, id) = (wb.clone(), s.id.clone());
        let escape = k.asking;
        look::on_escape(move || escape.set(None));
        return ask_row(
            format!("Shut down {label}?"),
            lang,
            ("Cancel", "Shut down"),
            ("k-cancel", "k-stop"),
            None,
            move || k.asking.set(None),
            move || shut_down(&wb2, vec![id.clone()]),
        );
    }
    let used = used_by(wb, &s.id);
    let busy = s.pending_runs > 0;
    let ask = (k.clone(), s.id.clone());
    let mut row = view()
        .flex_row()
        .items_center()
        .h(move || px(look::row()))
        .px(px(look::GAP_8))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .test_id(&format!("kernel-row-{}", s.kernel));
    if let Some((front, pick)) = owner(wb, s) {
        let id = s.id.clone();
        row = row
            .hover(move |st| st.bg(p.ink(look::ROW_HOVER)))
            .on_press(move || {
                close.set(false);
                if let (Some(front), Some(shell)) = (front, crate::shell::Shell::current_shell()) {
                    shell.show(front);
                }
                pick.bottom.console.follow_document(&pick, id.clone());
                pick.bottom
                    .choose(&pick, crate::layout::ConsoleTab::Console);
            });
    }
    row.child(
        view()
            .w(move || px(look::icon()))
            .flex_none()
            .child(lang.map(|l| picture(l, look::icon))),
    )
    // "Python 3.12 (omicverse) · qc.ipynb": the kernel, then what uses
    // it; those give way first.
    .child(
        view()
            .flex_row()
            .items_center()
            .flex_1()
            .min_w(px(0.0))
            .gap(px(look::GAP_4))
            .child(
                text(label)
                    .flex_none()
                    .text_size(move || px(look::label()))
                    .text_color(if used.is_empty() { p.muted } else { p.text }),
            )
            .child(busy.then(|| look::motion::running_dot(look::GAP_6)))
            .child(
                text(if used.is_empty() {
                    "· unused".to_string()
                } else {
                    format!("· {}", used.join(", "))
                })
                .flex_1()
                .min_w(px(0.0))
                .number_of_lines(1)
                .text_size(move || px(look::small()))
                .text_color(p.faint),
            ),
    )
    .child(
        look::icon_button("power", false, || false)
            .test_id(&format!("kernel-stop-{}", s.kernel))
            .tooltip(look::tip("Shut down this session"))
            .on_press(move || ask.0.asking.set(Some(ask.1.clone()))),
    )
}

// ---- The document's kernel list ------------------------------------------

/// The kernel list, under the capsule `anchor`, while it is open.
pub fn picker(wb: &Workbench, anchor: ElementRef) -> AnyElement {
    let open = wb.kernels_pane.menu;
    let wb = wb.clone();
    when(
        move || open.get(),
        move || {
            on_key("escape", move |_| open.set(false));
            overlay()
                .anchor(&anchor)
                .placement(Placement::Bottom)
                .align(Align::Start)
                .offset(px(look::GAP_2))
                .on_press_outside(move |_: &Point<Points>| open.set(false))
                .child(list(&wb))
        },
    )
    .into_element()
}

/// Opens or closes the kernel list (the capsule's press): the running
/// kernels and the IRkernel offers are read again as it opens.
pub fn toggle(wb: &Workbench) {
    let open = !wb.kernels_pane.menu.get_untracked();
    wb.kernels_pane.menu.set(open);
    if open {
        refresh(wb);
        crate::panes::packages::irkernel::load(wb);
    }
}

fn list(wb: &Workbench) -> View {
    let wb = wb.clone();
    let body = dynamic(move || {
        let Some(nb) = wb.notebook.get() else {
            return view();
        };
        let chosen = wb.document_kernel();
        let specs = wb.kernels.get();
        // A script offers only kernels for its language.
        let only = (nb.format == crate::notebook::Format::Script)
            .then(|| nb.language.clone())
            .flatten();
        let mut rows = view().gap(px(look::GAP_2));
        let mut any = false;
        if let Some(name) = chosen.as_deref()
            && let Some(reason) = wb.kernel_unavailable(name)
        {
            any = true;
            rows = rows.child(picker::unavailable(name, &reason));
        }
        let remembered = wb.remembered_kernel(&nb.path);
        let project = wb.project.with(|pr| pr.as_ref().map(|pr| pr.path.clone()));
        let sessions = wb.kernels_pane.sessions.get();
        let live = matches!(wb.session.get(), Session::Ready(_));
        let setup = wb.setup.get();
        let mut found = false;
        for (title, group) in grouped(&specs, only.as_deref()) {
            rows = rows.child(picker::heading(
                &title,
                group.first().map(|s| s.language.as_str()),
                !any,
            ));
            any = true;
            found = true;
            for spec in group {
                let picked = chosen.as_deref() == Some(spec.name.as_str());
                let project_default = setup.as_ref().and_then(|s| {
                    match spec.language.to_ascii_lowercase().as_str() {
                        "r" => s.settings.r.clone(),
                        "python" => s.settings.python.clone(),
                        _ => None,
                    }
                });
                let project_environment = setup.as_ref().is_some_and(|s| {
                    s.found
                        .iter()
                        .any(|f| f.kernel.as_deref() == Some(spec.name.as_str()))
                });
                let running = (picked && live)
                    || sessions.iter().any(|s| {
                        s.kernel == spec.name
                            && s.status != SessionStatus::Ended
                            && s.project == project
                    });
                let reason = recommendation_reason(
                    &spec.name,
                    running,
                    remembered.as_deref(),
                    project_default.as_deref(),
                    project_environment,
                    nb.kernel.as_deref(),
                );
                let (choose, name) = (wb.clone(), spec.name.clone());
                // "Python (omicverse)" already names its environment.
                let env = spec
                    .env
                    .clone()
                    .filter(|env| !spec.display_name.contains(env.as_str()));
                rows = rows.child(picker::row(
                    picker::Row {
                        language: spec.language.clone(),
                        name: spec.display_name.clone(),
                        note: reason.map(str::to_string),
                        detail: env,
                        picked,
                        test_id: format!("doc-kernel-{}", spec.name),
                        ..Default::default()
                    },
                    move || {
                        choose.kernels_pane.menu.set(false);
                        choose.choose_kernel(name.clone());
                    },
                ));
            }
        }
        // R installations without a kernel: IRkernel offered for each.
        let offers = wb.packages.irkernel.list.get();
        if !offers.is_empty() && only.as_deref().is_none_or(|l| l.eq_ignore_ascii_case("r")) {
            if any {
                rows = rows.child(look::menu_separator());
            }
            found = true;
            for offer in offers {
                rows = rows.child(irkernel_offer(&wb, offer, move |w| {
                    w.kernels_pane.menu.set(false)
                }));
            }
        }
        if !found {
            let close = wb.kernels_pane.menu;
            rows = rows.child(picker::empty(&wb.host, move || close.set(false)));
        }
        rows
    });
    picker::surface()
        .test_id("kernel-menu")
        .on_press(|| {})
        .child(scroll().max_h(px(420.0 - 2.0 * look::GAP_6)).child(body))
}

/// "Install IRkernel for R x.y…" for an R without it (the pickers and
/// project settings), closing the list with `close` first.
pub fn irkernel_offer(
    wb: &Workbench,
    offer: sandhill_proto::RWithoutIrkernel,
    close: impl Fn(&Workbench) + 'static,
) -> View {
    use crate::panes::packages::irkernel::{ask_install, r_name, r_place};
    let ask = wb.clone();
    picker::action(
        "add",
        format!("Install IRkernel for {}…", r_name(&offer)),
        Some(r_place(&offer)),
        "doc-kernel-irkernel",
        move || {
            close(&ask);
            ask_install(&ask, offer.clone());
        },
    )
}

/// The check aid's commands (`src/checks.rs`):
///
/// - `kernels-refresh`, `kernels-list` (log the project's running kernels);
/// - `kernels-ask ID|unused`, `kernels-cancel`, `kernels-stop ID`;
/// - `kernel-menu` (the document's kernel list, open or closed),
///   `kernel-choose NAME`, `kernel-doc` (log the document's kernel).
pub(crate) fn checks(
    wb: &Workbench,
    command: &str,
    arg: &str,
) -> Option<Result<Option<String>, String>> {
    let run = || -> Result<Option<String>, String> {
        match command {
            "kernels-refresh" => refresh(wb),
            "kernels-list" => {
                let list = untracked(|| project_sessions(wb))
                    .iter()
                    .map(|s| format!("{} {}", s.id, s.kernel))
                    .collect::<Vec<_>>();
                return Ok(Some(format!("kernels-list: {}", list.join(" | "))));
            }
            "kernels-ask" => wb.kernels_pane.asking.set(Some(arg.to_string())),
            "kernels-cancel" => wb.kernels_pane.asking.set(None),
            "kernels-stop" => shut_down(wb, vec![arg.to_string()]),
            "kernel-menu" => toggle(wb),
            "kernel-choose" => wb.choose_kernel(arg.to_string()),
            "kernel-doc" => {
                return Ok(Some(format!(
                    "kernel-doc: {}",
                    untracked(|| wb.document_kernel()).unwrap_or_else(|| "none".into())
                )));
            }
            _ => return Err(format!("unknown command {command:?}")),
        }
        Ok(None)
    };
    (command.starts_with("kernels-") || command.starts_with("kernel-")).then(run)
}

#[cfg(test)]
mod tests {
    use super::{grouped, recommendation_reason, unused_sessions, with_step};
    use sandhill_proto::{KernelspecInfo, SessionInfo, SessionStatus};

    fn session(id: &str, project: Option<&str>, pending_runs: u32) -> SessionInfo {
        SessionInfo {
            id: id.into(),
            kernel: "python3".into(),
            language: "python".into(),
            cwd: "/".into(),
            pid: None,
            status: SessionStatus::Running,
            created_ms: 0,
            ended_ms: None,
            last_seq: 0,
            project: project.map(str::to_string),
            pending_runs,
            language_version: None,
            guide: false,
            used: false,
        }
    }

    #[test]
    fn the_unused_sweep_counts_only_this_projects_idle_kernels() {
        // Juanjose, 2026-11-29: "Shut down unused sessions" stops only this
        // project's idle kernels, as the Kernels tab did.
        let mut ended = session("ended", Some("/p/pbmc"), 0);
        ended.status = SessionStatus::Ended;
        let sessions = [
            session("idle", Some("/p/pbmc"), 0),
            session("busy", Some("/p/pbmc"), 2),
            session("console", Some("/p/pbmc"), 0),
            ended,
            // Another project's, open or kept running at quit: safe.
            session("other", Some("/p/atac"), 0),
            session("nowhere", None, 0),
        ];
        let used = |id: &str| id == "console";
        assert_eq!(unused_sessions(&sessions, Some("/p/pbmc"), used), ["idle"]);
        assert_eq!(unused_sessions(&sessions, Some("/p/atac"), used), ["other"]);
        assert!(unused_sessions(&sessions, Some("/p/rnaseq"), used).is_empty());
    }

    #[test]
    fn a_running_step_is_named_beside_its_kernel() {
        let step = |project: &str| crate::step_news::StepIn {
            words: "Quality check".into(),
            project: project.into(),
            project_name: "PBMC".into(),
        };
        let row = |names: &[&str], project: &str| {
            let mut names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
            with_step(&mut names, step(project), Some("/p/pbmc"));
            names.join(", ")
        };
        assert_eq!(row(&["Guide"], "/p/pbmc"), "Quality check");
        assert_eq!(row(&["Console"], "/p/pbmc"), "Quality check, Console");
        // Another project's, open or closed.
        assert_eq!(row(&[], "/p/other"), "Quality check in PBMC");
    }

    fn spec(name: &str, language: &str) -> KernelspecInfo {
        KernelspecInfo {
            name: name.into(),
            display_name: name.into(),
            language: language.into(),
            env: None,
            version: None,
            engine: None,
        }
    }

    #[test]
    fn lists_r_kernels_then_python_environments() {
        let specs = [
            spec("python3", "python"),
            spec("ir", "R"),
            spec("julia", "julia"),
            spec("conda-env-x-py", "python"),
        ];
        let groups = grouped(&specs, None);
        let titles: Vec<&str> = groups.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(titles, ["R", "Python", "julia"]);
        assert_eq!(groups[1].1.len(), 2);
        assert_eq!(grouped(&specs, Some("r")).len(), 1);
    }

    #[test]
    fn recommendation_reasons_follow_recovery_precedence() {
        assert_eq!(
            recommendation_reason("a", true, Some("a"), Some("a"), true, Some("a")),
            Some("Running")
        );
        assert_eq!(
            recommendation_reason("a", false, Some("a"), Some("a"), false, None),
            Some("Used last time")
        );
        assert_eq!(
            recommendation_reason("a", false, None, Some("a"), false, None),
            Some("Project default")
        );
        assert_eq!(
            recommendation_reason("project-x", false, None, None, false, None),
            Some("Project environment")
        );
        assert_eq!(
            recommendation_reason("a", false, None, None, false, Some("a")),
            Some("Named by notebook")
        );
        assert_eq!(
            recommendation_reason("a", false, None, None, false, None),
            None
        );
    }
}

#[cfg(test)]
mod memory_tests {
    use super::{crossed, over_four_fifths};

    #[test]
    fn kernels_over_four_fifths_warn_once_per_crossing() {
        assert!(over_four_fifths(81, 100));
        assert!(!over_four_fifths(80, 100));
        assert!(crossed("t", true));
        assert!(!crossed("t", true));
        assert!(!crossed("t", false));
        assert!(crossed("t", true));
    }
}
