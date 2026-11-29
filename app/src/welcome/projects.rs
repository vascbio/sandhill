//! Recent and a device's page: project rows, their menu, pins, icons,
//! Remove from Recent and Delete Folder… asked in the row
//! (`app/src/welcome/start_screen/projects.rs`).

use std::collections::BTreeSet;

use nsh_core::prelude::*;

use crate::welcome::widgets::Tip as _;
use sandhill_proto::{Call, ProjectInfo, SessionStatus};

use super::widgets::{self, Kind, Size, wp};
use super::{
    Dialog, Link, Menu, Page, Welcome, Work, agent_counts, base_name, connected_summary,
    connection_text, device_icon, host_label, kernel_counts, opened_ago, prefs, project_work,
};
use crate::icons::{icon, picture};
use crate::look;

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
    /// Its full pipeline's job runs now.
    pipeline: bool,
    pinned: bool,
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
/// what runs there ("Codex waiting for you", with the waiting mark; "R
/// running"), Open, or when it was opened.
fn status(
    exists: bool,
    open: bool,
    work: &Work,
    opened_ms: i64,
    pipeline: Option<(String, bool)>,
) -> View {
    let p = wp();
    let body = view()
        .flex_row()
        .items_center()
        .gap(px(look::GAP_4))
        .flex_shrink_0()
        .test_id("project-state");
    if !exists {
        body.child(widgets::small("Folder not found", p.warn))
    } else if let Some((words, waiting)) = pipeline {
        body.child(waiting.then(|| look::dot(p.warn)))
            .child(widgets::small(words, p.muted))
    } else if !work.is_empty() {
        body.child(work.waiting().then(|| look::dot(p.warn)))
            .child(widgets::small(work.words(), p.muted))
    } else if open {
        body.child(widgets::small("Open", p.muted))
    } else {
        body.child(widgets::small(
            opened_ago(opened_ms, chrono::Local::now()),
            p.muted,
        ))
    }
}

/// "Delete gbm?" in the row, with Cancel before the red Delete (the rule
/// for one item).
fn delete_confirm(w: &Welcome, host: &str, path: &str) -> Option<View> {
    if w.deleting.get().as_ref() != Some(&(host.to_string(), path.to_string())) {
        return None;
    }
    let p = wp();
    let detail = if host == sandhill_link::LOCAL {
        "It goes to the Trash, with everything in it.".to_string()
    } else {
        format!(
            "It goes to the Trash on {}, with everything in it.",
            host_label(host)
        )
    };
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
                widgets::button("Delete", None, Kind::Danger, Size::Card)
                    .test_id("project-delete")
                    .on_press(move || delete.delete_project(host.clone(), path.clone())),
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
        .child(status(
            e.exists,
            e.open,
            &e.work,
            e.opened_ms,
            w.recent_cell_reads(&e.host, &e.path)
                .or_else(|| w.pipeline_line(&e.host, &e.path, e.pipeline)),
        ));
    // Today's order: on Recent, ⋯ then the star; on a device's page, the
    // star then ⋯.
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
    if exists || !on_device_page {
        row = row.cursor_pointer();
    }
    let confirm = delete_confirm(w, &e.host, &e.path);
    let rule = (!last).then(|| {
        view()
            .absolute()
            .bottom(px(0.0))
            .left(move || px(look::PANE_PAD_X + look::icon() + look::GAP_8))
            .right(px(look::PANE_PAD_X))
            .h(px(1.0))
            .bg(p.line)
    });
    view()
        .w_full()
        .relative()
        .child(row)
        .child(confirm)
        .child(rule)
}

// ---- Recent ----------------------------------------------------------------

