//! Recent and a device's page: project rows, their menu, pins, icons,
//! Remove from Recent and Delete Folder… asked in the row
//! (`app/src/welcome/start_screen/projects.rs`).

use std::collections::BTreeSet;

use nsh_core::prelude::*;

use crate::welcome::widgets::Tip as _;
use sandhill_proto::{Call, GuideCardWaits, ProjectInfo, SessionStatus};

use super::widgets::{self, Kind, Size, wp};
use super::{
    Dialog, Link, Menu, Page, Welcome, Work, agent_counts, base_name, connected_summary,
    connection_text, device_icon, host_label, kernel_counts, opened_ago, prefs, project_work,
};
use crate::icons::{icon, picture};
use crate::look::{self, motion::Eases as _};
use crate::step_news::cards::Cards;
use crate::step_news::{self, Run, Runs};

/// How many projects Recent lists under Opened before.
const RECENTLY: usize = 8;

/// A project's icon on `host`: the one chosen for it, else the project
/// folder's (Juanjose, 2026-11-14).
pub fn project_icon(host: &str, path: &str) -> String {
    prefs::project_icon(host, path).unwrap_or_else(|| "folders/project".into())
}

/// A project as Recent lists it.
#[derive(Clone)]
struct Entry {
    host: String,
    path: String,
    name: String,
    opened_ms: i64,
    exists: bool,
    open: bool,
    /// What runs there, for the quiet state words.
    work: Work,
    /// Its last run of a Guide's step: one that goes on, or how it ended.
    run: Option<Run>,
    /// What an agent waits for there.
    card: Option<GuideCardWaits>,
    /// Its full pipeline's job runs now.
    pipeline: bool,
    pinned: bool,
    /// Open at the last quit on a server Sandhill was uninstalled from (or
    /// one under maintenance), so not reopened (question 445 of
    /// `docs/design/done/welcome-to-main-window-plan.md`): listed though its
    /// device isn't connected, and a press opens the server's page.
    away: bool,
}

