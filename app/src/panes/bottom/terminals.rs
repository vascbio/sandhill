//! Shell tabs. sandhilld owns every program, so switching tabs, opening
//! another project or closing this window leaves the programs running.

use std::{cell::Cell, rc::Rc};

use nsh_base::TerminalEmulatorEvent;
use nsh_core::prelude::*;
use sandhill_proto::{
    Call, TERMINAL_SHELL, TerminalEvent, TerminalExit, TerminalInfo, TerminalSubscribed,
};
use sandhill_terminal::{
    GhosttyTerminal, GhosttyTerminalApi, GhosttyTerminalEvent, TerminalBuffer, ghostty_terminal,
};
use serde_json::Value;

use super::{icon_button, in_window, note, require_trust, unsubscribe_terminal};
use crate::{look, workbench::Workbench};

const SCROLLBACK: u32 = 10_000;

#[derive(Clone)]
pub(super) struct Grid {
    id: String,
    cwd: String,
    buffer: TerminalBuffer,
    component: ComponentRef<GhosttyTerminal>,
    title: Signal<String>,
    read_only: bool,
    next_offset: Rc<Cell<Option<u64>>>,
}

impl PartialEq for Grid {
    fn eq(&self, other: &Self) -> bool {
        self.buffer == other.buffer
    }
}

impl Grid {
    pub(super) fn new(info: &TerminalInfo, read_only: bool) -> anyhow::Result<Self> {
        Ok(Self {
            id: info.id.clone(),
            cwd: info.cwd.clone(),
            buffer: TerminalBuffer::new(SCROLLBACK)?,
            component: component_ref(),
            title: signal(info.name.clone().unwrap_or_else(|| info.title.clone())),
            read_only,
            next_offset: Rc::default(),
        })
    }

    pub(super) fn api(&self) -> Option<Rc<GhosttyTerminalApi>> {
        self.component.api::<GhosttyTerminalApi>()
    }

    /// The visible grid as plain text, shown or not (a job's lock note).
    pub(super) fn screen_text(&self) -> String {
        self.buffer.screen_text()
    }

    pub(super) fn subscribe(&self, wb: &Workbench, error: Signal<Option<String>>) {
        let Some(daemon) = wb.daemon() else { return };
        let epoch = wb.bottom.epoch();
        let state = wb.bottom.clone();
        let done = daemon.call_in_order::<TerminalSubscribed>(Call::SubscribeTerminal {
            terminal: self.id.clone(),
            from: None,
            chat_from: None,
        });
        in_window(wb.bottom.owner, async move {
            if let Err(err) = done.await
                && state.epoch() == epoch
            {
                error.set(Some(format!("Could not read the terminal output: {err:#}")));
            }
        });
    }

    pub(super) fn feed(&self, wb: &Workbench, event: &TerminalEvent) {
        let Some(mut bytes) = event
            .data
            .as_deref()
            .and_then(|data| sandhill_proto::decode_base64(data).ok())
        else {
            return;
        };
        if let Some(offset) = event.offset {
            let end = offset.saturating_add(bytes.len() as u64);
            let next = self.next_offset.get().unwrap_or(offset);
            if end <= next {
                return;
            }
            bytes.drain(..next.saturating_sub(offset) as usize);
            self.next_offset.set(Some(end));
        }
        if let Some(api) = self.api() {
            if event.replay {
                api.replay(&bytes);
            } else {
                api.write(&bytes);
            }
        } else {
            for item in self.buffer.feed(&bytes) {
                match item {
                    TerminalEmulatorEvent::Reply(bytes) if !event.replay && !self.read_only => {
                        self.input(wb, &bytes);
                    }
                    TerminalEmulatorEvent::Title(title) => {
                        self.title.set(title);
                    }
                    _ => {}
                }
            }
        }
    }

