//! Background scripts and commands, with their logs kept by sandhilld.

use crate::look::FieldLook as _;
use std::{collections::HashMap, time::Duration};

use nsh_core::{element::input, prelude::*};
use sandhill_proto::{
    Call, JobSpec, JobUsage, SystemStats, TERMINAL_JOB, TerminalEvent, TerminalInfo,
};
use serde_json::Value;

use super::{
    Tab, icon_button, in_window, note, require_trust, terminals::Grid, unsubscribe_terminal,
};
use crate::{
    icons::icon,
    look,
    units::duration,
    window::button,
    workbench::{Workbench, now_ms},
};

pub fn is_job_script(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let lower = name.to_ascii_lowercase();
    name == "Snakefile"
        || [".r", ".py", ".sh", ".bash", ".nf", ".smk"]
            .iter()
            .any(|ext| lower.ends_with(ext))
}

#[derive(Clone)]
pub struct Jobs {
    list: Signal<Vec<TerminalInfo>>,
    logs: Signal<HashMap<String, Grid>>,
    selected: Signal<Option<String>>,
    loaded: Signal<bool>,
    polling: Signal<bool>,
    asking: Signal<bool>,
    command: ElementRef,
    confirmation: Signal<Option<Confirm>>,
    error: Signal<Option<String>>,
    usage: Signal<HashMap<String, JobUsage>>,
    now: Signal<i64>,
}

#[derive(Clone, PartialEq)]
enum Confirm {
    Stop(String),
    Remove(String),
}

impl Jobs {
    pub(super) fn new() -> Self {
        Self {
            list: signal(Vec::new()),
            logs: signal(HashMap::new()),
            selected: signal(None),
            loaded: signal(false),
            polling: signal(false),
            asking: signal(false),
            command: element_ref(),
            confirmation: signal(None),
            error: signal(None),
            usage: signal(HashMap::new()),
            now: signal(now_ms()),
        }
    }

    pub(super) fn reset(&self, wb: &Workbench) {
        for id in self
            .logs
            .with_untracked(|logs| logs.keys().cloned().collect::<Vec<_>>())
        {
            unsubscribe_terminal(wb, id);
        }
        self.list.set(Vec::new());
        self.logs.set(HashMap::new());
        self.selected.set(None);
        self.loaded.set(false);
        self.polling.set(false);
        self.asking.set(false);
        self.confirmation.set(None);
        self.error.set(None);
        self.usage.set(HashMap::new());
    }

    pub(super) fn open(&self, wb: &Workbench) {
        let Some(daemon) = wb.daemon() else { return };
        if !wb.trusted() || self.polling.get_untracked() {
            return;
        }
        self.polling.set(true);
        let jobs = self.clone();
        let wb = wb.clone();
        let epoch = wb.bottom.epoch();
        in_window(wb.bottom.owner, async move {
            while wb.bottom.epoch() == epoch && wb.bottom.tab.get_untracked() == Tab::Jobs {
                jobs.refresh(&wb, epoch).await;
                if jobs
                    .list
                    .with_untracked(|jobs| jobs.iter().any(|job| job.running))
                    && let Ok(stats) = daemon
                        .call::<SystemStats>(Call::SystemStats { path: None })
                        .await
                    && wb.bottom.epoch() == epoch
                {
                    jobs.usage.set(
                        stats
                            .jobs
                            .into_iter()
                            .map(|usage| (usage.terminal.clone(), usage))
                            .collect(),
                    );
                }
                for _ in 0..3 {
                    if wb.bottom.epoch() != epoch || wb.bottom.tab.get_untracked() != Tab::Jobs {
                        break;
                    }
                    jobs.now.set(now_ms());
                    timer(Duration::from_secs(1)).await;
                }
            }
            if wb.bottom.epoch() == epoch {
                jobs.polling.set(false);
            }
        });
    }