impl Welcome {
    /// The running kernels a device lists for a project.
    pub fn project_kernel_ids(&self, host: &str, path: &str) -> Vec<String> {
        self.machine(host)
            .map(|m| {
                m.sessions
                    .iter()
                    .filter(|s| {
                        s.status != SessionStatus::Ended && s.project.as_deref() == Some(path)
                    })
                    .map(|s| s.id.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether `path` is the device's home folder or holds it: never
    /// offered for deleting (the daemon refuses it too).
    fn holds_home(&self, host: &str, path: &str) -> bool {
        self.machine(host)
            .and_then(|m| m.home)
            .is_none_or(|home| std::path::Path::new(&home).starts_with(path))
    }

    fn open_window_of(&self, host: &str, path: &str) -> Option<crate::workbench::Workbench> {
        self.projects_open()
            .into_iter()
            .find(|(_, h, p)| h == host && p == path)
            .map(|(wb, ..)| wb)
    }

    /// Closes a project in the main window. With unsaved changes it
    /// doesn't: the main window comes forward on it with its save question,
    /// and Welcome says why (closing asks, as today's does). Whether it
    /// closed (or wasn't open).
    fn close_window_of(&self, host: &str, path: &str) -> bool {
        self.close_window_then(host, path, || {})
    }

    /// [`Self::close_window_of`], then `after` once it has closed: at once,
    /// or when the main window's close question is answered (today's
    /// `ask_close_tab_then`).
    fn close_window_then(&self, host: &str, path: &str, after: impl FnOnce() + 'static) -> bool {
        let Some(wb) = self.open_window_of(host, path) else {
            after();
            return true;
        };
        let dirty = wb.any_unsaved();
        let closed = crate::shell::close_project_then(&wb, after);
        if !closed {
            // The main window asks (unsaved files or running kernels).
            if let Some(window) = wb.window.borrow().clone() {
                window.focus();
            }
            if dirty {
                self.problem.set(Some(format!(
                    "{} has unsaved changes. Save or discard them in the main window first.",
                    base_name(path)
                )));
            }
        }
        closed
    }

    fn forget_project(&self, host: String, path: String, generation: u64) {
        let Some(daemon) = self.daemon(&host) else {
            return;
        };
        let forgotten =
            daemon.call::<serde_json::Value>(Call::ForgetProject { path: path.clone() });
        let w = self.clone();
        self.task(async move {
            match forgotten.await {
                Ok(_) => w.set_pin(&host, &path, false),
                Err(err) => w.report(
                    generation,
                    format!("Could not remove {path} from Recent: {err:#}"),
                ),
            }
            w.fetch(host);
        });
    }

    /// Removes a project from the list; an open one is closed first, after
    /// asking.
    pub fn ask_forget_project(&self, host: String, path: String) {
        self.problem.set(None);
        let generation = self.problem_generation();
        if self.open_window_of(&host, &path).is_none() {
            self.forget_project(host, path, generation);
            return;
        }
        let name = base_name(&path).to_string();
        let w = self.clone();
        self.task(async move {
            let answer = nsh_base::alert_dialog()
                .title(format!("Close {name} and remove it from the list?"))
                .description(
                    "It is open. Closing saves its files; you choose what happens to its kernels.",
                )
                .action("close", "Close and Remove")
                .cancel("cancel", "Cancel")
                .show()
                .await;
            if answer.ok().and_then(|a| a.action).as_deref() == Some("close") {
                let (forget, h, p) = (w.clone(), host.clone(), path.clone());
                w.close_window_then(&host, &path, move || {
                    forget.forget_project(h, p, generation);
                });
            }
        });
    }

    /// Asks before stopping a project's kernels: their variables are lost.
    pub fn ask_stop_kernels(&self, host: String, path: String) {
        let ids = self.project_kernel_ids(&host, &path);
        if ids.is_empty() {
            return;
        }
        let name = base_name(&path).to_string();
        let what = if ids.len() == 1 {
            "1 kernel".to_string()
        } else {
            format!("{} kernels", ids.len())
        };
        let w = self.clone();
        self.task(async move {
            let answer = nsh_base::alert_dialog()
                .title(format!("Stop {what} in {name}?"))
                .description("Variables in them are lost. Agents keep running.")
                .destructive("stop", "Stop Kernels")
                .cancel("cancel", "Cancel")
                .show()
                .await;
            if answer.ok().and_then(|a| a.action).as_deref() != Some("stop") {
                return;
            }
            let Some(daemon) = w.daemon(&host) else {
                return;
            };
            for session in ids {
                let _ = daemon
                    .call::<serde_json::Value>(Call::Shutdown { session })
                    .await;
            }
            w.fetch(host);
        });
    }

    /// Deletes a project's folder after the user said so in its row: an
    /// open one is closed first, then the folder goes to the device's Trash
    /// and the project leaves the list.
    pub fn delete_project(&self, host: String, path: String) {
        self.deleting.set(None);
        self.problem.set(None);
        let generation = self.problem_generation();
        let (w, h, p) = (self.clone(), host.clone(), path.clone());
        self.close_window_then(&host, &path, move || w.trash_project(h, p, generation));
    }

    /// Delete Folder…'s second half, once the project has closed: the
    /// folder to the device's Trash, and off the list.
    fn trash_project(&self, host: String, path: String, generation: u64) {
        let Some(daemon) = self.daemon(&host) else {
            return;
        };
        let deleted = daemon.call::<sandhill_proto::Deleted>(Call::DeletePath {
            path: path.clone(),
            trash: true,
        });
        let w = self.clone();
        self.task(async move {
            match deleted.await {
                Ok(_) => {
                    if host == sandhill_link::LOCAL {
                        prefs::forget_quick_session(&path);
                    }
                    w.forget_project(host, path, generation);
                }
                Err(err) => w.report(generation, format!("Could not delete {path}: {err:#}")),
            }
        });
    }

    pub fn show_project_menu(&self, host: String, path: String, at: Point<Points>) {
        self.menu.set(Some(Menu::Project { host, path, at }));
    }

    fn reveal_project(&self, path: String) {
        self.menu.set(None);
        let w = self.clone();
        let generation = w.problem_generation();
        self.task(async move {
            if let Err(err) = reveal_path(std::path::PathBuf::from(path)).await {
                w.report(generation, format!("Could not show it in Finder: {err}"));
            }
        });
    }

    /// Opens a project from its row: its window when open, else a new one.
    pub fn open_row(&self, host: String, path: String) {
        if let Some(wb) = self.open_window_of(&host, &path) {
            super::open_project_window(&wb.host, &path);
        } else {
            self.open_projects_at(host, vec![path]);
        }
    }
}

// ---- Rows ----------------------------------------------------------------

/// A button in a row (the one icon button), shown while the pointer is
/// on the row (always, when `shown`); `picked` in the text colour (a
/// pinned star).
pub(crate) fn row_button(name: &str, picked: bool, shown: bool, tip: &str) -> View {
    let b = look::picked_icon_button(name, false, move || picked).tip(tip.to_string());
    if shown {
        b
    } else {
        b.opacity(0.0).group_hover(|s| s.opacity(1.0))
    }
}

/// A row's × (the one close button), shown while the pointer is on the
/// row, and always when `shown` (its folder is gone).
pub(crate) fn row_close(shown: bool, tip: &str) -> View {
    let b = look::close_button().tip(tip.to_string());
    if shown {
        b
    } else {
        b.opacity(0.0).group_hover(|s| s.opacity(1.0))
    }
}

/// The quiet state words at a row's right (idea C): Folder not found,
/// what runs there ("Codex waiting for you", with the waiting mark;
/// "Checking cell quality · 2m 10s"; "R running"), how a Guide's step ended,
/// Open, or when it was opened.
fn status(
    exists: bool,
    open: bool,
    work: &Work,
    run: Option<&Run>,
    card: Option<&GuideCardWaits>,
    opened_ms: i64,
    pipeline: Option<(String, bool)>,
) -> View {
    let p = wp();
    let State {
        words,
        waiting,
        since_ms,
    } = state_words(exists, open, work, run, card, opened_ms, pipeline);
    let color = if exists { p.muted } else { p.warn };
    view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_4))
        .flex_shrink_0()
        .test_id("project-state")
        .child(waiting.then(|| look::dot(p.warn)))
        .child(
            view()
                .flex_row()
                .child(widgets::small(words, color))
                .child(since_ms.map(|since| {
                    look::motion::time_since(move || Some(since), |t| format!(" · {t}"))
                        .text_size(move || px(look::small()))
                        .text_color(color)
                })),
        )
}

/// A row's quiet state words.
#[derive(Debug, PartialEq)]
struct State {
    words: String,
    /// The waiting mark goes before them.
    waiting: bool,
    /// A Guide's step runs since then: its time goes after them.
    since_ms: Option<i64>,
}

/// [`status`]'s words: who waits for the user first, then what runs, and
/// how a step ended until its project is opened (Juanjose, 2026-12-23,
/// Q1803 A).
fn state_words(
    exists: bool,
    open: bool,
    work: &Work,
    run: Option<&Run>,
    card: Option<&GuideCardWaits>,
    opened_ms: i64,
    pipeline: Option<(String, bool)>,
) -> State {
    let state = |words: String, waiting: bool| State {
        words,
        waiting,
        since_ms: None,
    };
    if !exists {
        return state("Folder not found".into(), false);
    }
    // An approved step goes on by itself in a project that is open.
    if let Some(card) = card.filter(|card| !card.approved || !open) {
        // Its agent waits for this; what else is at work goes after it.
        let mut others = work.clone();
        others.agents.retain(|(name, _)| *name != card.author.agent);
        let run = run.filter(|run| run.goes_on());
        let rest = state_words(exists, true, &others, run, None, opened_ms, None);
        let mut words = step_news::words::waits(card);
        if run.is_some() || !others.is_empty() {
            words = format!("{words} · {}", rest.words);
        }
        return State {
            words,
            waiting: true,
            since_ms: rest.since_ms,
        };
    }
    let going = run.filter(|run| run.goes_on());
    let counts = |words: &str| {
        ["Counting:", "Full pipeline:", "Finding peaks:"]
            .iter()
            .any(|start| words.starts_with(start))
    };
    let pipeline = match pipeline {
        Some((words, waiting)) if going.is_none() && counts(&words) => {
            return state(words, waiting);
        }
        other => other,
    };
    if let Some(run) = going {
        // Its own R or Python isn't among the work: the step says it.
        let mut words = work.words();
        if !words.is_empty() {
            words.push_str(" · ");
        }
        words.push_str(&step_news::words::going(&run.news));
        return State {
            words,
            waiting: work.waiting(),
            since_ms: Some(run.since_ms),
        };
    }
    let ended = run.filter(|_| !open && !work.waiting());
    if let Some(run) = ended
        && let Some(end) = &run.news.end
    {
        let (mut words, waiting) = step_news::words::ended(&run.news, end);
        // An agent goes on there; the step's R ends with it.
        let agents = Work {
            languages: Vec::new(),
            agents: work.agents.clone(),
        };
        if !agents.is_empty() {
            words = format!("{words} · {}", agents.words());
        }
        return state(words, waiting);
    }
    if let Some((words, waiting)) = pipeline {
        state(words, waiting)
    } else if !work.is_empty() {
        state(work.words(), work.waiting())
    } else if open {
        state("Open".into(), false)
    } else {
        state(opened_ago(opened_ms, chrono::Local::now()), false)
    }
}

/// "Delete gbm?" in the row, with Cancel before the red Delete (the rule
/// for one item).
fn delete_confirm(w: &Welcome, host: &str, path: &str) -> Option<View> {
    if w.deleting.get().as_ref() != Some(&(host.to_string(), path.to_string())) {
        return None;
    }
    let p = wp();
    let mut detail = if host == sandhill_link::LOCAL {
        "It goes to the Trash, with everything in it.".to_string()
    } else {
        format!(
            "It goes to the Trash on {}, with everything in it.",
            host_label(host)
        )
    };
    // A run of several experiments: the analyses made from it keep their
    // counts (`docs/design/experiment-groups-plan.md`, section 5).
    match w.recent_reads_run(host, path).1 {
        0 => {}
        1 => detail.push_str(" The experiment’s analysis keeps its counts."),
        n => detail.push_str(&format!(
            " The {n} experiments’ analyses keep their counts."
        )),
    }
    let (cancel, delete) = (w.clone(), w.clone());
    let (host, path) = (host.to_string(), path.to_string());
    let escape = cancel.clone();
    look::on_escape(move || escape.deleting.set(None));
    Some(
        view()
            .flex_row()
            .items_center()
            .px(px(look::PANE_PAD_X))
            .pb(px(look::PANE_PAD_Y))
            .gap(px(look::GAP_8))
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(text(format!("Delete {}?", base_name(&path))))
                    .child(widgets::small(detail, p.muted)),
            )
            .child(
                widgets::button("Cancel", None, Kind::Plain, Size::Card)
                    .on_press(move || cancel.deleting.set(None)),
            )
            .child(
                widgets::red_button("Delete", Size::Card, true, move || {
                    delete.delete_project(host.clone(), path.clone())
                })
                .test_id("project-delete"),
            ),
    )
}

/// One project row: icon, name over device and path (or path alone on a
/// device's page), status, pin, ⋯ and ×.
fn project_row(w: &Welcome, e: Entry, on_device_page: bool, last: bool) -> View {
    let p = wp();
    let name_color = if e.exists { p.text } else { p.muted };
    let lead = if e.exists || !on_device_page {
        view()
            .size(move || px(look::icon()))
            .flex_shrink_0()
            .child(picture(&project_icon(&e.host, &e.path), look::icon))
    } else {
        view()
            .size(move || px(look::icon()))
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(p.muted)
            .rounded(px(look::CONTROL_RADIUS))
            .child(icon("folder", look::icon_small, p.muted))
    };
    let mut under = view()
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .gap(px(look::GAP_4));
    if !on_device_page {
        under = under
            .child(icon(device_icon(&e.host), look::icon_small, p.muted))
            .child(widgets::small(host_label(&e.host), p.muted).flex_shrink_0());
    }
    under = under.child(
        widgets::line(e.path.clone())
            .text_size(move || px(look::small()))
            .text_color(p.muted)
            .font_family(look::mono_family)
            .min_w(px(0.0)),
    );
    let (pin_w, more_w, forget_w, menu_w, open_w) =
        (w.clone(), w.clone(), w.clone(), w.clone(), w.clone());
    let (pin_host, pin_path, pinned) = (e.host.clone(), e.path.clone(), e.pinned);
    let (more_host, more_path) = (e.host.clone(), e.path.clone());
    let (forget_host, forget_path) = (e.host.clone(), e.path.clone());
    let (menu_host, menu_path) = (e.host.clone(), e.path.clone());
    let (open_host, open_path, exists) = (e.host.clone(), e.path.clone(), e.exists);
    let pin = row_button(
        if pinned { "star.filled" } else { "star" },
        pinned,
        pinned,
        if pinned {
            "Unpin project"
        } else {
            "Pin to Projects"
        },
    )
    .test_id(&format!("pin-{}", e.path))
    .on_press(move || pin_w.set_pin(&pin_host, &pin_path, !pinned));
    let more = row_button("more", false, false, "More")
        .test_id(&format!("more-{}", e.path))
        .on_press(move |ev: &PressEvent| {
            more_w.show_project_menu(more_host.clone(), more_path.clone(), ev.page_position)
        });
    let forget = row_close(!e.exists, "Remove from this list")
        .test_id(&format!("forget-{}", e.path))
        .on_press(move || forget_w.ask_forget_project(forget_host.clone(), forget_path.clone()));
    let mut row = view()
        .flex_row()
        .items_center()
        .group()
        .relative()
        .w_full()
        .min_h(move || px(look::row()))
        .px(px(look::PANE_PAD_X))
        .py(px(look::PANE_PAD_Y))
        .gap(px(look::GAP_8))
        .rounded(px(look::CONTROL_RADIUS))
        .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
        .active(|s| s.opacity(0.8))
        .test_id(&format!("project-{}", e.path))
        .child(lead)
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(look::GAP_2))
                .child(
                    // A row's leading name: medium (the Text design).
                    widgets::line(e.name.clone())
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(name_color),
                )
                .child(under),
        )
        .child(if e.away {
            // Its device isn't connected (question 445).
            view()
                .flex_shrink_0()
                .test_id("project-state")
                .child(widgets::small("Not connected", p.muted))
        } else {
            status(
                e.exists,
                e.open,
                &e.work,
                e.run.as_ref(),
                e.card.as_ref(),
                e.opened_ms,
                w.recent_cell_reads(&e.host, &e.path)
                    .or_else(|| w.pipeline_line(&e.host, &e.path, e.pipeline)),
            )
        });
    if e.away {
        // On a server left alone: a press opens the server's page, where
        // Connect installs Sandhill there again; never a connection by
        // itself. Its star, ⋯ and × need the server's link.
        let host = e.host.clone();
        row = row
            // Room for the ⋯, star and × the other rows keep, so the
            // words line up with theirs.
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .flex_none()
                    .gap(px(look::GAP_8))
                    .opacity(0.0)
                    .accessibility_elements_hidden(|| true)
                    .child(look::picked_icon_button("more", false, || false))
                    .child(look::picked_icon_button("star", false, || false))
                    .child(look::close_button()),
            )
            .on_press(move || super::show_device(&host));
    } else {
        // Today's order: on Recent, ⋯ then the star; on a device's page,
        // the star then ⋯.
        row = if on_device_page {
            row.child(pin).child(more)
        } else {
            row.child(more).child(pin)
        };
        row = row
            .child(forget)
            .on_context_menu(move |ev: &ContextMenuEvent| {
                menu_w.show_project_menu(menu_host.clone(), menu_path.clone(), ev.page_position)
            })
            .on_press(move || {
                if exists || !on_device_page {
                    open_w.open_row(open_host.clone(), open_path.clone());
                }
            });
    }
    let confirm = delete_confirm(w, &e.host, &e.path);
    let rule = (!last).then(|| {
        view()
            .absolute()
            .bottom(px(0.0))
            .left(move || px(look::PANE_PAD_X + look::icon() + look::GAP_8))
            .right(px(look::PANE_PAD_X))
            .h(px(1.0))
            .bg(widgets::box_line())
    });
    view()
        .w_full()
        .relative()
        .child(row)
        .child(confirm)
        .child(rule)
}