/// Recent: pinned projects from every connected device, then those open,
/// then those with live kernels or agents, then the newest few opened
/// before. Each appears once, in the first group that has it.
pub fn recent_page(w: &Welcome) -> AnyElement {
    let p = wp();
    let _ = w.tick.get();
    let open = w.open.get();
    let pins_all = w.pinned.get();
    let machines = w.machines.get();
    let explored = prefs::quick_sessions();
    let explored_here =
        |host: &str, path: &str| host == sandhill_link::LOCAL && explored.iter().any(|e| e == path);
    let mut pinned: Vec<Entry> = Vec::new();
    let mut running: Vec<Entry> = Vec::new();
    let mut recently: Vec<Entry> = Vec::new();
    let mut kernels_total = 0;
    let mut unconnected = 0;
    for host in w.hosts() {
        let Some(machine) = machines.get(&host).filter(|m| m.ready()) else {
            unconnected += 1;
            continue;
        };
        let counts = kernel_counts(&machine.sessions);
        let agents = agent_counts(&machine.terminals);
        let work = project_work(&machine.sessions, &machine.terminals);
        let pipelines = super::pipeline_jobs(&machine.terminals);
        kernels_total += counts
            .keys()
            .chain(agents.keys())
            .collect::<BTreeSet<_>>()
            .len();
        let recent: &[ProjectInfo] = match &machine.recent {
            Some(Ok(recent)) => recent,
            _ => &[],
        };
        let pins = pins_all.get(&host);
        let entry = |path: &str| {
            let info = recent.iter().find(|r| r.path == path);
            Entry {
                host: host.clone(),
                path: path.to_string(),
                name: info.map_or_else(|| base_name(path).to_string(), |i| i.name.clone()),
                opened_ms: info.map_or(0, |i| i.opened_ms),
                exists: info.is_none_or(|i| i.exists),
                open: open.iter().any(|(h, op)| *h == host && op == path),
                work: work.get(path).cloned().unwrap_or_default(),
                pipeline: pipelines.contains(path),
                pinned: pins.is_some_and(|pins| pins.contains(path)),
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
                    .and_then(|m| project_work(&m.sessions, &m.terminals).remove(path))
                    .unwrap_or_default(),
                pipeline: machine
                    .is_some_and(|m| super::pipeline_jobs(&m.terminals).contains(path)),
                pinned: false,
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
    let last_open = crate::last_open_projects();
    let was_open = |e: &Entry| {
        last_open
            .iter()
            .any(|p| p.host == e.host && p.path == e.path)
    };
    let recent_limit = RECENTLY.max(recently.iter().filter(|e| was_open(e)).count());
    pinned.sort_by_key(|e| !was_open(e));
    running.sort_by_key(|e| !was_open(e));
    recently.sort_by_key(|e| (!was_open(e), std::cmp::Reverse(e.opened_ms)));
    recently.truncate(recent_limit);
    let mut summary = Vec::new();
    if !open.is_empty() {
        summary.push(format!("{} open", open.len()));
    }
    if kernels_total > 0 {
        summary.push(format!("{kernels_total} running"));
    }
    if !pinned.is_empty() {
        summary.push(format!("{} pinned", pinned.len()));
    }
    match explored.len() {
        0 => {}
        1 => summary.push("1 table explored".into()),
        n => summary.push(format!("{n} tables explored")),
    }
    let mut column = view()
        .w_full()
        .gap(px(look::GAP_12))
        .child(widgets::page_head(
            "Recent",
            if summary.is_empty() {
                "Nothing open, running, pinned or explored yet".to_string()
            } else {
                summary.join(" · ")
            },
        ));
    // Explored tables are listed first (`quick_recent`).
    let tables = crate::quick::welcome::recent(w);
    let no_tables = tables.is_none();
    column = column.child(tables);
    let groups = [
        ("Pinned", pinned),
        ("Open", open_rows),
        ("Running", running),
        ("Opened before", recently),
    ];
    let empty = no_tables && groups.iter().all(|(_, rows)| rows.is_empty());
    for (title, rows) in groups {
        if rows.is_empty() {
            continue;
        }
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
    if unconnected > 0 {
        column = column.child(widgets::small(
            if unconnected == 1 {
                "Projects on 1 device that isn't connected are not shown.".to_string()
            } else {
                format!("Projects on {unconnected} devices that aren't connected are not shown.")
            },
            p.muted,
        ));
    }
    column.into_element()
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
    let mut column = view().w_full().gap(px(look::GAP_12)).child(
        view().gap(px(look::GAP_6)).child(title).child(
            text(subtitle)
                .text_size(move || px(look::label()))
                .text_color(if failed { p.err } else { p.muted }),
        ),
    );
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
                    "Connect to see this device’s projects. Kernels and other work on the server keep running while Welcome is disconnected."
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
            let work = project_work(&machine.sessions, &machine.terminals);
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
                    work: work.get(&project.path).cloned().unwrap_or_default(),
                    pipeline: pipelines.contains(&project.path),
                    pinned: pins
                        .get(&host)
                        .is_some_and(|pins| pins.contains(&project.path)),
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
            .border_color(if on { p.accent } else { p.line })
            .cursor_pointer()
            .tip(tip)
            .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
            .child(picture(&icon_path, look::icon_card))
            .on_press(move || {
                prefs::save_project_icon(&set.1, &set.2, Some(&set.3));
                set.0.close_dialog();
                set.0.bump();
            });
        if on {
            cell = cell.bg(p.accent_a(0.12));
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
    use super::pinned_order;

    fn project(name: &str, opened_ms: i64) -> sandhill_proto::ProjectInfo {
        sandhill_proto::ProjectInfo {
            path: format!("/{name}"),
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
    }
}