    fn input(&self, wb: &Workbench, bytes: &[u8]) {
        let Some(daemon) = wb.daemon() else { return };
        let sent = daemon.call_in_order::<Value>(Call::TerminalInput {
            terminal: self.id.clone(),
            data: String::from_utf8_lossy(bytes).into_owned(),
        });
        in_window(wb.bottom.owner, async move {
            if let Err(err) = sent.await {
                tracing::debug!("terminal input: {err:#}");
            }
        });
    }

    pub(super) fn view(&self, wb: &Workbench, focus: bool) -> View {
        let wb = wb.clone();
        let grid = self.clone();
        let self_wb = wb.clone();
        if focus {
            let grid = self.clone();
            request_animation_frame(move |_| {
                if let Some(api) = grid.api() {
                    api.focus();
                }
            });
        }
        provide_context(self.buffer.clone());
        view().size_full().p(px(look::GAP_6)).child(
            ghostty_terminal()
                .component_ref(&self.component)
                .test_id(if self.read_only {
                    "job-log"
                } else {
                    "terminal-grid"
                })
                .native_renderer(true)
                .transparent(true)
                .read_only(self.read_only)
                // General's code font, as the editor and the Console have.
                .font_family(look::picked_code_font)
                .ligatures(look::code_ligatures)
                .font_size(move || px(look::code()))
                .line_height(move || px(look::code_line()))
                .on_data({
                    let wb = wb.clone();
                    let grid = grid.clone();
                    move |bytes: &Vec<u8>| grid.input(&wb, bytes)
                })
                .on_resize(move |event: &GhosttyTerminalEvent| {
                    if !grid.read_only
                        && let GhosttyTerminalEvent::Resize(cols, rows) = *event
                        && let Some(daemon) = wb.daemon()
                    {
                        // Queue resize with keystrokes so a full-screen app
                        // uses the dimensions the current click was in.
                        let done = daemon.call_in_order::<Value>(Call::ResizeTerminal {
                            terminal: grid.id.clone(),
                            cols: cols as u16,
                            rows: rows as u16,
                        });
                        in_window(wb.bottom.owner, async move {
                            let _ = done.await;
                        });
                    }
                })
                .on_open_link({
                    let wb = self_wb.clone();
                    let cwd = self.cwd.clone();
                    let read_only = self.read_only;
                    move |link: &sandhill_terminal::Link| {
                        if !read_only {
                            super::terminal_links::open(&wb, &cwd, link);
                        }
                    }
                })
                .on_title_change({
                    let title = self.title;
                    move |name: &SharedString| title.set(name.to_string())
                }),
        )
    }
}

#[derive(Clone, PartialEq)]
struct Shell {
    grid: Grid,
    number: u32,
    exit: Signal<Option<TerminalExit>>,
}

#[derive(Clone)]
pub struct Terminals {
    shells: Signal<Vec<Shell>>,
    active: Signal<Option<String>>,
    loading: Signal<bool>,
    loaded: Signal<bool>,
    error: Signal<Option<String>>,
    serial: Signal<u32>,
}

impl Terminals {
    pub(super) fn new() -> Self {
        Self {
            shells: signal(Vec::new()),
            active: signal(None),
            loading: signal(false),
            loaded: signal(false),
            error: signal(None),
            serial: signal(0),
        }
    }

    pub(super) fn reset(&self, wb: &Workbench) {
        for shell in self.shells.get_untracked() {
            unsubscribe_terminal(wb, shell.grid.id);
        }
        self.shells.set(Vec::new());
        self.active.set(None);
        self.loading.set(false);
        self.loaded.set(false);
        self.serial.set(0);
        self.error.set(None);
    }