// ---- Recent ----------------------------------------------------------------

/// Recent's groups, in the order they show: the tables explored first, then
/// pinned projects from every connected device, those open, those with live
/// kernels, agents or a pipeline, then the newest few opened before. Each
/// project once, in the first group that has it; those open at the last
/// quit first in their groups.
#[derive(Clone, Default)]
pub(crate) struct RecentGroups {
    /// Explored tables' folders on this Mac, kept in Sandhill's settings.
    pub tables: Vec<String>,
    pinned: Vec<Entry>,
    open: Vec<Entry>,
    running: Vec<Entry>,
    before: Vec<Entry>,
    /// Projects with kernels or agents running, on every connected device.
    running_count: usize,
    /// How many projects are open in the main window.
    open_count: usize,
    /// Devices not connected, whose projects aren't listed.
    pub unconnected: usize,
    /// Some projects of devices not connected are listed all the same:
    /// those open at the last quit on a server left alone (question 445).
    pub some_listed: bool,
}

impl RecentGroups {
    /// The groups with their titles, each non-empty one.
    fn groups(self) -> Vec<(&'static str, Vec<Entry>)> {
        [
            ("Pinned", self.pinned),
            ("Open", self.open),
            ("Running", self.running),
            ("Opened before", self.before),
        ]
        .into_iter()
        .filter(|(_, rows)| !rows.is_empty())
        .collect()
    }

    /// Nothing to list at all.
    pub fn is_empty(&self) -> bool {
        self.tables.is_empty()
            && self.pinned.is_empty()
            && self.open.is_empty()
            && self.running.is_empty()
            && self.before.is_empty()
    }

    /// The line under "Recent": "2 open · 1 running · 1 pinned · 1 table
    /// explored", or what will show.
    pub fn summary(&self) -> String {
        let mut summary = Vec::new();
        if self.open_count > 0 {
            summary.push(format!("{} open", self.open_count));
        }
        if self.running_count > 0 {
            summary.push(format!("{} running", self.running_count));
        }
        if !self.pinned.is_empty() {
            summary.push(format!("{} pinned", self.pinned.len()));
        }
        match self.tables.len() {
            0 => {}
            1 => summary.push("1 table explored".into()),
            n => summary.push(format!("{n} tables explored")),
        }
        if summary.is_empty() {
            "Nothing open, running, pinned or explored yet".to_string()
        } else {
            summary.join(" · ")
        }
    }

    /// The rows' (host, folder), group by group, for the tests.
    #[cfg(test)]
    pub fn listed(&self) -> Vec<(&'static str, Vec<(String, String)>)> {
        self.clone()
            .groups()
            .into_iter()
            .map(|(title, rows)| (title, rows.into_iter().map(|e| (e.host, e.path)).collect()))
            .collect()
    }
}