    async fn refresh(&self, wb: &Workbench, epoch: u64) {
        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
            return;
        };
        let list = daemon.call::<Vec<TerminalInfo>>(Call::ListTerminals).await;
        if wb.bottom.epoch() != epoch {
            return;
        }
        match list {
            Ok(list) => {
                let list: Vec<_> = list
                    .into_iter()
                    .filter(|t| t.kind == TERMINAL_JOB && t.project.as_ref() == Some(&project))
                    .collect();
                let current = self.selected.get_untracked();
                let picked = current
                    .filter(|id| list.iter().any(|t| &t.id == id))
                    .or_else(|| list.last().map(|info| info.id.clone()));
                let stale = self.logs.with_untracked(|logs| {
                    logs.keys()
                        .filter(|id| !list.iter().any(|t| &t.id == *id))
                        .cloned()
                        .collect::<Vec<_>>()
                });
                for id in stale {
                    self.logs.update(|logs| {
                        logs.remove(&id);
                    });
                    unsubscribe_terminal(wb, id);
                }
                self.list.set(list);
                self.loaded.set(true);
                if let Some(id) = picked {
                    self.pick(wb, id);
                } else {
                    self.selected.set(None);
                }
            }
            Err(err) => self
                .error
                .set(Some(format!("Could not read the jobs: {err:#}"))),
        }
    }

    pub fn start_command(&self, wb: &Workbench, command: &str) {
        let command = command.trim();
        if !command.is_empty() {
            self.start(
                wb,
                JobSpec {
                    path: None,
                    command: Some(command.into()),
                },
            );
        }
    }

    pub fn run_open_script(&self, wb: &Workbench) {
        let Some(path) = wb.notebook.with_untracked(|doc| {
            doc.as_ref()
                .filter(|doc| is_job_script(&doc.path))
                .map(|doc| doc.path.clone())
        }) else {
            return;
        };
        if wb.dirty.get_untracked() {
            wb.notice
                .problem("Save the file first. A job runs the file as saved.");
            return;
        }
        self.start(
            wb,
            JobSpec {
                path: Some(path),
                command: None,
            },
        );
    }

    /// Called by a document's Run as Job action, with the file as saved.
    pub fn start(&self, wb: &Workbench, job: JobSpec) {
        if !require_trust(wb, "run jobs") {
            return;
        }
        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
            return;
        };
        wb.bottom.choose(wb, Tab::Jobs);
        self.asking.set(false);
        self.error.set(None);
        let wb = wb.clone();
        let jobs = self.clone();
        let epoch = wb.bottom.epoch();
        let started = daemon.call_in_order::<TerminalInfo>(Call::StartJob {
            job,
            cwd: Some(project.clone()),
            project: Some(project),
        });
        in_window(wb.bottom.owner, async move {
            let result = started.await;
            if wb.bottom.epoch() != epoch {
                return;
            }
            match result {
                Ok(info) => {
                    let id = info.id.clone();
                    jobs.store(info);
                    jobs.pick(&wb, id);
                }
                Err(err) => jobs
                    .error
                    .set(Some(format!("Could not start the job: {err:#}"))),
            }
        });
    }

    /// Shows a job the daemon started for another part of Sandhill (the
    /// IRkernel install), following its log, as today's `show_started_job`.
    pub fn show_started(&self, wb: &Workbench, info: TerminalInfo) {
        wb.bottom.choose(wb, Tab::Jobs);
        let id = info.id.clone();
        self.store(info);
        self.pick(wb, id);
    }

    fn store(&self, info: TerminalInfo) {
        self.list
            .update(|rows| match rows.iter_mut().find(|t| t.id == info.id) {
                Some(old) => *old = info,
                None => rows.push(info),
            });
    }

    pub fn pick_latest(&self, wb: &Workbench) {
        if let Some(id) = self
            .list
            .with_untracked(|rows| rows.last().map(|job| job.id.clone()))
        {
            self.pick(wb, id);
        }
    }

    fn pick(&self, wb: &Workbench, id: String) {
        if !self.logs.with_untracked(|logs| logs.contains_key(&id))
            && let Some(info) = self
                .list
                .with_untracked(|rows| rows.iter().find(|j| j.id == id).cloned())
        {
            match wb.bottom.owner.run(|| Grid::new(&info, true)) {
                Ok(grid) => {
                    self.logs.update(|logs| {
                        logs.insert(id.clone(), grid.clone());
                    });
                    grid.subscribe(wb, self.error);
                }
                Err(err) => self
                    .error
                    .set(Some(format!("Could not open the job log: {err:#}"))),
            }
        }
        self.selected.set(Some(id));
    }

    pub fn active_api(&self) -> Option<std::rc::Rc<sandhill_terminal::GhosttyTerminalApi>> {
        let selected = self.selected.get_untracked()?;
        self.logs.with_untracked(|logs| logs.get(&selected)?.api())
    }

    pub(super) fn event(&self, wb: &Workbench, event: &TerminalEvent) {
        if let Some(grid) = self
            .logs
            .with_untracked(|logs| logs.get(&event.terminal).cloned())
        {
            grid.feed(wb, event);
        }
        if let Some(exit) = &event.exit {
            self.list.update(|jobs| {
                if let Some(job) = jobs
                    .iter_mut()
                    .find(|j| j.id == event.terminal && exit.ended_ms >= j.started_ms)
                {
                    job.running = false;
                    job.exit = Some(exit.clone());
                    job.output_paths.clone_from(&event.output_paths);
                }
            });
        }
    }

    fn act(&self, wb: &Workbench, action: Confirm) {
        let Some(daemon) = wb.daemon() else { return };
        self.confirmation.set(None);
        let call = match action {
            Confirm::Stop(terminal) => Call::StopTerminal { terminal },
            Confirm::Remove(terminal) => Call::CloseTerminal { terminal },
        };
        let reply = daemon.call_in_order::<Value>(call);
        let (wb, jobs, epoch) = (wb.clone(), self.clone(), wb.bottom.epoch());
        in_window(wb.bottom.owner, async move {
            let result = reply.await;
            if wb.bottom.epoch() != epoch {
                return;
            }
            if let Err(err) = result {
                jobs.error
                    .set(Some(format!("Could not update the job: {err:#}")));
            }
            jobs.refresh(&wb, epoch).await;
        });
    }

    fn rerun(&self, wb: &Workbench, id: String) {
        if !require_trust(wb, "run jobs") {
            return;
        }
        let Some(daemon) = wb.daemon() else { return };
        if self.logs.with_untracked(|logs| logs.contains_key(&id)) {
            self.logs.update(|logs| {
                logs.remove(&id);
            });
            unsubscribe_terminal(wb, id.clone());
        }
        let reply = daemon.call_in_order::<TerminalInfo>(Call::RestartTerminal {
            terminal: id,
            options: None,
            cols: None,
            rows: None,
            prompt: None,
        });
        let (wb, jobs, epoch) = (wb.clone(), self.clone(), wb.bottom.epoch());
        in_window(wb.bottom.owner, async move {
            let result = reply.await;
            if wb.bottom.epoch() != epoch {
                return;
            }
            match result {
                Ok(info) => {
                    let id = info.id.clone();
                    jobs.store(info);
                    jobs.pick(&wb, id);
                }
                Err(err) => jobs
                    .error
                    .set(Some(format!("Could not run the job again: {err:#}"))),
            }
        });
    }
}