    pub(super) fn open(&self, wb: &Workbench) {
        if !wb.trusted() || self.loaded.get_untracked() || self.loading.get_untracked() {
            return;
        }
        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
            return;
        };
        self.loading.set(true);
        self.error.set(None);
        let wb = wb.clone();
        let terminals = self.clone();
        let epoch = wb.bottom.epoch();
        in_window(wb.bottom.owner, async move {
            let listed = daemon.call::<Vec<TerminalInfo>>(Call::ListTerminals).await;
            if wb.bottom.epoch() != epoch {
                return;
            }
            terminals.loading.set(false);
            match listed {
                Ok(listed) => {
                    terminals.loaded.set(true);
                    for info in listed.into_iter().filter(|info| {
                        info.kind == TERMINAL_SHELL
                            && info.running
                            && info.project.as_ref() == Some(&project)
                    }) {
                        terminals.add(&wb, info);
                    }
                    if terminals.shells.with_untracked(Vec::is_empty) {
                        terminals.start(&wb);
                    }
                }
                Err(err) => terminals.error.set(Some(format!(
                    "Could not find this project's terminals: {err:#}"
                ))),
            }
        });
    }

    pub fn start(&self, wb: &Workbench) {
        if self.loading.get_untracked() || !require_trust(wb, "start a terminal") {
            return;
        }
        let (Some(daemon), Some(project)) = (wb.daemon(), wb.project_path()) else {
            return;
        };
        self.loading.set(true);
        self.error.set(None);
        let wb = wb.clone();
        let terminals = self.clone();
        let epoch = wb.bottom.epoch();
        let started = daemon.call_in_order::<TerminalInfo>(Call::StartTerminal {
            kind: TERMINAL_SHELL.into(),
            cwd: Some(project.clone()),
            project: Some(project),
            cols: Some(80),
            rows: Some(24),
            options: Default::default(),
            prompt: None,
        });
        in_window(wb.bottom.owner, async move {
            let result = started.await;
            if wb.bottom.epoch() != epoch {
                return;
            }
            terminals.loading.set(false);
            match result {
                Ok(info) => {
                    terminals.loaded.set(true);
                    terminals.add(&wb, info);
                }
                Err(err) => terminals
                    .error
                    .set(Some(format!("Could not start the terminal: {err:#}"))),
            }
        });
    }

    fn add(&self, wb: &Workbench, info: TerminalInfo) {
        match wb.bottom.owner.run(|| Grid::new(&info, false)) {
            Ok(grid) => {
                self.serial.update(|n| *n += 1);
                let shell = Shell {
                    grid: grid.clone(),
                    number: self.serial.get_untracked(),
                    exit: wb.bottom.owner.run(|| signal(info.exit)),
                };
                self.shells.update(|tabs| tabs.push(shell));
                self.active.set(Some(grid.id.clone()));
                grid.subscribe(wb, self.error);
            }
            Err(err) => self
                .error
                .set(Some(format!("Could not open the terminal: {err:#}"))),
        }
    }

    pub fn pick(&self, number: u32) {
        if let Some(id) = self.shells.with_untracked(|tabs| {
            tabs.iter()
                .find(|tab| tab.number == number)
                .map(|tab| tab.grid.id.clone())
        }) {
            self.active.set(Some(id));
        }
    }

    fn close(&self, wb: &Workbench, id: String) {
        let Some(daemon) = wb.daemon() else { return };
        let terminals = self.clone();
        let epoch = wb.bottom.epoch();
        let state = wb.bottom.clone();
        let done = daemon.call_in_order::<Value>(Call::CloseTerminal {
            terminal: id.clone(),
        });
        in_window(wb.bottom.owner, async move {
            let result = done.await;
            if state.epoch() != epoch {
                return;
            }
            if let Err(err) = result {
                terminals
                    .error
                    .set(Some(format!("Could not close the terminal: {err:#}")));
                return;
            }
            let mut tabs = terminals.shells.get_untracked();
            let Some(index) = tabs.iter().position(|tab| tab.grid.id == id) else {
                return;
            };
            tabs.remove(index);
            batch(|| {
                if terminals.active.get_untracked().as_ref() == Some(&id) {
                    let next = tabs.get(index).or_else(|| tabs.last());
                    terminals.active.set(next.map(|tab| tab.grid.id.clone()));
                }
                terminals.shells.set(tabs);
            });
        });
    }

    pub(super) fn event(&self, wb: &Workbench, event: &TerminalEvent) {
        let shell = self.shells.with_untracked(|tabs| {
            tabs.iter()
                .find(|tab| tab.grid.id == event.terminal)
                .cloned()
        });
        if let Some(shell) = shell {
            shell.grid.feed(wb, event);
            if let Some(exit) = &event.exit {
                shell.exit.set(Some(exit.clone()));
            }
        }
    }

    pub fn active_api(&self) -> Option<Rc<GhosttyTerminalApi>> {
        let active = self.active.get_untracked()?;
        self.shells
            .with_untracked(|shells| shells.iter().find(|s| s.grid.id == active)?.grid.api())
    }
}