/// Recent's groups ([`RecentGroups`]) from what each device in `hosts`
/// lists (`machines`), the projects `open` in the main window, the pins,
/// the tables `explored` on this Mac and the projects open at the last
/// quit. Those on a server `blocked` (Sandhill was uninstalled from it, or
/// it is under maintenance) and not connected come first in Opened before,
/// listed though their device isn't (question 445).
#[allow(clippy::too_many_arguments)]
pub(crate) fn recent_groups(
    hosts: &[String],
    machines: &std::collections::HashMap<String, super::Machine>,
    open: &[(String, String)],
    pins_all: &prefs::ProjectPins,
    explored: &[String],
    last_open: &[prefs::Place],
    runs: &Runs,
    cards: &Cards,
    blocked: &dyn Fn(&str) -> bool,
) -> RecentGroups {
    let run_of = |host: &str, path: &str| runs.get(&(host.to_owned(), path.to_owned())).cloned();
    let card_of = |host: &str, path: &str| cards.get(&(host.to_owned(), path.to_owned())).cloned();
    let explored_here =
        |host: &str, path: &str| host == sandhill_link::LOCAL && explored.iter().any(|e| e == path);
    let mut pinned: Vec<Entry> = Vec::new();
    let mut running: Vec<Entry> = Vec::new();
    let mut recently: Vec<Entry> = Vec::new();
    let mut away: Vec<Entry> = Vec::new();
    let mut kernels_total = 0;
    let mut unconnected = 0;
    for host in hosts {
        let Some(machine) = machines.get(host).filter(|m| m.ready()) else {
            unconnected += 1;
            if host != sandhill_link::LOCAL && blocked(host) {
                for place in last_open.iter().filter(|p| p.host == *host) {
                    if !away.iter().any(|e| e.path == place.path) {
                        away.push(Entry {
                            host: host.clone(),
                            path: place.path.clone(),
                            name: match base_name(&place.path) {
                                "" => host_label(host),
                                name => name.to_string(),
                            },
                            opened_ms: 0,
                            exists: true,
                            open: false,
                            work: Work::default(),
                            run: None,
                            card: None,
                            pipeline: false,
                            pinned: false,
                            away: true,
                        });
                    }
                }
            }
            continue;
        };
        let counts = kernel_counts(&machine.sessions);
        let agents = agent_counts(&machine.terminals);
        let at_work = step_news::sessions_at_work(runs, host);
        let work = project_work(&machine.sessions, &machine.terminals, &at_work);
        let pipelines = super::pipeline_jobs(&machine.terminals);
        let steps: BTreeSet<String> = runs
            .iter()
            .filter(|((on, _), run)| on == host && run.goes_on())
            .map(|((_, project), _)| project.clone())
            .collect();
        kernels_total += counts
            .keys()
            .chain(agents.keys())
            .chain(&steps)
            .collect::<BTreeSet<_>>()
            .len();
        let recent: &[ProjectInfo] = match &machine.recent {
            Some(Ok(recent)) => recent,
            _ => &[],
        };
        let pins = pins_all.get(host);
        let entry = |path: &str| {
            let info = recent.iter().find(|r| r.path == path);
            Entry {
                host: host.clone(),
                path: path.to_string(),
                name: info.map_or_else(|| base_name(path).to_string(), |i| i.name.clone()),
                opened_ms: info.map_or(0, |i| i.opened_ms),
                exists: info.is_none_or(|i| i.exists),
                open: open.iter().any(|(h, op)| h == host && op == path),
                work: work.get(path).cloned().unwrap_or_default(),
                run: run_of(host, path),
                card: card_of(host, path),
                pipeline: pipelines.contains(path),
                pinned: pins.is_some_and(|pins| pins.contains(path)),
                away: false,
            }
        };
        pinned.extend(
            recent
                .iter()
                .filter(|r| pins.is_some_and(|pins| pins.contains(&r.path)))
                .map(|r| entry(&r.path)),
        );
        let busy: BTreeSet<&String> = counts
            .keys()
            .chain(agents.keys())
            .chain(pipelines.iter())
            .chain(&steps)
            .collect();
        running.extend(
            busy.into_iter()
                .map(|path| entry(path))
                .filter(|e| !e.pinned && !e.open),
        );
        recently.extend(
            recent
                .iter()
                .filter(|r| !pins.is_some_and(|pins| pins.contains(&r.path)))
                .map(|r| entry(&r.path)),
        );
    }
    pinned.retain(|e| !explored_here(&e.host, &e.path));
    running.retain(|e| !explored_here(&e.host, &e.path));
    pinned.sort_by_key(|e| std::cmp::Reverse(e.opened_ms));
    let open_rows: Vec<Entry> = open
        .iter()
        .filter(|(h, path)| !pinned.iter().any(|e| e.host == *h && e.path == *path))
        .map(|(h, path)| {
            let machine = machines.get(h);
            let info = machine
                .and_then(|m| m.recent.as_ref())
                .and_then(|r| r.as_ref().ok())
                .and_then(|r| r.iter().find(|i| i.path == *path));
            Entry {
                host: h.clone(),
                path: path.clone(),
                name: info.map_or_else(
                    || match base_name(path) {
                        "" => host_label(h),
                        name => name.to_string(),
                    },
                    |i| i.name.clone(),
                ),
                opened_ms: info.map_or(0, |i| i.opened_ms),
                exists: info.is_none_or(|i| i.exists),
                open: true,
                work: machine
                    .and_then(|m| {
                        let at_work = step_news::sessions_at_work(runs, h);
                        project_work(&m.sessions, &m.terminals, &at_work).remove(path)
                    })
                    .unwrap_or_default(),
                run: run_of(h, path),
                card: card_of(h, path),
                pipeline: machine
                    .is_some_and(|m| super::pipeline_jobs(&m.terminals).contains(path)),
                pinned: false,
                away: false,
            }
        })
        .filter(|e| !explored_here(&e.host, &e.path))
        .collect();
    recently.retain(|e| {
        !e.open
            && !explored_here(&e.host, &e.path)
            && !running.iter().any(|r| r.host == e.host && r.path == e.path)
            && !open_rows
                .iter()
                .any(|o| o.host == e.host && o.path == e.path)
    });
    let was_open = |e: &Entry| {
        last_open
            .iter()
            .any(|p| p.host == e.host && p.path == e.path)
    };
    let recent_limit = RECENTLY.max(recently.iter().filter(|e| was_open(e)).count());
    pinned.sort_by_key(|e| !was_open(e));
    running.sort_by_key(|e| !was_open(e));
    recently.sort_by_key(|e| (!was_open(e), std::cmp::Reverse(e.opened_ms)));
    // One whose step has ended or whose agent waits stays, however long ago
    // it was opened.
    let mut place = 0;
    recently.retain(|e| {
        place += 1;
        place <= recent_limit || e.run.is_some() || e.card.is_some()
    });
    // Open at the last quit, on a server left alone: first.
    let some_listed = !away.is_empty();
    recently.splice(0..0, away);
    RecentGroups {
        tables: explored.to_vec(),
        pinned,
        open: open_rows,
        running,
        before: recently,
        running_count: kernels_total,
        open_count: open.len(),
        unconnected,
        some_listed,
    }
}

/// Recent's groups now, from the app's list of devices (tracked).
pub(crate) fn recent_now(w: &Welcome) -> RecentGroups {
    let _ = w.tick.get();
    let open = w.open.get();
    let pins = w.pinned.get();
    let machines = w.machines.get();
    let runs = w.runs.get();
    let cards = w.cards.get();
    recent_groups(
        &w.hosts(),
        &machines,
        &open,
        &pins,
        &prefs::quick_sessions(),
        crate::last_open_projects(),
        &runs,
        &cards,
        &|host| w.resources.blocked(host),
    )
}

/// Recent: pinned projects from every connected device, then those open,
/// then those with live kernels or agents, then the newest few opened
/// before ([`recent_groups`]). An empty list offers the next steps.
pub fn recent_page(w: &Welcome) -> AnyElement {
    let p = wp();
    let groups = recent_now(w);
    let summary = groups.summary();
    let empty = groups.is_empty();
    let unconnected = groups.unconnected;
    let groups_listed = groups.some_listed;
    let mut column = view()
        .w_full()
        .gap(px(look::GAP_12))
        .child(widgets::page_head("Recent", summary));
    // Explored tables are listed first (`quick_recent`).
    column = column.child(crate::quick::welcome::recent(w));
    for (title, rows) in groups.groups() {
        let count = rows.len();
        let mut list = widgets::list_box().test_id(&format!(
            "recent-group-{}",
            title.to_lowercase().replace(' ', "-")
        ));
        for (i, entry) in rows.into_iter().enumerate() {
            list = list.child(project_row(w, entry, false, i + 1 == count));
        }
        column = column.child(
            view()
                .gap(px(look::GAP_6))
                .child(widgets::group_title(title))
                .child(list),
        );
    }
    if empty {
        // What is missing, what will show, and the next step (idea D).
        let (start, open) = (w.clone(), w.clone());
        column = column.child(
            look::empty_state(
                "Nothing here yet",
                "Tables you explore, and projects you open, pin or run, show here.",
                vec![
                    widgets::button(
                        "Start an Analysis",
                        Some("plan"),
                        Kind::Primary,
                        Size::Welcome,
                    )
                    .test_id("recent-start-analysis")
                    .on_press(move || start.show_page(Page::Analysis))
                    .into_element(),
                    widgets::button("Open Folder…", Some("folder"), Kind::Plain, Size::Welcome)
                        .test_id("recent-open-folder")
                        .on_press(move || open.pick_folder(sandhill_link::LOCAL.to_string()))
                        .into_element(),
                ],
            )
            .test_id("recent-empty"),
        );
    }
    if let Some(line) = unconnected_line(unconnected, groups_listed) {
        column = column.child(widgets::small(line, p.muted).test_id("recent-unconnected"));
    }
    column.into_element()
}