pub(super) fn pane(wb: &Workbench) -> View {
    let p = look::palette();
    let jobs = wb.bottom.jobs.clone();
    let wb_list = wb.clone();
    let wb_log = wb.clone();
    let list = jobs.list;
    let error = jobs.error;
    let asking = jobs.asking;
    let cmd = jobs.command;
    let loaded = jobs.loaded;
    let project = wb.project;
    let new_job = wb.clone();
    view()
        .size_full()
        .pt(move || px(head_over()))
        .flex_row()
        .child(
            view().w(relative(0.4)).min_w(px(180.0)).max_w(px(320.0)).flex_shrink_0()
                .h_full().border_r(px(0.5)).border_r_color(p.line)
                .child(view().flex_row().items_center().h(px(look::control_row() + 2.0 * look::GAP_6))
                    .px(px(look::PANE_PAD_X))
                    .child(button("New job", false).test_id("job-new").on_press(move || {
                        if require_trust(&new_job, "run jobs") {
                            let open = !asking.get_untracked();
                            asking.set(open);
                            if open { request_animation_frame(move |_| cmd.focus()); }
                        }
                    })))
                .child(scroll().flex_1().child(view()
                    .child(when(move || asking.get(), {
                        let wb = wb.clone();
                        move || {
                            let wb = wb.clone();
                            view().px(px(look::PANE_PAD_X)).pb(px(look::PANE_PAD_Y))
                                .child(input().element_ref(&cmd).test_id("job-command")
                                    .text_size(move || px(look::small()))
                                    .h(move || px(look::control_card())).w_full()
                                    .field_look()
                                    .px(px(look::GAP_6))
                                    .placeholder("A command, like snakemake -j 8 or bash align.sh")
                                    .on_submit(move |command: &str| wb.bottom.jobs.start_command(&wb, command)))
                                .child(note("Runs in this project’s folder. Enter starts it.", p.faint))
                        }
                    }))
                    .child(dynamic(move || error.get().map(|err| note(err, p.err))))
                    .child(dynamic(move || {
                        if project.with(Option::is_none) {
                            Some(note("Open a project to run a job in it.", p.muted))
                        } else if project.with(|p| p.as_ref().is_some_and(|p| !p.trusted)) {
                            Some(note("Trust this folder to run a job.", p.muted))
                        } else if loaded.get() && list.with(Vec::is_empty) {
                            Some(note("No jobs yet. Use New job to start a command. Jobs keep running when Sandhill closes.", p.muted))
                        } else {
                            None
                        }
                    }))
                    .child(each(
                        move || list.with(|rows| rows.iter().rev().cloned().collect::<Vec<_>>()),
                        |job| job.id.clone(),
                        move |job, _| job_row(&wb_list, job),
                    )))),
        )
        .child(job_log(&wb_log))
}