pub(super) fn pane(wb: &Workbench) -> View {
    let terminals = wb.bottom.terminals.clone();
    let state = terminals.clone();
    let body = wb.clone();
    let new = wb.clone();
    let tabs = wb.clone();
    let p = look::palette();
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .h(move || px(look::strip()))
                .px(px(look::GAP_4))
                .bg(look::bar_bg(true))
                .border_b(px(0.5))
                .border_b_color(p.glass_edge)
                .child(scroll().horizontal().flex_1().child(
                    view().flex_row().items_center().child(each(
                        move || state.shells.get(),
                        |shell| shell.grid.id.clone(),
                        move |row, _| terminal_tab(&tabs, row.get_untracked()),
                    )),
                ))
                .child(
                    icon_button("add", "New Terminal")
                        .test_id("terminal-new")
                        .on_press(move || new.bottom.terminals.start(&new)),
                ),
        )
        .child(dynamic(move || {
            let p = look::palette();
            let terminal = terminals.active.get();
            let displayed = terminals.shells.with_untracked(|tabs| {
                tabs.iter()
                    .find(|t| Some(&t.grid.id) == terminal.as_ref())
                    .cloned()
            });
            let error = terminals.error;
            let mut content = view()
                .flex_1()
                .min_h(px(0.0))
                .relative()
                .child(dynamic(move || error.get().map(|e| note(e, p.err))));
            if let Some(shell) = displayed {
                let exit = shell.exit;
                content = content
                    .child(
                        view()
                            .flex_1()
                            .min_h(px(0.0))
                            .child(shell.grid.view(&body, true)),
                    )
                    .child(dynamic(move || {
                        exit.get().map(|e| {
                            let message = match (e.code, e.signal) {
                                (Some(code), _) => format!("Shell exited ({code})"),
                                (_, Some(signal)) => format!("Shell stopped (signal {signal})"),
                                _ => "Shell ended".into(),
                            };
                            note(message, p.muted)
                        })
                    }));
            } else if terminals.loading.get() {
                content = content.child(note("Starting the terminal…", p.muted));
            } else if body.project.with(Option::is_none) {
                content = content.child(note("Open a project to start a terminal in it.", p.muted));
            } else if body
                .project
                .with(|p| p.as_ref().is_some_and(|p| !p.trusted))
            {
                content = content.child(note("Trust this folder to start a terminal.", p.muted));
            }
            content
        }))
}

fn terminal_tab(wb: &Workbench, shell: Shell) -> View {
    let pick = wb.bottom.terminals.clone();
    let active = pick.active;
    let select = shell.number;
    let id = shell.grid.id;
    let close = wb.clone();
    let title = shell.grid.title;
    view().child(dynamic(move || {
        let selected = active.with(|a| a.as_ref() == Some(&id));
        let id = id.clone();
        let close = close.clone();
        let pick = pick.clone();
        let title = title.get();
        let name = if title.trim().is_empty() || title == "Terminal" || title == "Shell" {
            if select == 1 {
                "Terminal".into()
            } else {
                format!("Terminal {select}")
            }
        } else {
            title
        };
        view()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .child(
                look::tab(&name, selected)
                    .test_id(&format!("terminal-{select}"))
                    .on_press(move || pick.pick(select)),
            )
            .child(if selected {
                crate::look::close_button()
                    .tooltip(crate::look::tip("Close Terminal"))
                    .test_id("terminal-close")
                    .on_press(move || close.bottom.terminals.close(&close, id.clone()))
                    .into_element()
            } else {
                view().into_element()
            })
    }))
}