/// The line under Recent's rows about devices that aren't connected:
/// "Other projects on …" once some of theirs are listed all the same
/// (Juanjose, 2026-12-01, question 450 of
/// `docs/design/done/welcome-to-main-window-plan.md`). None with every
/// device connected.
pub(crate) fn unconnected_line(unconnected: usize, some_listed: bool) -> Option<String> {
    let other = if some_listed {
        "Other projects"
    } else {
        "Projects"
    };
    match unconnected {
        0 => None,
        1 => Some(format!(
            "{other} on 1 device that isn't connected are not shown."
        )),
        n => Some(format!(
            "{other} on {n} devices that aren't connected are not shown."
        )),
    }
}

// ---- A device's page -------------------------------------------------------

/// The selected device: its state, Connect automatically, and its recent
/// projects, pinned first (`host_projects`).
pub fn device_page(w: &Welcome) -> AnyElement {
    let p = wp();
    let _ = w.tick.get();
    let _ = w.open.get();
    let host = w.selected_host.get();
    let machine = w.machine(&host);
    let link = machine.as_ref().map(|m| m.link.clone());
    let local = host == sandhill_link::LOCAL;
    let removed = prefs::server_uninstalled(&host);
    let connected = link == Some(Link::Ready);
    let failed = matches!(link, Some(Link::Failed(_)));
    let subtitle = if connected {
        let projects = machine
            .as_ref()
            .and_then(|m| m.recent.as_ref())
            .and_then(|r| r.as_ref().ok())
            .map(Vec::len);
        let kernels = machine.as_ref().map_or(0, |m| {
            m.sessions
                .iter()
                .filter(|s| s.status != SessionStatus::Ended)
                .count()
        });
        connected_summary(projects, kernels)
    } else if removed && !matches!(link, Some(Link::Connecting | Link::Failed(_))) {
        "Use Connect to install Sandhill on this server again.".into()
    } else {
        connection_text(link.as_ref())
    };
    let mut title = view()
        .flex_row()
        .items_center()
        .w_full()
        .gap(px(look::GAP_12))
        .child(
            text(host_label(&host))
                .flex_1()
                .min_w(px(0.0))
                .text_size(move || px(look::page_title()))
                .line_height(look::page_title_line())
                .font_weight(FontWeight::BOLD),
        );
    if !local {
        title = title.child(super::devices::connection_button(
            w,
            &host,
            if removed && failed {
                "Try Again"
            } else if failed {
                "Reconnect"
            } else {
                "Connect"
            },
        ));
    }
    let mut state = view().gap(px(look::GAP_6)).child(title).child(
        text(subtitle)
            .text_size(move || px(look::label()))
            .text_color(if failed { p.err } else { p.muted }),
    );
    // What this connection works without, and why (Q707).
    if connected
        && let Some(line) = machine
            .as_ref()
            .and_then(|m| super::missing_line(&m.missing))
    {
        state = state.child(
            text(line)
                .test_id("device-missing")
                .text_size(move || px(look::label()))
                .text_color(p.warn),
        );
    }
    let mut column = view().w_full().gap(px(look::GAP_12)).child(state);
    if !local {
        let auto = w.clone();
        let auto_host = host.clone();
        let on = !removed && super::auto_connect_host(&host, &w.auto_connect.get());
        column = column.child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .min_h(move || px(look::row()))
                .gap(px(look::GAP_12))
                .child(text("Connect automatically"))
                .child(
                    widgets::switch(on, !removed, "Connect automatically", move |on| {
                        auto.set_auto_connect(&auto_host, on)
                    })
                    .test_id("auto-connect"),
                ),
        );
    }
    if !connected {
        let connecting = link == Some(Link::Connecting);
        return column
            .child(
                text(if connecting {
                    "Connecting to this device…"
                } else {
                    "Connect to see this device’s projects. Kernels and other work on the server keep running while Sandhill is disconnected."
                })
                .py(px(24.0))
                .text_color(p.muted),
            )
            .into_element();
    }
    let pins = w.pinned.get();
    let body: View = match machine.as_ref().and_then(|m| m.recent.clone()) {
        None => widgets::note("Loading projects…"),
        Some(Err(err)) => widgets::note(err),
        Some(Ok(recent)) if recent.is_empty() => {
            widgets::note("No projects yet. Open a folder with your analysis to start one.")
        }
        Some(Ok(recent)) => {
            let machine = machine.clone().expect("connected");
            let runs = w.runs.get();
            let in_window = w.open.get();
            let at_work = step_news::sessions_at_work(&runs, &host);
            let work = project_work(&machine.sessions, &machine.terminals, &at_work);
            let pipelines = super::pipeline_jobs(&machine.terminals);
            let ordered = pinned_order(&recent, pins.get(&host));
            let count = ordered.len();
            let mut list = view().w_full();
            for (i, project) in ordered.into_iter().enumerate() {
                let entry = Entry {
                    host: host.clone(),
                    path: project.path.clone(),
                    name: project.name.clone(),
                    opened_ms: project.opened_ms,
                    exists: project.exists,
                    open: false,
                    card: w
                        .cards
                        .with(|cards| cards.get(&(host.clone(), project.path.clone())).cloned()),
                    run: {
                        let at = (host.clone(), project.path.clone());
                        let run = runs.get(&at).cloned();
                        run.filter(|run| run.goes_on() || !in_window.contains(&at))
                    },
                    work: work.get(&project.path).cloned().unwrap_or_default(),
                    pipeline: pipelines.contains(&project.path),
                    pinned: pins
                        .get(&host)
                        .is_some_and(|pins| pins.contains(&project.path)),
                    away: false,
                };
                list = list.child(project_row(w, entry, true, i + 1 == count));
            }
            list
        }
    };
    let open = w.clone();
    let open_host = host.clone();
    column
        .child(widgets::list_box().child(body))
        // Its icon lines up with the project icons above.
        .child(
            view()
                .flex_row()
                .items_center()
                .w_full()
                .pl(px(look::GAP_2))
                .gap(px(look::GAP_8))
                .child(
                    widgets::button("Open Folder…", Some("folder"), Kind::Plain, Size::Welcome)
                        .test_id("open-folder")
                        .on_press(move || open.pick_folder(open_host.clone())),
                )
                .child(local.then(|| widgets::small("or drag folders here from Finder", p.muted))),
        )
        .into_element()
}

fn pinned_order<'a>(
    recent: &'a [ProjectInfo],
    pins: Option<&BTreeSet<String>>,
) -> Vec<&'a ProjectInfo> {
    let mut projects: Vec<_> = recent.iter().collect();
    projects.sort_by_key(|project| {
        (
            !pins.is_some_and(|pins| pins.contains(&project.path)),
            std::cmp::Reverse(project.opened_ms),
        )
    });
    projects
}

// ---- The project menu and the icon chooser ---------------------------------