fn job_row(wb: &Workbench, row: ReadSignal<TerminalInfo>) -> AnyElement {
    let wb = wb.clone();
    dynamic(move || {
        let p = look::palette();
        let job = row.get();
        let jobs = &wb.bottom.jobs;
        let name = job.name.as_ref().unwrap_or(&job.title).clone();
        let selected = jobs.selected.with(|id| id.as_ref() == Some(&job.id));
        let mark = if job.running {
            // The done mark's size (Juanjose, 2026-12-18).
            look::motion::spinner(look::icon)
        } else {
            let success = job.exit.as_ref().and_then(|e| e.code) == Some(0);
            // A result's marks (`check` is only for a picked item).
            view().child(icon(
                if success { "step.done" } else { "step.failed" },
                look::icon,
                if success { p.ok } else { p.err },
            ))
        };
        let mut line = view()
            .flex_row()
            .items_center()
            .h(move || px(look::row()))
            .mx(px(look::GAP_4))
            .px(px(look::GAP_8))
            .gap(px(look::GAP_4))
            .rounded(px(look::CONTROL_RADIUS))
            .hover(move |s| s.bg(p.ink(look::ROW_HOVER)))
            .child(
                view()
                    .w(move || px(look::icon()))
                    .flex_shrink_0()
                    .items_center()
                    .child(mark),
            );
        if selected {
            line = line.bg(p.ink(9.0));
        }

        if let Some(confirm) = jobs.confirmation.get().filter(|c| match c {
            Confirm::Stop(id) | Confirm::Remove(id) => id == &job.id,
        }) {
            let verb = match &confirm {
                Confirm::Stop(_) => "Stop",
                Confirm::Remove(_) => "Remove",
            };
            let cancel = jobs.confirmation;
            let wb = wb.clone();
            // Asked in its row (the shared rules): the light neutral tint,
            // Cancel, then the red verb (it was the accent button painted
            // red, navy text on red in dark); Escape is Cancel.
            let escape = cancel;
            look::on_escape(move || escape.set(None));
            return line
                .bg(p.ink(look::ROW_HOVER))
                .child(
                    text(format!("{verb} {name}?"))
                        .flex_1()
                        .number_of_lines(1)
                        .text_size(move || px(look::small())),
                )
                .child(button("Cancel", false).on_press(move || cancel.set(None)))
                .child(
                    // Where the Stop or Remove that asked was pressed.
                    crate::window::danger_button(verb).on_press(
                        crate::window::not_by_double_click(move || {
                            wb.bottom.jobs.act(&wb, confirm.clone())
                        }),
                    ),
                );
        }

        let start = job.started_ms.max(job.created_ms);
        let ended = job.exit.as_ref().map(|exit| exit.ended_ms);
        let id = job.id.clone();
        let clock = jobs.now;
        let usage = jobs.usage;
        let row_wb = wb.clone();
        let row_id = id.clone();
        line = line.child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .test_id("job-row")
                .on_press(move || row_wb.bottom.jobs.pick(&row_wb, row_id.clone()))
                .child(
                    text(name)
                        .number_of_lines(1)
                        .text_size(move || px(look::small())),
                )
                .child(
                    text(move || {
                        let mut detail = duration(ended.unwrap_or_else(|| clock.get()) - start);
                        if ended.is_none()
                            && let Some(usage) = usage.with(|u| u.get(&id).cloned())
                        {
                            if let Some(cpu) = usage.cpu {
                                detail.push_str(&format!(" · {:.0}% CPU", cpu));
                            }
                            let bytes = usage.rss as f64;
                            let rss = if bytes >= 1e9 {
                                format!("{:.1} GB", bytes / 1e9)
                            } else if bytes >= 1e6 {
                                crate::units::file_size(bytes as u64)
                            } else {
                                format!("{:.0} KB", bytes / 1e3)
                            };
                            detail.push_str(&format!(" · {rss}"));
                        }
                        detail
                    })
                    .number_of_lines(1)
                    .text_size(move || px(look::small()))
                    .text_color(p.faint),
                ),
        );
        let prompt = jobs.confirmation;
        if job.running {
            line.child(
                icon_button("stop", "Stop job")
                    .test_id("job-stop")
                    .on_press(move || prompt.set(Some(Confirm::Stop(job.id.clone())))),
            )
        } else {
            let rerun = wb.clone();
            let id = job.id.clone();
            line.child(
                icon_button("refresh", "Run again")
                    .test_id("job-rerun")
                    .on_press(move || rerun.bottom.jobs.rerun(&rerun, id.clone())),
            )
            .child(
                icon_button("delete", "Remove job")
                    .test_id("job-remove")
                    .on_press(move || prompt.set(Some(Confirm::Remove(job.id.clone())))),
            )
        }
    })
    .into_element()
}

