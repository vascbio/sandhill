//! Kernels, as today's app has them:
//!
//! - **The Kernels tab** (`app/src/panes/machine.rs` `render_kernels`): the
//!   project's running kernels, read every 5 s while the tab shows. Each
//!   row names the kernel and what uses it ("· qc.ipynb, Console", or
//!   "· unused"), a dot while it is busy, and a Shut down button that asks
//!   in the row first. One that didn't stop asks Try again or Force stop.
//!   "Shut down N unused sessions" ends the idle ones nothing uses, after
//!   asking. A click on a row shows it in the Console. (Today's memory
//!   column fills only while the device menu measures the machine, which
//!   Sandhill's device menu doesn't do yet, so it isn't shown.)
//! - **The document's kernel list** (`app/src/panes/kernel_menu.rs`), under
//!   the kernel capsule of a notebook or script: the installed kernels by
//!   language (R, then Python), the chosen one ticked, each with why it is
//!   recommended (Running, Used last time, Project default, Project
//!   environment, Named by notebook), a kernel that has gone named in red,
//!   and the IRkernel offers for R installations without one.

use std::collections::HashMap;
use std::time::Duration;

use nsh_core::prelude::*;
use sandhill_proto::{Call, KernelspecInfo, SessionInfo, SessionStatus};
use serde_json::Value;

use crate::icons::{icon, picture};
use crate::look::{self, palette};
use crate::panes::import::session_label;
use crate::welcome::widgets::{Kind, Size, button};
use crate::workbench::{Link, Session, Workbench};

/// How often the running kernels are read while the tab shows.
const POLL: Duration = Duration::from_secs(5);
/// What `asking` holds while "Shut down the unused sessions" asks.
const UNUSED: &str = "unused";

/// The Kernels tab's and the kernel list's state, kept in the workbench.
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
    watching: Signal<bool>,
    memory_watching: Signal<bool>,
}