/// A project row's menu (its ⋯ button, or a right-click). Actions that
/// don't apply are dimmed.
pub fn project_menu(w: &Welcome, host: String, path: String, at: Point<Points>) -> AnyElement {
    let open = w.open_window_of(&host, &path).is_some();
    let kernels = w.project_kernel_ids(&host, &path);
    let exists = w
        .machine(&host)
        .and_then(|m| m.recent)
        .and_then(|r| r.ok())
        .and_then(|r| r.into_iter().find(|p| p.path == path))
        .is_none_or(|p| p.exists);
    // A project with kernels running stays under Running until they stop.
    let can_forget = kernels.is_empty();
    let can_delete = exists && can_forget && !w.holds_home(&host, &path);
    let hp = || (w.clone(), host.clone(), path.clone());
    let (stop, close, icon_c, forget, delete) = (hp(), hp(), hp(), hp(), hp());
    // Save All saves every open document with unsaved changes.
    let unsaved = w.open_window_of(&host, &path).filter(|wb| wb.any_unsaved());
    let save_menu = w.clone();
    let mut items = vec![
        widgets::menu_item(
            "doc.save-all",
            "Save All Files",
            unsaved.is_some(),
            move || {
                save_menu.menu.set(None);
                if let Some(wb) = &unsaved {
                    wb.save_all_then(|_| {});
                }
            },
        ),
        widgets::menu_item("stop", "Stop All Kernels", !kernels.is_empty(), move || {
            stop.0.menu.set(None);
            stop.0.ask_stop_kernels(stop.1.clone(), stop.2.clone());
        }),
        widgets::menu_item("close", "Close Project", open, move || {
            close.0.menu.set(None);
            close.0.close_window_of(&close.1, &close.2);
        }),
        widgets::menu_separator(),
        widgets::menu_item("edit.compose", "Change Icon…", true, move || {
            batch(|| {
                icon_c.0.menu.set(None);
                icon_c
                    .0
                    .dialog
                    .set(Some(Dialog::Icon(icon_c.1.clone(), icon_c.2.clone())));
            });
        }),
    ];
    // An experiment's analysis: the run it was counted in, while it is
    // there (`docs/design/experiment-groups-plan.md`, section 5).
    if let (Some(run), _) = w.recent_reads_run(&host, &path) {
        let (open_run, host) = (w.clone(), host.clone());
        items.push(widgets::menu_item(
            "folder",
            "Open the Run",
            true,
            move || {
                open_run.menu.set(None);
                open_run.open_row(host.clone(), run.clone());
            },
        ));
    }
    if host == sandhill_link::LOCAL {
        let reveal = w.clone();
        let path = path.clone();
        items.push(widgets::menu_item(
            "folder",
            "Reveal in Finder",
            exists,
            move || {
                reveal.reveal_project(path.clone());
            },
        ));
    }
    items.push(widgets::menu_item(
        "close",
        "Remove from Recent",
        can_forget,
        move || {
            forget.0.menu.set(None);
            forget
                .0
                .ask_forget_project(forget.1.clone(), forget.2.clone());
        },
    ));
    if can_delete {
        items.push(widgets::menu_item(
            "delete",
            "Delete Folder…",
            true,
            move || {
                batch(|| {
                    delete.0.menu.set(None);
                    delete
                        .0
                        .deleting
                        .set(Some((delete.1.clone(), delete.2.clone())));
                });
            },
        ));
    }
    let close_menu = w.clone();
    widgets::popup_menu(at, items, move || close_menu.menu.set(None))
}

/// Change Icon…: every built-in folder and file icon; the project folder
/// is not changed.
pub fn icon_dialog(w: &Welcome, host: String, path: String) -> AnyElement {
    let p = wp();
    let chosen = prefs::project_icon(&host, &path);
    let mut grid = view().flex_row().flex_wrap().gap(px(look::GAP_6));
    for icon_path in crate::icons::project_icon_choices() {
        let on = chosen.as_deref() == Some(icon_path.as_str());
        let tip = icon_path
            .rsplit('/')
            .next()
            .unwrap_or(&icon_path)
            .replace('-', " ");
        let set = (w.clone(), host.clone(), path.clone(), icon_path.clone());
        let mut cell = view()
            .size(px(40.0))
            .items_center()
            .justify_center()
            .rounded(px(look::CONTROL_RADIUS))
            .border_1()
            .border_color(move || if on { look::accent_mark() } else { p.line })
            .tip(tip)
            .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
            .eases_colors(look::motion::PRESS_MS)
            .child(picture(&icon_path, look::icon_card))
            .on_press(move || {
                prefs::save_project_icon(&set.1, &set.2, Some(&set.3));
                set.0.close_dialog();
                set.0.bump();
            });
        // KokonutUI's picked card: a point of ink and a faint tint
        // (Juanjose, 2026-12-18, Q1490 A).
        if on {
            cell = cell.bg(p.ink(look::controls::PICKED_TINT));
        }
        grid = grid.child(cell);
    }
    let reset = (w.clone(), host.clone(), path.clone());
    let (cancel, close) = (w.clone(), w.clone());
    let card = view()
        .child(widgets::dialog_title(format!("Icon for {}", base_name(&path))))
        .child(
            text("Shown for this project in Sandhill on this Mac. The project folder is not changed.")
                .text_color(p.muted),
        )
        .child(scroll().max_h(px(360.0)).child(grid))
        .child(widgets::dialog_buttons(vec![
            widgets::button("Use Default", None, Kind::Plain, Size::Card).on_press(move || {
                prefs::save_project_icon(&reset.1, &reset.2, None);
                reset.0.close_dialog();
                reset.0.bump();
            }),
            widgets::button("Cancel", None, Kind::Plain, Size::Card)
                .on_press(move || cancel.close_dialog()),
        ]));
    widgets::dialog(card, move || close.close_dialog())
}

#[cfg(test)]
mod tests {
    use super::{RECENTLY, RecentGroups, Run, Work, pinned_order, recent_groups, state_words};

    #[test]
    fn the_line_says_other_projects_once_some_of_those_devices_are_listed() {
        assert_eq!(super::unconnected_line(0, false), None);
        assert_eq!(
            super::unconnected_line(1, false).as_deref(),
            Some("Projects on 1 device that isn't connected are not shown.")
        );
        assert_eq!(
            super::unconnected_line(2, false).as_deref(),
            Some("Projects on 2 devices that aren't connected are not shown.")
        );
        assert_eq!(
            super::unconnected_line(1, true).as_deref(),
            Some("Other projects on 1 device that isn't connected are not shown.")
        );
        assert_eq!(
            super::unconnected_line(2, true).as_deref(),
            Some("Other projects on 2 devices that aren't connected are not shown.")
        );
    }

    #[test]
    fn the_last_quits_projects_on_a_server_left_alone_come_first() {
        use crate::devices::{Link, Machine};
        let info = |path: &str, opened_ms: i64| sandhill_proto::ProjectInfo {
            path: path.into(),
            real_path: None,
            name: path.trim_start_matches('/').into(),
            opened_ms,
            exists: true,
            state: serde_json::Value::Null,
            trusted: true,
        };
        let mut here = Machine::new(Link::Ready, 1);
        here.recent = Some(Ok(vec![info("/a", 3), info("/b", 2)]));
        let machines: std::collections::HashMap<String, Machine> =
            [("local".to_string(), here)].into();
        let place = |host: &str, path: &str| crate::welcome::prefs::Place {
            host: host.into(),
            path: path.into(),
        };
        // cluster: Sandhill was uninstalled from it; hpc: not connected, but
        // not left alone (it would connect when chosen).
        let last = [
            place("local", "/a"),
            place("cluster", "/srv/rnaseq"),
            place("hpc", "/srv/atlas"),
            place("cluster", "/srv/rnaseq"),
            place("cluster", "/srv/atac"),
        ];
        let hosts = ["local", "cluster", "hpc"].map(String::from);
        let groups = recent_groups(
            &hosts,
            &machines,
            &[],
            &Default::default(),
            &[],
            &last,
            &Default::default(),
            &Default::default(),
            &|h| h == "cluster",
        );
        let at = |host: &str, path: &str| (host.to_string(), path.to_string());
        assert_eq!(
            groups.listed(),
            [(
                "Opened before",
                vec![
                    at("cluster", "/srv/rnaseq"),
                    at("cluster", "/srv/atac"),
                    at("local", "/a"),
                    at("local", "/b"),
                ]
            )]
        );
        // Both are still counted as not connected.
        assert_eq!(groups.unconnected, 2);
        // So the line under the rows says "Other projects…".
        assert!(groups.some_listed);
    }