fn job_log(wb: &Workbench) -> View {
    let jobs = wb.bottom.jobs.clone();
    let wb = wb.clone();
    let p = look::palette();
    let info = {
        let jobs = jobs.clone();
        let wb = wb.clone();
        dynamic(move || {
            let id = jobs.selected.get()?;
            let job = jobs
                .list
                .with(|jobs| jobs.iter().find(|job| job.id == id).cloned())?;
            let (state, color) = if job.running {
                ("Running".to_string(), p.running)
            } else {
                match job.exit.as_ref().map(|e| (e.code, e.signal)) {
                    Some((Some(0), _)) => ("Finished".into(), p.ok),
                    Some((_, Some(_))) => ("Stopped".into(), p.err),
                    Some((Some(code), _)) => (format!("Failed, exit {code}"), p.err),
                    _ => ("Ended".into(), p.muted),
                }
            };
            let command = match job.job.as_ref() {
                Some(JobSpec {
                    path: Some(path),
                    command: Some(args),
                }) => format!("{path} {args}"),
                Some(JobSpec {
                    path: Some(path), ..
                }) => path.clone(),
                Some(JobSpec {
                    command: Some(command),
                    ..
                }) => command.clone(),
                _ => job.title,
            };
            let place = job.cwd.rsplit('/').next().unwrap_or(&job.cwd);
            let mut header = view()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .h(move || px(look::row()))
                .px(px(look::PANE_PAD_X))
                .gap(px(look::GAP_8))
                .border_b(px(0.5))
                .border_b_color(p.line)
                .child(
                    text(state)
                        .text_size(move || px(look::small()))
                        .text_color(color),
                )
                .child(
                    text(command)
                        .number_of_lines(1)
                        .font_family(look::mono_family)
                        .text_size(move || px(look::small())),
                )
                .child(
                    text(format!("in {place}"))
                        .number_of_lines(1)
                        .text_size(move || px(look::small()))
                        .text_color(p.faint),
                );
            for path in job.output_paths {
                let Some(relative) = wb
                    .project_path()
                    .and_then(|root| path.strip_prefix(&format!("{root}/")).map(str::to_owned))
                else {
                    continue;
                };
                let name = relative.rsplit('/').next().unwrap_or(&relative);
                let wb = wb.clone();
                header = header
                    .child(button(name, false).on_press(move || wb.open_file(relative.clone())));
            }
            Some(header)
        })
    };
    // A job the lock stopped from writing gets the plain reason.
    let locked = {
        let jobs = jobs.clone();
        let wb = wb.clone();
        dynamic(move || {
            let id = jobs.selected.get()?;
            let failed = jobs.list.with(|jobs| {
                jobs.iter().find(|job| job.id == id).is_some_and(|job| {
                    !job.running
                        && !job
                            .exit
                            .as_ref()
                            .is_some_and(|e| e.signal.is_some() || e.code == Some(0))
                })
            });
            if !failed || !wb.missing.own_mode.get() {
                return None;
            }
            let text = jobs
                .logs
                .with(|logs| logs.get(&id).map(|g| g.screen_text()))?;
            crate::locked::says_locked(&text).then(|| crate::locked::note(&wb))
        })
    };
    view()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .child(info)
        .child(locked)
        .child(view().flex_1().min_h(px(0.0)).child(dynamic(move || {
            let id = jobs.selected.get()?;
            let grid = jobs.logs.with(|logs| logs.get(&id).cloned())?;
            Some(grid.view(&wb, false))
        })))
}

/// What floats over this pane: the Console panel's header, with its tabs.
fn head_over() -> f32 {
    crate::panes::bar_over(crate::panes::Tab::Console(crate::layout::ConsoleTab::Jobs))
}