impl Kernels {
    pub fn new() -> Self {
        Self {
            sessions: signal(Vec::new()),
            asking: signal(None),
            failed: signal(HashMap::new()),
            menu: signal(false),
            watching: signal(false),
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

// ---- The Kernels tab ------------------------------------------------------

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

/// Reads the sessions every few seconds while the Kernels tab shows.
fn watch(wb: &Workbench) {
    if wb.kernels_pane.watching.get_untracked() {
        return;
    }
    wb.kernels_pane.watching.set(true);
    let wb2 = wb.clone();
    wb.task(async move {
        loop {
            let l = wb2.layout;
            let shown = l.top_tab.get_untracked() == crate::layout::TopTab::Kernels
                && l.visible(crate::layout::Panel::LeftTop)
                && !l.collapsed(crate::layout::Panel::LeftTop);
            if shown {
                refresh(&wb2);
            }
            timer(POLL).await;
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

/// What uses a session: the open document, and the Console.
fn used_by(wb: &Workbench, session: &str) -> Vec<String> {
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
    }
    names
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
                "A kernel didn't stop when asked. It is still in Kernels: Try again, or Force stop."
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
                .w(px(look::ICON))
                .flex_none()
                .child(lang.map(|l| picture(l, look::ICON))),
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

/// The Kernels tab's body.
pub fn pane(wb: &Workbench) -> View {
    watch(wb);
    refresh(wb);
    let p = palette();
    let wb = wb.clone();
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
    view().flex_1().child(
        scroll().flex_1().child(
            view()
                .pt(px(look::strip() + look::PANE_PAD_Y))
                .pb(px(look::PANE_PAD_Y))
                .px(px(look::GAP_4))
                .test_id("kernels")
                .child(dynamic(move || {
                    if !matches!(wb.link.get(), Link::Ready) {
                        return view().child(note("Not connected"));
                    }
                    if wb.project.with(Option::is_none) {
                        return view().child(note("Open a project to see its kernels"));
                    }
                    let sessions = project_sessions(&wb);
                    let mut list = view();
                    if sessions.is_empty() {
                        list = list.child(note("No kernels running"));
                    }
                    let specs = wb.kernels.get();
                    let asking = wb.kernels_pane.asking.get();
                    let failed = wb.kernels_pane.failed.get();
                    for s in &sessions {
                        list = list.child(kernel_row(&wb, s, &specs, &asking, &failed));
                    }
                    // The idle sessions nothing uses, shut down together.
                    let unused: Vec<String> = sessions
                        .iter()
                        .filter(|s| s.pending_runs == 0 && used_by(&wb, &s.id).is_empty())
                        .map(|s| s.id.clone())
                        .collect();
                    if !unused.is_empty() {
                        let n = unused.len();
                        let k = wb.kernels_pane.clone();
                        if asking.as_deref() == Some(UNUSED) {
                            let (wb2, ids) = (wb.clone(), unused.clone());
                            let escape = k.asking;
                            look::on_escape(move || escape.set(None));
                            list = list.child(ask_row(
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
                        } else {
                            list = list.child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .h(move || px(look::row()))
                                    .px(px(look::GAP_8))
                                    .gap(px(look::GAP_4))
                                    .rounded(px(look::CONTROL_RADIUS))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
                                    .test_id("kernels-unused")
                                    .on_press(move || k.asking.set(Some(UNUSED.into())))
                                    .child(icon("delete", look::ICON, p.muted))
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
                            );
                        }
                    }
                    list
                })),
        ),
    )
}

fn kernel_row(
    wb: &Workbench,
    s: &SessionInfo,
    specs: &[KernelspecInfo],
    asking: &Option<String>,
    failed: &HashMap<String, String>,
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
    let (pick, id) = (wb.clone(), s.id.clone());
    let ask = (k.clone(), s.id.clone());
    view()
        .flex_row()
        .items_center()
        .h(move || px(look::row()))
        .px(px(look::GAP_8))
        .gap(px(look::GAP_4))
        .rounded(px(look::CONTROL_RADIUS))
        .cursor_pointer()
        .hover(move |st| st.bg(p.ink(look::ROW_HOVER)))
        .test_id(&format!("kernel-row-{}", s.kernel))
        .on_press(move || {
            pick.bottom.console.follow_document(&pick, id.clone());
            pick.bottom
                .choose(&pick, crate::layout::ConsoleTab::Console);
        })
        .child(
            view()
                .w(px(look::ICON))
                .flex_none()
                .child(lang.map(|l| picture(l, look::ICON))),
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
                .child(busy.then(|| look::dot(p.busy).size(px(6.0))))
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
            look::icon_button("delete", false, || false)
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
    let p = palette();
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
            rows = rows.child(
                view()
                    .px(px(look::GAP_8))
                    .py(px(look::GAP_4))
                    .child(text(name.to_string()).text_color(p.err))
                    .child(text(reason).text_color(p.faint)),
            );
        }
        let remembered = wb.remembered_kernel(&nb.path);
        let project = wb.project.with(|pr| pr.as_ref().map(|pr| pr.path.clone()));
        let sessions = wb.kernels_pane.sessions.get();
        let live = matches!(wb.session.get(), Session::Ready(_));
        let setup = wb.setup.get();
        for (title, group) in grouped(&specs, only.as_deref()) {
            // A group's name: small, semibold, muted (the shared rules).
            rows = rows.child(look::menu_heading(&title).pt(px(if any {
                look::GAP_8
            } else {
                look::GAP_2
            })));
            any = true;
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
                let env = spec
                    .env
                    .clone()
                    .filter(|env| !spec.display_name.contains(env.as_str()));
                rows = rows.child(
                    // A menu row (the shared rules): the language's mark,
                    // the kernel, the picked one tinted and ticked at the
                    // right, neutrally.
                    view()
                        .flex_row()
                        .items_center()
                        .min_h(move || px(look::menu_row_h()))
                        .px(px(look::GAP_6))
                        .gap(px(look::GAP_6))
                        .rounded(px(look::CONTROL_RADIUS))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
                        .style_when(move || picked, move |s| s.bg(p.ink(look::MENU_TINT)))
                        .test_id(&format!("doc-kernel-{}", spec.name))
                        .on_press(move || {
                            choose.kernels_pane.menu.set(false);
                            choose.choose_kernel(name.clone());
                        })
                        .child(language_icon(&spec.language).map(|l| picture(l, look::ICON)))
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(
                                    view()
                                        .flex_row()
                                        .gap(px(look::GAP_8))
                                        .child(text(spec.display_name.clone()))
                                        .child(reason.map(|r| text(r).text_color(p.muted))),
                                )
                                // "Python (omicverse)" already names its
                                // environment.
                                .child(env.map(|e| {
                                    text(e)
                                        .text_size(move || px(look::small()))
                                        .text_color(p.faint)
                                        .number_of_lines(1)
                                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                                })),
                        )
                        .child(picked.then(|| icon("check", look::ICON, p.text))),
                );
            }
        }
        // R installations without a kernel: IRkernel offered for each.
        let offers = wb.packages.irkernel.list.get();
        if !offers.is_empty() && only.as_deref().is_none_or(|l| l.eq_ignore_ascii_case("r")) {
            if any {
                rows = rows.child(look::menu_separator());
            }
            any = true;
            for offer in offers {
                let (ask, picked) = (wb.clone(), offer.clone());
                rows = rows.child(
                    view()
                        .flex_row()
                        .items_center()
                        .min_h(move || px(look::menu_row_h()))
                        .px(px(look::GAP_6))
                        .gap(px(look::GAP_6))
                        .rounded(px(look::CONTROL_RADIUS))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.ink(look::MENU_TINT)))
                        .test_id("doc-kernel-irkernel")
                        .on_press(move || {
                            ask.kernels_pane.menu.set(false);
                            crate::panes::packages::irkernel::ask_install(&ask, picked.clone());
                        })
                        .child(icon("add", look::ICON, p.muted))
                        .child(
                            view()
                                .min_w(px(0.0))
                                .child(text(format!(
                                    "Install IRkernel for {}…",
                                    crate::panes::packages::irkernel::r_name(&offer)
                                )))
                                .child(
                                    text(crate::panes::packages::irkernel::r_place(&offer))
                                        .text_color(p.faint)
                                        .number_of_lines(1)
                                        .text_overflow(nsh_core::EllipsizeMode::Tail),
                                ),
                        ),
                );
            }
        }
        if !any {
            rows = rows.child(
                view()
                    .px(px(look::GAP_8))
                    .py(px(look::GAP_4))
                    .child(text("No kernels found").text_color(p.faint)),
            );
        }
        rows
    });
    look::menu()
        .min_w(px(240.0))
        .max_w(px(420.0))
        .test_id("kernel-menu")
        .on_press(|| {})
        .child(scroll().max_h(px(420.0 - 2.0 * look::GAP_6)).child(body))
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
    use super::{grouped, recommendation_reason};
    use sandhill_proto::KernelspecInfo;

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