    /// Recent's groups, as Welcome lists them: the tables
    /// explored first, then Pinned, Open, Running and Opened before, each
    /// project once, in the first group that has it; those open at the last
    /// quit first; the newest eight opened before.
    #[test]
    fn recent_groups_tables_first_each_project_once_newest_eight() {
        use crate::devices::{Link, Machine};
        let local = sandhill_link::LOCAL.to_string();
        let info = |path: &str, opened_ms: i64| sandhill_proto::ProjectInfo {
            path: path.into(),
            real_path: None,
            name: path.trim_start_matches('/').into(),
            opened_ms,
            exists: true,
            state: serde_json::Value::Null,
            trusted: true,
        };
        // This Mac: an explored table's folder, a pinned project that is
        // open, another open, and twelve opened before (old0 the oldest).
        let mut here = Machine::new(Link::Ready, 1);
        let mut recent = vec![
            info("/explored", 900),
            info("/pinned", 800),
            info("/open", 700),
        ];
        recent.extend((0..12).map(|i| info(&format!("/old{i}"), i)));
        here.recent = Some(Ok(recent));
        // lab: a project with a kernel running, and one opened before.
        let mut lab = Machine::new(Link::Ready, 2);
        lab.recent = Some(Ok(vec![info("/busy", 50), info("/quiet", 60)]));
        lab.sessions = vec![sandhill_proto::SessionInfo {
            id: "k".into(),
            kernel: "ir".into(),
            language: "r".into(),
            cwd: "/busy".into(),
            pid: None,
            status: sandhill_proto::SessionStatus::Running,
            created_ms: 1,
            ended_ms: None,
            last_seq: 0,
            project: Some("/busy".into()),
            pending_runs: 0,
            language_version: None,
            guide: false,
            used: false,
        }];
        let machines: std::collections::HashMap<String, Machine> =
            [(local.clone(), here), ("lab".to_string(), lab)].into();
        let hosts = [local.clone(), "cluster".into(), "lab".into()];
        let open = [
            (local.clone(), "/pinned".into()),
            (local.clone(), "/open".into()),
        ];
        let pins: crate::settings::ProjectPins = [(
            local.clone(),
            ["/pinned".to_string(), "/explored".to_string()].into(),
        )]
        .into();
        // old1 was open at the last quit: first in Opened before, though old.
        let last = [crate::settings::Place {
            host: local.clone(),
            path: "/old1".into(),
        }];
        let groups = recent_groups(
            &hosts,
            &machines,
            &open,
            &pins,
            &["/explored".to_string()],
            &last,
            &Default::default(),
            &Default::default(),
            &|_| false,
        );
        let at = |host: &str, path: &str| (host.to_string(), path.to_string());
        assert_eq!(groups.tables, ["/explored"]);
        let mut before = vec![at(&local, "/old1"), at("lab", "/quiet")];
        // The newest eight: old11 down, old1 counted among them.
        before.extend((5..12).rev().map(|i| at(&local, &format!("/old{i}"))));
        before.truncate(8);
        assert_eq!(
            groups.listed(),
            [
                ("Pinned", vec![at(&local, "/pinned")]),
                ("Open", vec![at(&local, "/open")]),
                ("Running", vec![at("lab", "/busy")]),
                ("Opened before", before),
            ]
        );
        assert_eq!(
            groups.summary(),
            "2 open · 1 running · 1 pinned · 1 table explored"
        );
        // cluster isn't connected: its projects aren't listed.
        assert_eq!(groups.unconnected, 1);
        assert!(!groups.is_empty());

        // Nothing at all: what will show.
        let none = recent_groups(
            &hosts,
            &Default::default(),
            &[],
            &Default::default(),
            &[],
            &[],
            &Default::default(),
            &Default::default(),
            &|_| false,
        );
        assert!(none.is_empty());
        assert_eq!(
            none.summary(),
            "Nothing open, running, pinned or explored yet"
        );
        assert_eq!(none.unconnected, 3);
    }

    /// A run of Quality check in `/pbmc`: how it ended, or none while it
    /// goes on.
    fn quality(end: Option<sandhill_proto::StepRunHow>) -> Run {
        use sandhill_proto::{StepRunEnded, StepRunHow, StepRunLeft, StepRunNews};
        Run {
            news: StepRunNews {
                project: "/pbmc".into(),
                run: "a".into(),
                session: Some("r1".into()),
                guide: sandhill_proto::GuidedKind::SingleCell,
                language: None,
                step: Some(sandhill_proto::GuidedStepId::Quality),
                kind: Default::default(),
                started_ms: 0,
                words: "Checking cell quality…".into(),
                elapsed_ms: 0,
                end: end.map(|how| StepRunEnded {
                    how,
                    took_ms: 5_000,
                    ago_ms: 0,
                    left: Some(match how {
                        StepRunHow::Finished => StepRunLeft::Result,
                        _ => StepRunLeft::Nothing,
                    }),
                    why: None,
                    unwritten: None,
                }),
                gone: false,
            },
            since_ms: 7,
        }
    }

    #[test]
    fn a_row_says_who_waits_then_what_runs_then_how_a_step_ended() {
        use sandhill_proto::StepRunHow::{Finished, KernelEnded};
        let work = |languages: &[&str], agent: Option<&str>| Work {
            languages: languages.iter().map(|l| l.to_string()).collect(),
            agents: agent
                .map(|state| ("Codex".to_string(), Some(state.to_string())))
                .into_iter()
                .collect(),
        };
        let nothing = work(&[], None);
        let (going, done, lost) = (
            quality(None),
            quality(Some(Finished)),
            quality(Some(KernelEnded)),
        );
        let says = |open: bool, work: &Work, run: &Run, counts: Option<(&str, bool)>| {
            let counts = counts.map(|(words, waiting)| (words.to_string(), waiting));
            let state = state_words(true, open, work, Some(run), None, 0, counts);
            let mark = if state.waiting { "● " } else { "" };
            let time = if state.since_ms == Some(7) {
                " · time"
            } else {
                ""
            };
            format!("{mark}{}{time}", state.words)
        };
        let ready = Some(("Counts ready", false));
        assert_eq!(
            says(false, &nothing, &going, ready),
            "Checking cell quality · time"
        );
        assert_eq!(
            says(true, &nothing, &going, None),
            "Checking cell quality · time"
        );
        assert_eq!(
            says(true, &work(&["Python"], Some("waiting")), &going, None),
            "● Codex waiting for you · Python running · Checking cell quality · time"
        );
        assert_eq!(
            says(false, &nothing, &done, ready),
            "Quality check finished"
        );
        assert_eq!(
            says(false, &nothing, &lost, None),
            "● Quality check didn’t finish"
        );
        // The R that is still ending isn't said, an agent at work is.
        assert_eq!(
            says(false, &work(&["R"], Some("busy")), &done, None),
            "Quality check finished · Codex working"
        );
        assert_eq!(
            says(false, &work(&[], Some("waiting")), &lost, None),
            "● Codex waiting for you"
        );
        // A count that goes on, and a project that is open, which says how
        // the step ended itself.
        let counting = Some(("Counting: sample 5 of 16", false));
        assert_eq!(
            says(false, &nothing, &done, counting),
            "Counting: sample 5 of 16"
        );
        assert_eq!(says(true, &nothing, &lost, None), "Open");
        let gone = state_words(false, false, &nothing, Some(&lost), None, 0, None);
        assert_eq!(gone.words, "Folder not found");
    }

    #[test]
    fn a_projects_step_lists_it_under_running_and_keeps_it_listed_after() {
        use crate::devices::{Link, Machine};
        let local = sandhill_link::LOCAL.to_string();
        let mut here = Machine::new(Link::Ready, 1);
        // Twelve opened before, /pbmc the first of them.
        let mut recent = vec![project("pbmc", 0)];
        recent.extend((1..12).map(|i| project(&format!("p{i}"), i)));
        here.recent = Some(Ok(recent));
        let machines: std::collections::HashMap<String, Machine> = [(local.clone(), here)].into();
        let groups = |run: Run| {
            let at = (local.clone(), "/pbmc".to_string());
            recent_groups(
                std::slice::from_ref(&local),
                &machines,
                &[],
                &Default::default(),
                &[],
                &[],
                &[(at, run)].into(),
                &Default::default(),
                &|_| false,
            )
        };
        let listed = |groups: &RecentGroups, title: &str| -> Vec<String> {
            let all = groups.listed().into_iter();
            all.filter(|(group, _)| *group == title)
                .flat_map(|(_, rows)| rows.into_iter().map(|(_, path)| path))
                .collect()
        };
        // Its R isn't on the list yet: the step alone says that it runs.
        let going = groups(quality(None));
        assert_eq!(listed(&going, "Running"), ["/pbmc"]);
        assert_eq!(going.summary(), "1 running");
        assert_eq!(listed(&going, "Opened before").len(), RECENTLY);

        let done = groups(quality(Some(sandhill_proto::StepRunHow::Finished)));
        assert!(listed(&done, "Running").is_empty());
        let before = listed(&done, "Opened before");
        assert_eq!(before.len(), RECENTLY + 1);
        assert_eq!(before.last().unwrap(), "/pbmc");

        // So does one where an agent waits for the analyst.
        let waits = recent_groups(
            std::slice::from_ref(&local),
            &machines,
            &[],
            &Default::default(),
            &[],
            &[],
            &Default::default(),
            &[((local.clone(), "/pbmc".to_string()), card(false))].into(),
            &|_| false,
        );
        let before = listed(&waits, "Opened before");
        assert_eq!(before.last().unwrap(), "/pbmc");
    }

    /// Codex asks for Bulk ATAC-seq's Quality check, or its approved Motifs
    /// waits for the project.
    fn card(approved: bool) -> super::GuideCardWaits {
        use sandhill_proto::{GuideAuthor, GuidedKind, GuidedStepId};
        super::GuideCardWaits {
            id: "c".into(),
            guide: GuidedKind::BulkAtacseq,
            author: GuideAuthor {
                agent: "Codex".into(),
                conversation: "t".into(),
                model: None,
            },
            step: if approved {
                GuidedStepId::Motifs
            } else {
                GuidedStepId::Quality
            },
            approved,
            shown: false,
        }
    }

    #[test]
    fn a_row_says_what_an_agent_waits_for_first() {
        use sandhill_proto::StepRunHow::Finished;
        let says = |open: bool, agent: &str, languages: &[&str], run: Option<&Run>, approved| {
            let work = Work {
                languages: languages.iter().map(|l| l.to_string()).collect(),
                agents: vec![(agent.to_string(), Some("busy".to_string()))],
            };
            let counts = Some(("Peaks ready".to_string(), false));
            let card = card(approved);
            let state = state_words(true, open, &work, run, Some(&card), 0, counts);
            (state.words, state.waiting, state.since_ms)
        };
        let asks = "Codex asks to run Quality check";
        // Whether its agent still listens doesn't matter to the analyst.
        for open in [false, true] {
            let said = says(open, "Codex", &[], None, false);
            assert_eq!(said, (asks.into(), true, None));
        }
        let (going, done) = (quality(None), quality(Some(Finished)));
        assert_eq!(
            says(false, "Claude Code", &["R"], Some(&going), false),
            (
                format!("{asks} · Claude Code working · R running · Checking cell quality"),
                true,
                Some(7)
            )
        );
        assert_eq!(
            says(false, "Codex", &[], Some(&done), true),
            ("Motifs waits until you open it".into(), true, None)
        );
        // Open, it goes on.
        assert_eq!(says(true, "Codex", &[], None, true).0, "Peaks ready");
    }

    fn project(name: &str, opened_ms: i64) -> sandhill_proto::ProjectInfo {
        sandhill_proto::ProjectInfo {
            path: format!("/{name}"),
            real_path: None,
            name: name.into(),
            opened_ms,
            exists: true,
            state: serde_json::Value::Null,
            trusted: true,
        }
    }

    #[test]
    fn project_recency_is_sorted_within_pin_groups() {
        let projects = vec![project("old", 1), project("new", 3), project("pinned", 2)];
        let pins = ["/pinned".into()].into();
        let names: Vec<_> = pinned_order(&projects, Some(&pins))
            .into_iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(names, ["pinned", "new", "old"]);
    }

    #[test]
    fn pins_come_first_and_preserve_recency_within_each_group() {
        let projects: Vec<_> = ["a", "b", "c", "d"]
            .into_iter()
            .map(|n| project(n, 0))
            .collect();
        let pins = ["/b".into(), "/d".into()].into();
        let names = |pins| {
            pinned_order(&projects, pins)
                .into_iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(Some(&pins)), ["b", "d", "a", "c"]);
        assert_eq!(names(None), ["a", "b", "c", "d"]);
    }

    #[test]
    fn recent_says_where_the_full_pipeline_is() {
        use sandhill_proto::{
            PipelineFailure, PipelineFailureKind, PipelineRunState, PipelineSampleProgress,
            PipelineStage,
        };
        let sample = |name: &str| PipelineSampleProgress {
            name: name.into(),
            stage: Default::default(),
            retrying: false,
            paired: true,
            reads: None,
            percent_aligned: None,
            reused_steps: 0,
            message: None,
            atac: None,
        };
        let mut state = PipelineRunState {
            stage: PipelineStage::Running,
            completed_samples: 4,
            samples: (0..12).map(|i| sample(&format!("S{i}"))).collect(),
            ..Default::default()
        };
        assert_eq!(
            crate::welcome::pipeline_word(&state),
            Some(("Full pipeline: 4 of 12 samples".into(), false))
        );
        state.stage = PipelineStage::Stopped;
        state.failures = vec![PipelineFailure {
            kind: PipelineFailureKind::Disk,
            sample: None,
            step: None,
            tool: None,
            message: String::new(),
            advice: String::new(),
            actions: Vec::new(),
            step_log: None,
            file: None,
            reason: None,
            image: None,
        }];
        assert_eq!(
            crate::welcome::pipeline_word(&state),
            Some(("Stopped: no space left".into(), true))
        );
        state.stage = PipelineStage::Done;
        assert_eq!(
            crate::welcome::pipeline_word(&state),
            Some(("Counts ready".into(), false))
        );
        assert_eq!(
            crate::welcome::pipeline_word(&PipelineRunState::default()),
            None
        );

        // Bulk ATAC-seq says the peaks (the ATAC-seq plan, section 10).
        let mut atac = PipelineRunState {
            stage: PipelineStage::Running,
            completed_samples: 4,
            samples: (0..6).map(|i| sample(&format!("S{i}"))).collect(),
            atac: Some(Default::default()),
            ..Default::default()
        };
        assert_eq!(
            crate::welcome::pipeline_word(&atac),
            Some(("Finding peaks: 4 of 6 samples".into(), false))
        );
        atac.stage = PipelineStage::Done;
        assert_eq!(
            crate::welcome::pipeline_word(&atac),
            Some(("Peaks ready".into(), false))
        );
        atac.stage = PipelineStage::Stopped;
        atac.failures = state.failures.clone();
        assert_eq!(
            crate::welcome::pipeline_word(&atac),
            Some(("Stopped: no space left".into(), true))
        );
        atac.failures.clear();
        assert_eq!(
            crate::welcome::pipeline_word(&atac),
            Some(("Stopped: 4 of 6 done".into(), true))
        );
        // Stopped after the regions were handed over: they are ready.
        atac.atac = Some(sandhill_proto::AtacProgress {
            outputs: Some(Default::default()),
            ..Default::default()
        });
        assert_eq!(
            crate::welcome::pipeline_word(&atac),
            Some(("Peaks ready".into(), false))
        );

        // ChIP-seq, CUT&RUN and CUT&Tag: the samples alone, as the peaks
        // are theirs (Q1251; drawn in `chip-cut/p5-recent-notify`).
        let row = |name: &str, done: bool, control: bool| PipelineSampleProgress {
            stage: if done {
                sandhill_proto::PipelineSampleStage::Done
            } else {
                Default::default()
            },
            atac: Some(sandhill_proto::AtacSampleProgress {
                sample: sandhill_proto::AtacSample {
                    assignment: sandhill_proto::AtacAssignment {
                        sample: name.into(),
                        control_kind: control.then_some(sandhill_proto::ChipControlKind::Igg),
                        ..Default::default()
                    },
                    ..Default::default()
                },
                usable_fragments: None,
                peaks: None,
            }),
            ..sample(name)
        };
        let mut cut = PipelineRunState {
            stage: PipelineStage::Running,
            completed_samples: 5,
            samples: vec![
                row("Vehicle_1", true, false),
                row("Vehicle_2", true, false),
                row("Vehicle_3", true, false),
                row("R1881_1", false, false),
                row("R1881_2", false, false),
                row("R1881_3", false, false),
                row("Vehicle_IgG", true, true),
                row("R1881_IgG", true, true),
            ],
            atac: Some(Default::default()),
            ..Default::default()
        };
        assert_eq!(
            crate::welcome::pipeline_word(&cut),
            Some(("Finding peaks: 3 of 6 samples".into(), false))
        );
        cut.stage = PipelineStage::Stopped;
        assert_eq!(
            crate::welcome::pipeline_word(&cut),
            Some(("Stopped: 3 of 6 done".into(), true))
        );
    }

    #[test]
    fn recent_counts_find_the_peaks_as_a_running_pipeline() {
        let job = |title: &str, project: &str| sandhill_proto::TerminalInfo {
            title: title.into(),
            running: true,
            project: Some(project.into()),
            ..serde_json::from_value(serde_json::json!({
                "id": "t", "title": "", "cwd": "/", "kind": "job",
                "running": true, "created_ms": 0, "end": 0,
            }))
            .unwrap()
        };
        let running = crate::welcome::pipeline_jobs(&[
            job("Find the peaks", "/data/atac"),
            job("Full pipeline", "/data/rna"),
            job("Quick count", "/data/other"),
        ]);
        assert_eq!(
            running.into_iter().collect::<Vec<_>>(),
            ["/data/atac", "/data/rna"]
        );
    }
}
